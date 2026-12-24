//! `hermes_cli.inventory` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.inventory:ConfigContext.allow_nous_plan`
fn config_context_allow_nous_plan(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let route = world.get(&this, "session_route").await?;
        Ok({
            let first_2 = Val::Bool(route.is_none());
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = Val::Bool(
                        !contains(
                            world,
                            &Val::tuple([text(""), text("nous")]),
                            &world.get(&route, "provider").await?,
                        )
                        .await?,
                    );
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world.call(&route, "proven", Args::default()).await?
                    }
                }
            }
        })
    })
}

/// `hermes_cli.inventory:ConfigContext.with_overrides`
fn config_context_with_overrides(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let current_provider = locals.take("current_provider");
        let current_model = locals.take("current_model");
        let current_base_url = locals.take("current_base_url");
        let overrides = Val::tuple([
            Val::tuple([text("current_provider"), current_provider.clone()]),
            Val::tuple([text("current_model"), current_model.clone()]),
            Val::tuple([text("current_base_url"), current_base_url.clone()]),
        ]);
        let kw = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &overrides).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let k = part_4;
                let v = part_5;
                if !world.is_true(&v).await? {
                    continue;
                }
                new_1.put(k.clone(), v.clone());
            }
            new_1.done()
        };
        Ok(if world.is_true(&kw).await? {
            call(
                world,
                "hermes_cli.inventory:replace",
                Args::new([this.clone()]).all_named(&kw, world).await?,
            )
            .await?
        } else {
            this.clone()
        })
    })
}

/// `hermes_cli.inventory:load_picker_context`
fn load_picker_context(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let coerce_provider_id = world
            .look_up("hermes_cli.config:coerce_provider_id")
            .await?;
        let get_compatible_custom_providers = world
            .look_up("hermes_cli.config:get_compatible_custom_providers")
            .await?;
        let load_config = world.look_up("hermes_cli.config:load_config").await?;
        let stringify_provider_map = world
            .look_up("hermes_cli.config:stringify_provider_map")
            .await?;
        let cfg = if config.is_none() {
            world
                .call(&load_config, "__call__", Args::default())
                .await?
        } else {
            config.clone()
        };
        let model_cfg = world
            .call(
                &cfg,
                "get",
                Args::new([text("model"), NewDict::default().done()]),
            )
            .await?;
        let mut current_model = Val::None;
        let mut current_provider = Val::None;
        let mut current_base_url = Val::None;
        if world
            .is_instance(&model_cfg, &world.name("builtins:dict")?)
            .await?
        {
            current_model = call(
                world,
                "builtins:str",
                Args::new([{
                    let first_1 = world
                        .call(
                            &model_cfg,
                            "get",
                            Args::new([
                                text("default"),
                                world
                                    .call(&model_cfg, "get", Args::new([text("name"), text("")]))
                                    .await?,
                            ]),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
            current_provider = world
                .call(
                    &coerce_provider_id,
                    "__call__",
                    Args::new([world
                        .call(&model_cfg, "get", Args::new([text("provider"), text("")]))
                        .await?]),
                )
                .await?;
            current_base_url = call(
                world,
                "builtins:str",
                Args::new([{
                    let first_2 = world
                        .call(&model_cfg, "get", Args::new([text("base_url"), text("")]))
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
        } else {
            let [part_3, part_4, part_5] = unpack(
                world,
                &Val::tuple([
                    if world.is_true(&model_cfg).await? {
                        call(world, "builtins:str", Args::new([model_cfg.clone()])).await?
                    } else {
                        text("")
                    },
                    text(""),
                    text(""),
                ]),
            )
            .await?;
            current_model = part_3;
            current_provider = part_4;
            current_base_url = part_5;
        }
        let excluded = {
            let first_6 = world
                .call(
                    &world
                        .call(
                            &cfg,
                            "get",
                            Args::new([text("model_catalog"), NewDict::default().done()]),
                        )
                        .await?,
                    "get",
                    Args::new([text("excluded_providers")]),
                )
                .await?;
            if world.is_true(&first_6).await? {
                first_6
            } else {
                list(vec![])
            }
        };
        call(
            world,
            "hermes_cli.inventory:ConfigContext",
            Args::default()
                .with("current_provider", current_provider.clone())
                .with("current_model", current_model.clone())
                .with("current_base_url", current_base_url.clone())
                .with(
                    "user_providers",
                    world
                        .call(
                            &stringify_provider_map,
                            "__call__",
                            Args::new([world
                                .call(&cfg, "get", Args::new([text("providers")]))
                                .await?]),
                        )
                        .await?,
                )
                .with(
                    "custom_providers",
                    world
                        .call(
                            &get_compatible_custom_providers,
                            "__call__",
                            Args::new([cfg.clone()]),
                        )
                        .await?,
                )
                .with(
                    "excluded_providers",
                    if world
                        .is_instance(&excluded, &world.name("builtins:list")?)
                        .await?
                    {
                        excluded.clone()
                    } else {
                        list(vec![])
                    },
                ),
        )
        .await
    })
}

/// `hermes_cli.inventory:session_picker_context`
fn session_picker_context(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let policy = locals.take("policy");
        let fallback_model = locals.take("fallback_model");
        let session_requested = locals.take("session_requested");
        let mut ctx = call(
            world,
            "hermes_cli.inventory:load_picker_context",
            Args::default(),
        )
        .await?;
        let live_provider = call(
            world,
            "builtins:getattr",
            Args::new([agent.clone(), text("provider"), Val::None]),
        )
        .await?;
        let live_url = call(
            world,
            "builtins:getattr",
            Args::new([agent.clone(), text("base_url"), Val::None]),
        )
        .await?;
        let mut provider = {
            let first_1 = live_provider.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "builtins:getattr",
                    Args::new([policy.clone(), text("provider"), Val::None]),
                )
                .await?
            }
        };
        let base_url = {
            let first_2 = live_url.clone();
            if world.is_true(&first_2).await? {
                first_2
            } else {
                call(
                    world,
                    "builtins:getattr",
                    Args::new([policy.clone(), text("base_url"), Val::None]),
                )
                .await?
            }
        };
        let model = {
            let first_4 = call(
                world,
                "builtins:getattr",
                Args::new([agent.clone(), text("model"), Val::None]),
            )
            .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                {
                    let first_3 = call(
                        world,
                        "builtins:getattr",
                        Args::new([policy.clone(), text("model"), Val::None]),
                    )
                    .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        fallback_model.clone()
                    }
                }
            }
        };
        if equal(
            world,
            &world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_8 = provider.clone();
                                    if world.is_true(&first_8).await? {
                                        first_8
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
            &text("custom"),
        )
        .await?
        {
            let canonical_custom_identity = world
                .look_up("hermes_cli.runtime_provider:canonical_custom_identity")
                .await?;
            provider = {
                let first_5 = world
                    .call(
                        &canonical_custom_identity,
                        "__call__",
                        Args::default()
                            .with("base_url", {
                                let first_6 = base_url.clone();
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    Val::None
                                }
                            })
                            .with(
                                "config_provider",
                                world.get(&ctx, "current_provider").await?,
                            )
                            .with("model", {
                                let first_7 = model.clone();
                                if world.is_true(&first_7).await? {
                                    first_7
                                } else {
                                    Val::None
                                }
                            })
                            .with(
                                "requested",
                                call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([
                                        agent.clone(),
                                        text("requested_provider"),
                                        Val::None,
                                    ]),
                                )
                                .await?,
                            ),
                    )
                    .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    provider.clone()
                }
            };
        }
        ctx = world
            .call(
                &ctx,
                "with_overrides",
                Args::default()
                    .with("current_provider", provider.clone())
                    .with("current_model", model.clone())
                    .with("current_base_url", base_url.clone()),
            )
            .await?;
        if agent.is_none() && !world.is_true(&session_requested).await? {
            return Ok(ctx.clone());
        }
        let client_kwargs = {
            let first_9 = call(
                world,
                "builtins:getattr",
                Args::new([agent.clone(), text("_client_kwargs"), Val::None]),
            )
            .await?;
            if world.is_true(&first_9).await? {
                first_9
            } else {
                NewDict::default().done()
            }
        };
        let route = world
            .call(
                &world
                    .look_up("hermes_cli.inventory:SessionUsageRoute")
                    .await?,
                "capture",
                Args::new([
                    if world.is_true(&live_provider).await? {
                        provider.clone()
                    } else {
                        text("")
                    },
                    live_url.clone(),
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([agent.clone(), text("api_key"), Val::None]),
                    )
                    .await?,
                ])
                .with(
                    "default_query",
                    if world
                        .is_instance(&client_kwargs, &world.name("builtins:dict")?)
                        .await?
                    {
                        world
                            .call(&client_kwargs, "get", Args::new([text("default_query")]))
                            .await?
                    } else {
                        Val::Bool(true)
                    },
                ),
            )
            .await?;
        call(
            world,
            "hermes_cli.inventory:replace",
            Args::new([ctx.clone()]).with("session_route", route.clone()),
        )
        .await
    })
}

/// `hermes_cli.inventory:_slug`
fn slug(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 =
                                    world.call(&row, "get", Args::new([text("slug")])).await?;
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
            .await
    })
}

/// `hermes_cli.inventory:_without_slug`
fn without_slug(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let slug = locals.take("slug");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &rows).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                if !(!equal(
                    world,
                    &call(world, "hermes_cli.inventory:_slug", Args::new([r.clone()])).await?,
                    &slug,
                )
                .await?)
                {
                    continue;
                }
                all_1.push(r.clone());
            }
            all_1
        }))
    })
}

/// `hermes_cli.inventory:build_models_payload`
fn build_models_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ctx = locals.take("ctx");
        let explicit_only = locals.take("explicit_only");
        let include_unconfigured = locals.take("include_unconfigured");
        let picker_hints = locals.take("picker_hints");
        let canonical_order = locals.take("canonical_order");
        let pricing = locals.take("pricing");
        let pricing_cache_only = locals.take("pricing_cache_only");
        let capabilities = locals.take("capabilities");
        let featured = locals.take("featured");
        let force_fresh_nous_tier = locals.take("force_fresh_nous_tier");
        let refresh = locals.take("refresh");
        let probe_custom_providers = locals.take("probe_custom_providers");
        let probe_current_custom_provider = locals.take("probe_current_custom_provider");
        let for_picker = locals.take("for_picker");
        let max_models = locals.take("max_models");
        let non_blocking_catalogs = locals.take("non_blocking_catalogs");
        let fast_custom_probe = locals.take("fast_custom_probe");
        let strip_aggregator_overlaps = locals.take("strip_aggregator_overlaps");
        let incomplete_catalogs = locals.take("incomplete_catalogs");
        let list_authenticated_providers = world
            .look_up("hermes_cli.model_switch:list_authenticated_providers")
            .await?;
        let mut rows = world
            .call(
                &list_authenticated_providers,
                "__call__",
                Args::default()
                    .with(
                        "current_provider",
                        world.get(&ctx, "current_provider").await?,
                    )
                    .with(
                        "current_base_url",
                        world.get(&ctx, "current_base_url").await?,
                    )
                    .with("current_model", world.get(&ctx, "current_model").await?)
                    .with("user_providers", world.get(&ctx, "user_providers").await?)
                    .with(
                        "custom_providers",
                        world.get(&ctx, "custom_providers").await?,
                    )
                    .with("force_fresh_nous_tier", force_fresh_nous_tier.clone())
                    .with("max_models", max_models.clone())
                    .with("refresh", refresh.clone())
                    .with("probe_custom_providers", probe_custom_providers.clone())
                    .with(
                        "probe_current_custom_provider",
                        probe_current_custom_provider.clone(),
                    )
                    .with("for_picker", for_picker.clone())
                    .with("excluded_providers", {
                        let first_1 = world.get(&ctx, "excluded_providers").await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            list(vec![])
                        }
                    })
                    .with("non_blocking_catalogs", non_blocking_catalogs.clone())
                    .with("fast_custom_probe", fast_custom_probe.clone())
                    .all_named(
                        &if !incomplete_catalogs.is_none() {
                            {
                                let new_2 = NewDict::default();
                                new_2.put(text("incomplete_catalogs"), incomplete_catalogs.clone());
                                new_2.done()
                            }
                        } else {
                            NewDict::default().done()
                        },
                        world,
                    )
                    .await?,
            )
            .await?;
        let [part_3, part_4] = unpack(
            world,
            &call(
                world,
                "hermes_cli.inventory:inject_local_runtime_row",
                Args::new([rows.clone(), ctx.clone()]),
            )
            .await?,
        )
        .await?;
        rows = part_3;
        let local_row = part_4;
        let moa_row = call(
            world,
            "hermes_cli.inventory:_moa_provider_row",
            Args::new([world.get(&ctx, "current_provider").await?]),
        )
        .await?;
        if !moa_row.is_none() {
            rows = op(
                world,
                Op::Add,
                &list(vec![moa_row.clone()]),
                &call(
                    world,
                    "hermes_cli.inventory:_without_slug",
                    Args::new([rows.clone(), text("moa")]),
                )
                .await?,
            )
            .await?;
        }
        if world.is_true(&explicit_only).await? {
            rows = call(
                world,
                "hermes_cli.inventory:_filter_explicit_provider_rows",
                Args::new([rows.clone(), ctx.clone()]),
            )
            .await?;
            let local_owns_current = call(
                world,
                "builtins:bool",
                Args::new([{
                    let first_7 = local_row.clone();
                    if world.is_true(&first_7).await? {
                        {
                            let first_6 = world
                                .call(&local_row, "get", Args::new([text("is_current")]))
                                .await?;
                            if world.is_true(&first_6).await? {
                                Val::Bool(
                                    equal(
                                        world,
                                        &world
                                            .call(
                                                &{
                                                    let first_5 =
                                                        world.get(&ctx, "current_provider").await?;
                                                    if world.is_true(&first_5).await? {
                                                        first_5
                                                    } else {
                                                        text("")
                                                    }
                                                },
                                                "lower",
                                                Args::default(),
                                            )
                                            .await?,
                                        &text("custom"),
                                    )
                                    .await?,
                                )
                            } else {
                                first_6
                            }
                        }
                    } else {
                        first_7
                    }
                }]),
            )
            .await?;
            if !world.is_true(&local_owns_current).await? {
                rows = op(
                    world,
                    Op::Add,
                    &call(world, "builtins:list", Args::new([rows.clone()])).await?,
                    &call(
                        world,
                        "hermes_cli.inventory:_append_unconfigured_rows",
                        Args::new([rows.clone(), ctx.clone()])
                            .with("current_only", Val::Bool(true)),
                    )
                    .await?,
                )
                .await?;
            }
        }
        if world.is_true(&strip_aggregator_overlaps).await? {
            call(
                world,
                "hermes_cli.inventory:_strip_aggregator_overlaps",
                Args::new([rows.clone()]),
            )
            .await?;
        }
        if world.is_true(&include_unconfigured).await? {
            rows = op(
                world,
                Op::Add,
                &call(world, "builtins:list", Args::new([rows.clone()])).await?,
                &call(
                    world,
                    "hermes_cli.inventory:_without_slug",
                    Args::new([
                        call(
                            world,
                            "hermes_cli.inventory:_append_unconfigured_rows",
                            Args::new([rows.clone(), ctx.clone()]),
                        )
                        .await?,
                        text("moa"),
                    ]),
                )
                .await?,
            )
            .await?;
        }
        if world.is_true(&picker_hints).await? {
            call(
                world,
                "hermes_cli.inventory:_apply_picker_hints",
                Args::new([rows.clone()]),
            )
            .await?;
        }
        if world.is_true(&canonical_order).await? {
            rows = call(
                world,
                "hermes_cli.inventory:_reorder_canonical",
                Args::new([rows.clone()]),
            )
            .await?;
        }
        if world.is_true(&pricing).await? {
            call(
                world,
                "hermes_cli.inventory:_apply_pricing",
                Args::new([rows.clone()])
                    .with("force_fresh_nous_tier", force_fresh_nous_tier.clone())
                    .with("cached_only", pricing_cache_only.clone())
                    .with(
                        "allow_nous_plan",
                        world.call(&ctx, "allow_nous_plan", Args::default()).await?,
                    ),
            )
            .await?;
        }
        let mut metadata_config = Val::None;
        if world.is_true(&capabilities).await? || world.is_true(&featured).await? {
            let mut done_8 = block(async {
                let load_config_readonly = world
                    .look_up("hermes_cli.config:load_config_readonly")
                    .await?;
                metadata_config = world
                    .call(&load_config_readonly, "__call__", Args::default())
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_8 {
                let error_9 = error_9.clone();
                if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                    done_8 = block(async {
                        metadata_config = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_8? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if world.is_true(&capabilities).await? {
            call(
                world,
                "hermes_cli.inventory:_apply_capabilities",
                Args::new([rows.clone()]).with("metadata_config", metadata_config.clone()),
            )
            .await?;
        }
        if world.is_true(&featured).await? {
            call(
                world,
                "hermes_cli.inventory:_apply_featured",
                Args::new([rows.clone()]).with("metadata_config", metadata_config.clone()),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.inventory:_apply_row_aliases",
            Args::new([rows.clone()]),
        )
        .await?;
        let drop_unofferable_model_ids = world
            .look_up("hermes_cli.models_validate:drop_unofferable_model_ids")
            .await?;
        world
            .call(
                &drop_unofferable_model_ids,
                "__call__",
                Args::new([rows.clone()]),
            )
            .await?;
        Ok({
            let new_10 = NewDict::default();
            new_10.put(text("providers"), rows.clone());
            new_10.put(text("model"), world.get(&ctx, "current_model").await?);
            new_10.put(text("provider"), world.get(&ctx, "current_provider").await?);
            new_10.done()
        })
    })
}

/// `hermes_cli.inventory:_strip_aggregator_overlaps`
fn strip_aggregator_overlaps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let mut is_routing_aggregator = Val::None;
        let mut done_1 = block(async {
            is_routing_aggregator = world
                .look_up("hermes_cli.providers:is_routing_aggregator")
                .await?;
            Ok(Flow::Next)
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
        let builtin_aggregators = Shared::of(
            set(world, {
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &rows).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let row_2 = thing_5;
                    if !(!(world
                        .is_true(
                            &world
                                .call(&row_2, "get", Args::new([text("is_user_defined")]))
                                .await?,
                        )
                        .await?)
                        && world
                            .is_true(
                                &world
                                    .call(
                                        &is_routing_aggregator,
                                        "__call__",
                                        Args::new([call(
                                            world,
                                            "hermes_cli.inventory:_slug",
                                            Args::new([row_2.clone()]),
                                        )
                                        .await?]),
                                    )
                                    .await?,
                            )
                            .await?)
                    {
                        continue;
                    }
                    all_3.push(
                        call(
                            world,
                            "hermes_cli.inventory:_slug",
                            Args::new([row_2.clone()]),
                        )
                        .await?,
                    );
                }
                all_3
            })
            .await?,
        );
        let duplicates_builtin_aggregator = world.closure("hermes_cli.inventory:_strip_aggregator_overlaps.<locals>._duplicates_builtin_aggregator", &[], strip_aggregator_overlaps_duplicates_builtin_aggregator, vec![Param { name: "row", kind: "", default: None }], &[("builtin_aggregators", &builtin_aggregators)]);
        let user_models = call(world, "builtins:set", Args::default()).await?;
        let mut row = Val::None;
        let mut each_6 = Each::of(world, &rows).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            row = thing_7;
            if world
                .is_true(
                    &world
                        .call(&row, "get", Args::new([text("is_user_defined")]))
                        .await?,
                )
                .await?
            {
                if world.is_true(&builtin_aggregators.get()).await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &duplicates_builtin_aggregator,
                                    "__call__",
                                    Args::new([row.clone()]),
                                )
                                .await?,
                        )
                        .await?
                {
                    continue;
                }
                world
                    .call(
                        &user_models,
                        "update",
                        Args::new([list({
                            let mut all_8 = Vec::new();
                            let mut each_9 = Each::of(world, &{
                                let first_11 =
                                    world.call(&row, "get", Args::new([text("models")])).await?;
                                if world.is_true(&first_11).await? {
                                    first_11
                                } else {
                                    list(vec![])
                                }
                            })
                            .await?;
                            while let Some(thing_10) = each_9.next(world).await? {
                                let m = thing_10;
                                all_8.push(world.call(&m, "lower", Args::default()).await?);
                            }
                            all_8
                        })]),
                    )
                    .await?;
            }
        }
        if !world.is_true(&user_models).await? {
            return Ok(Val::None);
        }
        let mut each_12 = Each::of(world, &rows).await?;
        while let Some(thing_13) = each_12.next(world).await? {
            row = thing_13;
            if world
                .is_true(
                    &world
                        .call(&row, "get", Args::new([text("is_user_defined")]))
                        .await?,
                )
                .await?
                || !(world
                    .is_true(
                        &world
                            .call(
                                &is_routing_aggregator,
                                "__call__",
                                Args::new([world
                                    .call(&row, "get", Args::new([text("slug"), text("")]))
                                    .await?]),
                            )
                            .await?,
                    )
                    .await?)
            {
                continue;
            }
            let original = {
                let first_14 = world.call(&row, "get", Args::new([text("models")])).await?;
                if world.is_true(&first_14).await? {
                    first_14
                } else {
                    list(vec![])
                }
            };
            let filtered = list({
                let mut all_15 = Vec::new();
                let mut each_16 = Each::of(world, &original).await?;
                while let Some(thing_17) = each_16.next(world).await? {
                    let m = thing_17;
                    if !(!contains(
                        world,
                        &user_models,
                        &world.call(&m, "lower", Args::default()).await?,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_15.push(m.clone());
                }
                all_15
            });
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([filtered.clone()])).await?,
                &call(world, "builtins:len", Args::new([original.clone()])).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                put_item(world, &row, &text("models"), filtered.clone()).await?;
                put_item(
                    world,
                    &row,
                    &text("total_models"),
                    call(world, "builtins:len", Args::new([filtered.clone()])).await?,
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.inventory:_strip_aggregator_overlaps.<locals>._duplicates_builtin_aggregator`
fn strip_aggregator_overlaps_duplicates_builtin_aggregator(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let builtin_aggregators = locals.shared("builtin_aggregators");
        let row_slug = call(
            world,
            "hermes_cli.inventory:_slug",
            Args::new([row.clone()]),
        )
        .await?;
        let slug_suffix = if world
            .is_true(
                &world
                    .call(&row_slug, "startswith", Args::new([text("custom:")]))
                    .await?,
            )
            .await?
        {
            item(
                world,
                &world
                    .call(&row_slug, "split", Args::new([text(":"), Val::Int(1)]))
                    .await?,
                &Val::Int(1),
            )
            .await?
        } else {
            text("")
        };
        if world.is_true(&slug_suffix).await?
            && (contains(world, &builtin_aggregators.get(), &slug_suffix).await?)
        {
            return Ok(Val::Bool(true));
        }
        let infer_provider_from_url = world
            .look_up("agent.model_metadata:_infer_provider_from_url")
            .await?;
        let inferred = world
            .call(
                &infer_provider_from_url,
                "__call__",
                Args::new([call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = world
                            .call(&row, "get", Args::new([text("api_url")]))
                            .await?;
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
        Ok(Val::Bool(
            !inferred.is_none() && (contains(world, &builtin_aggregators.get(), &inferred).await?),
        ))
    })
}

/// `hermes_cli.inventory:build_model_options_payload`
fn build_model_options_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ctx = locals.take("ctx");
        let explicit_only = locals.take("explicit_only");
        let include_unconfigured = locals.take("include_unconfigured");
        let mut refresh = locals.take("refresh");
        let picker_usage = locals.take("picker_usage");
        if world.is_true(&picker_usage).await? {
            let on_demand_usage_payload = world
                .look_up("hermes_cli.model_picker_usage:on_demand_usage_payload")
                .await?;
            return Ok(
                if world
                    .is_true(&world.get(&ctx, "session_route").await?)
                    .await?
                {
                    world
                        .call(
                            &on_demand_usage_payload,
                            "__call__",
                            Args::default()
                                .with("exclude", world.get(&ctx, "session_route.provider").await?),
                        )
                        .await?
                } else {
                    world
                        .call(&on_demand_usage_payload, "__call__", Args::default())
                        .await?
                },
            );
        }
        refresh = call(world, "builtins:bool", Args::new([refresh.clone()])).await?;
        let payload = call(
            world,
            "hermes_cli.inventory:build_models_payload",
            Args::new([ctx.clone()])
                .with(
                    "explicit_only",
                    call(world, "builtins:bool", Args::new([explicit_only.clone()])).await?,
                )
                .with(
                    "include_unconfigured",
                    call(
                        world,
                        "builtins:bool",
                        Args::new([include_unconfigured.clone()]),
                    )
                    .await?,
                )
                .with("picker_hints", Val::Bool(true))
                .with("canonical_order", Val::Bool(true))
                .with("pricing", Val::Bool(true))
                .with(
                    "pricing_cache_only",
                    Val::Bool(!world.is_true(&refresh).await?),
                )
                .with("capabilities", Val::Bool(true))
                .with("featured", Val::Bool(true))
                .with("for_picker", Val::Bool(true))
                .with("fast_custom_probe", Val::Bool(false))
                .with("refresh", refresh.clone())
                .with("probe_custom_providers", refresh.clone())
                .with(
                    "probe_current_custom_provider",
                    Val::Bool(!world.is_true(&refresh).await?),
                )
                .with(
                    "non_blocking_catalogs",
                    Val::Bool(!world.is_true(&refresh).await?),
                ),
        )
        .await?;
        call(
            world,
            "hermes_cli.inventory:_apply_limits",
            Args::new([item(world, &payload, &text("providers")).await?]),
        )
        .await?;
        call(
            world,
            "hermes_cli.inventory:_apply_usage",
            Args::new([item(world, &payload, &text("providers")).await?])
                .with("context", ctx.clone()),
        )
        .await?;
        if !world.is_true(&refresh).await? {
            let mut warm_rows = item(world, &payload, &text("providers")).await?;
            if !(world
                .is_true(&world.call(&ctx, "allow_nous_plan", Args::default()).await?)
                .await?)
            {
                warm_rows = list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &warm_rows).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let row = thing_3;
                        if !(!equal(
                            world,
                            &world.call(&row, "get", Args::new([text("slug")])).await?,
                            &text("nous"),
                        )
                        .await?)
                        {
                            continue;
                        }
                        all_1.push(row.clone());
                    }
                    all_1
                });
            }
            call(
                world,
                "hermes_cli.inventory:_prewarm_pricing_async",
                Args::new([warm_rows.clone()])
                    .with(
                        "current_provider",
                        world.get(&ctx, "current_provider").await?,
                    )
                    .with(
                        "current_base_url",
                        world.get(&ctx, "current_base_url").await?,
                    ),
            )
            .await?;
        }
        Ok(payload.clone())
    })
}

/// `hermes_cli.inventory:_apply_limits`
fn apply_limits(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let logging = world.look_up("logging").await?;
        let datetime = Shared::of(world.look_up("datetime:datetime").await?);
        let _timezone = world.look_up("datetime:timezone").await?;
        let load_pool = world.look_up("agent.credential_pool:load_pool").await?;
        let read_credential_pool = world
            .look_up("hermes_cli.auth:read_credential_pool")
            .await?;
        let iso = world.closure(
            "hermes_cli.inventory:_apply_limits.<locals>.iso",
            &[],
            apply_limits_iso,
            vec![Param {
                name: "epoch",
                kind: "",
                default: None,
            }],
            &[("datetime", &datetime)],
        );
        let pooled = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .call(&read_credential_pool, "__call__", Args::default())
                            .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let slug_2 = part_4;
                let entries = part_5;
                if !world.is_true(&entries).await? {
                    continue;
                }
                all_1.push(slug_2.clone());
            }
            all_1
        })
        .await?;
        let mut state = Val::None;
        let mut each_6 = Each::of(world, &rows).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let row = thing_7;
            let slug = call(
                world,
                "builtins:str",
                Args::new([{
                    let first_8 = world.call(&row, "get", Args::new([text("slug")])).await?;
                    if world.is_true(&first_8).await? {
                        first_8
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
            if (!contains(world, &pooled, &slug).await?)
                || world
                    .is_true(
                        &world
                            .call(&row, "get", Args::new([text("is_user_defined")]))
                            .await?,
                    )
                    .await?
                || world
                    .is_true(
                        &world
                            .call(&row, "get", Args::new([text("plan_usage")]))
                            .await?,
                    )
                    .await?
            {
                continue;
            }
            let mut done_9 = block(async {
                state = world
                    .call(
                        &world
                            .call(&load_pool, "__call__", Args::new([slug.clone()]))
                            .await?,
                        "limit_state",
                        Args::new([{
                            let first_10 =
                                world.call(&row, "get", Args::new([text("models")])).await?;
                            if world.is_true(&first_10).await? {
                                first_10
                            } else {
                                list(vec![])
                            }
                        }]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_11) = &done_9 {
                let error_11 = error_11.clone();
                if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                    done_9 = block(async {
                        world
                            .call(
                                &world
                                    .call(
                                        &logging,
                                        "getLogger",
                                        Args::new([text("hermes_cli.inventory")]),
                                    )
                                    .await?,
                                "debug",
                                Args::new([text("Pool limit read failed for %s"), slug.clone()])
                                    .with("exc_info", error_11.clone()),
                            )
                            .await?;
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_9? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if state.is_none() {
                continue;
            }
            if equal(
                world,
                &item(world, &state, &text("scope")).await?,
                &text("account"),
            )
            .await?
            {
                put_item(world, &row, &text("limit"), {
                    let new_12 = NewDict::default();
                    new_12.put(text("scope"), text("account"));
                    new_12.put(
                        text("resets_at"),
                        world
                            .call(
                                &iso,
                                "__call__",
                                Args::new([item(world, &state, &text("resets_at")).await?]),
                            )
                            .await?,
                    );
                    new_12.done()
                })
                .await?;
            } else {
                put_item(world, &row, &text("limit"), {
                    let new_13 = NewDict::default();
                    new_13.put(text("scope"), text("models"));
                    new_13.put(text("models"), {
                        let new_14 = NewDict::default();
                        let mut each_15 = Each::of(
                            world,
                            &world
                                .call(
                                    &item(world, &state, &text("models")).await?,
                                    "items",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_16) = each_15.next(world).await? {
                            let [part_17, part_18] = unpack(world, &thing_16).await?;
                            let m = part_17;
                            let at = part_18;
                            new_14.put(
                                m.clone(),
                                world
                                    .call(&iso, "__call__", Args::new([at.clone()]))
                                    .await?,
                            );
                        }
                        new_14.done()
                    });
                    new_13.done()
                })
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.inventory:_apply_limits.<locals>.iso`
fn apply_limits_iso(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let epoch = locals.take("epoch");
        let datetime = locals.shared("datetime");
        world
            .call(
                &world
                    .call(
                        &datetime.get(),
                        "fromtimestamp",
                        Args::new([
                            epoch.clone(),
                            world.look_up("hermes_cli.inventory:UTC").await?,
                        ]),
                    )
                    .await?,
                "isoformat",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.inventory:_session_usage`
fn session_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let route = locals.take("route");
        let requests = locals.take("requests");
        let token_identity = world
            .look_up("agent.account_usage_cache:_token_identity")
            .await?;
        let cached_account_usage = world
            .look_up("agent.account_usage_cache:cached_account_usage")
            .await?;
        let last_known_account_usage = world
            .look_up("agent.account_usage_cache:last_known_account_usage")
            .await?;
        let snapshot_is_stale = world
            .look_up("agent.account_usage_cache:snapshot_is_stale")
            .await?;
        let wire_last_known = world
            .look_up("hermes_cli.model_picker_usage:wire_last_known")
            .await?;
        let wire_usage_windows = world
            .look_up("hermes_cli.model_picker_usage:wire_usage_windows")
            .await?;
        if !(world
            .is_true(&world.call(&route, "proven", Args::default()).await?)
            .await?)
        {
            world
                .call(&row, "pop", Args::new([text("usage"), Val::None]))
                .await?;
            world
                .call(&row, "pop", Args::new([text("plan_usage"), Val::None]))
                .await?;
            return Ok(Val::None);
        }
        if equal(world, &world.get(&route, "provider").await?, &text("nous")).await? {
            return Ok(Val::None);
        }
        world
            .call(&row, "pop", Args::new([text("usage"), Val::None]))
            .await?;
        world
            .call(&row, "pop", Args::new([text("plan_usage"), Val::None]))
            .await?;
        let slug = world.get(&route, "provider").await?;
        let slot = {
            let new_1 = NewDict::default();
            new_1.put(
                text("identity_id"),
                world
                    .call(
                        &token_identity,
                        "__call__",
                        Args::new([slug.clone(), world.get(&route, "credential").await?]),
                    )
                    .await?,
            );
            new_1.put(text("base_url"), world.get(&route, "base_url").await?);
            new_1.done()
        };
        world
            .call(
                &requests,
                "append",
                Args::new([{
                    let new_2 = NewDict::default();
                    new_2.put(text("provider"), slug.clone());
                    new_2.put(text("api_key"), world.get(&route, "credential").await?);
                    new_2.all(&slot, world).await?;
                    new_2.done()
                }]),
            )
            .await?;
        let snapshot = world
            .call(
                &cached_account_usage,
                "__call__",
                Args::new([slug.clone()])
                    .with("session", Val::Bool(true))
                    .all_named(&slot, world)
                    .await?,
            )
            .await?;
        let known = world
            .call(
                &wire_last_known,
                "__call__",
                Args::new([world
                    .call(
                        &last_known_account_usage,
                        "__call__",
                        Args::new([slug.clone(), snapshot.clone()])
                            .all_named(&slot, world)
                            .await?,
                    )
                    .await?]),
            )
            .await?;
        if world.is_true(&known).await? {
            put_item(world, &row, &text("usage"), {
                let new_3 = NewDict::default();
                new_3.put(text("windows"), list(vec![]));
                new_3.put(text("last_known"), known.clone());
                new_3.done()
            })
            .await?;
        } else if world.is_true(&snapshot).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &snapshot_is_stale,
                            "__call__",
                            Args::new([snapshot.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            put_item(world, &row, &text("usage"), {
                let new_4 = NewDict::default();
                new_4.put(
                    text("windows"),
                    world
                        .call(
                            &wire_usage_windows,
                            "__call__",
                            Args::new([snapshot.clone()]),
                        )
                        .await?,
                );
                new_4.done()
            })
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.inventory:_apply_usage`
fn apply_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let context = locals.take("context");
        let declared_account_usage_policy = world
            .look_up("agent.account_usage:declared_account_usage_policy")
            .await?;
        let account_usage_refresh_failed = world
            .look_up("agent.account_usage_cache:account_usage_refresh_failed")
            .await?;
        let cached_account_usage = world
            .look_up("agent.account_usage_cache:cached_account_usage")
            .await?;
        let has_account_usage = world
            .look_up("agent.account_usage_cache:has_account_usage")
            .await?;
        let last_known_account_usage = world
            .look_up("agent.account_usage_cache:last_known_account_usage")
            .await?;
        let refresh_account_usage_async = world
            .look_up("agent.account_usage_cache:refresh_account_usage_async")
            .await?;
        let refresh_account_usage_entries_async = world
            .look_up("agent.account_usage_cache:refresh_account_usage_entries_async")
            .await?;
        let snapshot_is_stale = world
            .look_up("agent.account_usage_cache:snapshot_is_stale")
            .await?;
        let read_credential_pool = world
            .look_up("hermes_cli.auth:read_credential_pool")
            .await?;
        let persistent_background_usage = world
            .look_up("hermes_cli.model_picker_usage:persistent_background_usage")
            .await?;
        let usage_display_config = world
            .look_up("hermes_cli.model_picker_usage:usage_display_config")
            .await?;
        let wire_last_known = world
            .look_up("hermes_cli.model_picker_usage:wire_last_known")
            .await?;
        let wire_windows = world
            .look_up("hermes_cli.model_picker_usage:wire_usage_windows")
            .await?;
        let account_resets_at = world.closure(
            "hermes_cli.inventory:_apply_usage.<locals>._account_resets_at",
            &[],
            apply_usage_account_resets_at,
            vec![
                Param {
                    name: "snapshot",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "live_cooldown_until",
                    kind: "",
                    default: None,
                },
            ],
            &[],
        );
        let wanted = list(vec![]);
        let entry_requests = list(vec![]);
        let pooled_sizes = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .call(&read_credential_pool, "__call__", Args::default())
                            .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let slug_2 = part_4;
                let entries = part_5;
                if !world.is_true(&entries).await? {
                    continue;
                }
                new_1.put(
                    slug_2.clone(),
                    call(world, "builtins:len", Args::new([entries.clone()])).await?,
                );
            }
            new_1.done()
        };
        let mut is_native_anthropic_host = Val::None;
        let mut native_ambient_route = Val::None;
        let mut snapshot = Val::None;
        let mut usage = Val::None;
        let mut last_known = Val::None;
        let mut windows = Val::None;
        let mut each_6 = Each::of(world, &rows).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let row = thing_7;
            let slug = call(
                world,
                "builtins:str",
                Args::new([{
                    let first_8 = world.call(&row, "get", Args::new([text("slug")])).await?;
                    if world.is_true(&first_8).await? {
                        first_8
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
            if !world.is_true(&slug).await?
                || world
                    .is_true(
                        &world
                            .call(&row, "get", Args::new([text("is_user_defined")]))
                            .await?,
                    )
                    .await?
            {
                continue;
            }
            let route = if world.is_true(&context).await? {
                world.get(&context, "session_route").await?
            } else {
                Val::None
            };
            if world.is_true(&route).await?
                && (contains(
                    world,
                    &Val::tuple([text(""), slug.clone()]),
                    &world.get(&route, "provider").await?,
                )
                .await?)
                && (!(world
                    .is_true(&world.call(&route, "proven", Args::default()).await?)
                    .await?)
                    || (ordered(
                        world,
                        &world
                            .call(&pooled_sizes, "get", Args::new([slug.clone(), Val::Int(0)]))
                            .await?,
                        &Val::Int(2),
                        std::cmp::Ordering::is_lt,
                    )
                    .await?))
            {
                call(
                    world,
                    "hermes_cli.inventory:_session_usage",
                    Args::new([row.clone(), route.clone(), entry_requests.clone()]),
                )
                .await?;
                continue;
            }
            if matches!(
                world
                    .call(&row, "get", Args::new([text("authenticated")]))
                    .await?,
                Val::Bool(false)
            ) {
                continue;
            }
            if (equal(world, &slug, &text("anthropic")).await?)
                && world.is_true(&context).await?
                && (equal(
                    world,
                    &world.get(&context, "current_provider").await?,
                    &slug,
                )
                .await?)
            {
                is_native_anthropic_host = world
                    .look_up("agent.anthropic_credentials:is_native_anthropic_host")
                    .await?;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &is_native_anthropic_host,
                                "__call__",
                                Args::new([world.get(&context, "current_base_url").await?]),
                            )
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
            }
            let mut supports_usage = world
                .call(&has_account_usage, "__call__", Args::new([slug.clone()]))
                .await?;
            let policy = if world.is_true(&supports_usage).await? {
                world
                    .call(
                        &declared_account_usage_policy,
                        "__call__",
                        Args::new([slug.clone()]),
                    )
                    .await?
            } else {
                Val::None
            };
            if world.is_true(&policy).await?
                && (equal(
                    world,
                    &item(world, &policy, &text("fetch_mode")).await?,
                    &text("on_demand"),
                )
                .await?)
            {
                if ordered(
                    world,
                    &world
                        .call(&pooled_sizes, "get", Args::new([slug.clone(), Val::Int(0)]))
                        .await?,
                    &Val::Int(2),
                    std::cmp::Ordering::is_lt,
                )
                .await?
                {
                    put_item(world, &row, &text("usage"), {
                        let new_9 = NewDict::default();
                        new_9.put(text("on_demand"), Val::Bool(true));
                        new_9
                            .all(
                                &world
                                    .call(
                                        &usage_display_config,
                                        "__call__",
                                        Args::new([policy.clone()]),
                                    )
                                    .await?,
                                world,
                            )
                            .await?;
                        new_9.done()
                    })
                    .await?;
                    continue;
                }
                supports_usage = Val::Bool(false);
            }
            if ordered(
                world,
                &world
                    .call(&pooled_sizes, "get", Args::new([slug.clone(), Val::Int(0)]))
                    .await?,
                &Val::Int(2),
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                if !world.is_true(&supports_usage).await? {
                    continue;
                }
                if contains(
                    world,
                    &Val::tuple([text("openrouter"), text("openai-codex")]),
                    &slug,
                )
                .await?
                {
                    native_ambient_route = world
                        .look_up("agent.allowance.route:native_ambient_route")
                        .await?;
                    if !(world
                        .is_true(
                            &world
                                .call(&native_ambient_route, "__call__", Args::new([slug.clone()]))
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                }
                world
                    .call(&wanted, "append", Args::new([slug.clone()]))
                    .await?;
                snapshot = world
                    .call(&cached_account_usage, "__call__", Args::new([slug.clone()]))
                    .await?;
                if world.is_true(&policy).await?
                    && (equal(
                        world,
                        &item(world, &policy, &text("display_mode")).await?,
                        &text("persistent"),
                    )
                    .await?)
                {
                    usage = world
                        .call(
                            &persistent_background_usage,
                            "__call__",
                            Args::new([policy.clone(), snapshot.clone()])
                                .with(
                                    "fresh",
                                    Val::Bool(
                                        !snapshot.is_none()
                                            && !(world
                                                .is_true(
                                                    &world
                                                        .call(
                                                            &snapshot_is_stale,
                                                            "__call__",
                                                            Args::new([snapshot.clone()]),
                                                        )
                                                        .await?,
                                                )
                                                .await?),
                                    ),
                                )
                                .with(
                                    "refresh_failed",
                                    world
                                        .call(
                                            &account_usage_refresh_failed,
                                            "__call__",
                                            Args::new([slug.clone()]),
                                        )
                                        .await?,
                                ),
                        )
                        .await?;
                    if !usage.is_none() {
                        put_item(world, &row, &text("usage"), usage.clone()).await?;
                    }
                    continue;
                }
                last_known = world
                    .call(
                        &wire_last_known,
                        "__call__",
                        Args::new([world
                            .call(
                                &last_known_account_usage,
                                "__call__",
                                Args::new([slug.clone(), snapshot.clone()]),
                            )
                            .await?]),
                    )
                    .await?;
                if world.is_true(&last_known).await? {
                    put_item(world, &row, &text("usage"), {
                        let new_10 = NewDict::default();
                        new_10.put(text("windows"), list(vec![]));
                        new_10.put(text("last_known"), last_known.clone());
                        new_10.done()
                    })
                    .await?;
                    continue;
                }
                windows = world
                    .call(&wire_windows, "__call__", Args::new([snapshot.clone()]))
                    .await?;
                if world.is_true(&windows).await?
                    && !(world
                        .is_true(
                            &world
                                .call(
                                    &snapshot_is_stale,
                                    "__call__",
                                    Args::new([snapshot.clone()]),
                                )
                                .await?,
                        )
                        .await?)
                {
                    put_item(world, &row, &text("usage"), {
                        let new_11 = NewDict::default();
                        new_11.put(text("windows"), windows.clone());
                        new_11.done()
                    })
                    .await?;
                }
                continue;
            }
            let accounts = call(
                world,
                "hermes_cli.inventory:_pool_usage_accounts",
                Args::new([
                    slug.clone(),
                    wire_windows.clone(),
                    account_resets_at.clone(),
                    entry_requests.clone(),
                ]),
            )
            .await?;
            if !accounts.is_none() {
                put_item(world, &row, &text("usage"), {
                    let new_12 = NewDict::default();
                    new_12.put(text("accounts"), accounts.clone());
                    new_12.done()
                })
                .await?;
            }
        }
        world
            .call(
                &refresh_account_usage_async,
                "__call__",
                Args::new([wanted.clone()]),
            )
            .await?;
        world
            .call(
                &refresh_account_usage_entries_async,
                "__call__",
                Args::new([entry_requests.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.inventory:_apply_usage.<locals>._account_resets_at`
fn apply_usage_account_resets_at(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let snapshot = locals.take("snapshot");
        let live_cooldown_until = locals.take("live_cooldown_until");
        let resets = list(vec![]);
        if world.is_true(&live_cooldown_until).await? {
            world
                .call(
                    &resets,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.inventory:_iso_from_epoch",
                        Args::new([live_cooldown_until.clone()]),
                    )
                    .await?]),
                )
                .await?;
        }
        let mut each_1 = Each::of(
            world,
            &if world.is_true(&snapshot).await? {
                world.get(&snapshot, "windows").await?
            } else {
                Val::tuple([])
            },
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let window = thing_2;
            if (!equal(world, &world.get(&window, "scope").await?, &text("account")).await?)
                || (world.get(&window, "used_percent").await?.is_none())
                || (world.get(&window, "reset_at").await?.is_none())
            {
                continue;
            }
            if ordered(
                world,
                &call(
                    world,
                    "builtins:float",
                    Args::new([world.get(&window, "used_percent").await?]),
                )
                .await?,
                &world
                    .look_up("hermes_cli.inventory:_EXHAUSTED_WINDOW_PERCENT")
                    .await?,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                world
                    .call(
                        &resets,
                        "append",
                        Args::new([world
                            .call(
                                &world.get(&window, "reset_at").await?,
                                "isoformat",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?;
            }
        }
        Ok(if world.is_true(&resets).await? {
            call(world, "builtins:max", Args::new([resets.clone()])).await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.inventory:_iso_from_epoch`
fn iso_from_epoch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let epoch = locals.take("epoch");
        let datetime = world.look_up("datetime:datetime").await?;
        let _timezone = world.look_up("datetime:timezone").await?;
        world
            .call(
                &world
                    .call(
                        &datetime,
                        "fromtimestamp",
                        Args::new([
                            call(world, "builtins:float", Args::new([epoch.clone()])).await?,
                            world.look_up("hermes_cli.inventory:UTC").await?,
                        ]),
                    )
                    .await?,
                "isoformat",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.inventory:_usage_fetch_mode`
fn usage_fetch_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let account_usage_policy = world
            .look_up("agent.account_usage:account_usage_policy")
            .await?;
        item(
            world,
            &world
                .call(&account_usage_policy, "__call__", Args::new([slug.clone()]))
                .await?,
            &text("fetch_mode"),
        )
        .await
    })
}

/// `hermes_cli.inventory:_pool_usage_accounts`
fn pool_usage_accounts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let wire_windows = locals.take("wire_windows");
        let account_resets_at = locals.take("account_resets_at");
        let entry_requests = locals.take("entry_requests");
        let logging = world.look_up("logging").await?;
        let time = world.look_up("time").await?;
        let identity_id_for = world
            .look_up("agent.account_usage_cache:_identity_id_for")
            .await?;
        let cached_account_usage = world
            .look_up("agent.account_usage_cache:cached_account_usage")
            .await?;
        let has_account_usage = world
            .look_up("agent.account_usage_cache:has_account_usage")
            .await?;
        let snapshot_is_stale = world
            .look_up("agent.account_usage_cache:snapshot_is_stale")
            .await?;
        let status_dead = world.look_up("agent.credential_pool:STATUS_DEAD").await?;
        let exhausted_until = world
            .look_up("agent.credential_pool:_exhausted_until")
            .await?;
        let load_pool = world.look_up("agent.credential_pool:load_pool").await?;
        let mut entries = Val::None;
        let mut active_token = Val::None;
        let mut done_1 = block(async {
            if equal(world, &slug, &text("anthropic")).await? {
                let anthropic_usage_rows = world
                    .look_up("agent.allowance.anthropic:anthropic_usage_rows")
                    .await?;
                let anthropic_usage_token = world
                    .look_up("agent.allowance.anthropic:anthropic_usage_token")
                    .await?;
                entries = world
                    .call(&anthropic_usage_rows, "__call__", Args::default())
                    .await?;
                active_token = world
                    .call(
                        &anthropic_usage_token,
                        "__call__",
                        Args::new([entries.clone()]),
                    )
                    .await?;
            } else {
                entries = call(
                    world,
                    "builtins:list",
                    Args::new([world
                        .call(
                            &world
                                .call(&load_pool, "__call__", Args::new([slug.clone()]))
                                .await?,
                            "entries",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
                active_token = Val::None;
            }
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
                                .call(
                                    &logging,
                                    "getLogger",
                                    Args::new([text("hermes_cli.inventory")]),
                                )
                                .await?,
                            "debug",
                            Args::new([text("Pool usage read failed for %s"), slug.clone()])
                                .with("exc_info", error_2.clone()),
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
        if !world.is_true(&entries).await? {
            return Ok(Val::None);
        }
        let live = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &entries).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let e = thing_5;
                if !(!equal(world, &world.get(&e, "last_status").await?, &status_dead).await?) {
                    continue;
                }
                all_3.push(e.clone());
            }
            all_3
        });
        let sole = Val::Bool(
            ordered(
                world,
                &call(world, "builtins:len", Args::new([live.clone()])).await?,
                &Val::Int(1),
                std::cmp::Ordering::is_le,
            )
            .await?,
        );
        let supports_usage = {
            let first_6 = world
                .call(&has_account_usage, "__call__", Args::new([slug.clone()]))
                .await?;
            if world.is_true(&first_6).await? {
                Val::Bool(
                    !equal(
                        world,
                        &call(
                            world,
                            "hermes_cli.inventory:_usage_fetch_mode",
                            Args::new([slug.clone()]),
                        )
                        .await?,
                        &text("on_demand"),
                    )
                    .await?,
                )
            } else {
                first_6
            }
        };
        let now = world.call(&time, "time", Args::default()).await?;
        let accounts = list(vec![]);
        let seen = NewDict::default().done();
        let mut destination_bound = Val::None;
        let mut state = Val::None;
        let mut existing = Val::None;
        let mut rank = Val::None;
        let mut each_7 = Each::of(world, &entries).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let entry = thing_8;
            let identity_id = world
                .call(
                    &identity_id_for,
                    "__call__",
                    Args::new([slug.clone(), entry.clone()]),
                )
                .await?;
            let host = call(
                world,
                "hermes_cli.inventory:_pool_entry_host",
                Args::new([slug.clone(), entry.clone()]),
            )
            .await?;
            let dedupe_key = Val::tuple([slug.clone(), host.clone(), identity_id.clone()]);
            let is_dead = Val::Bool(
                equal(
                    world,
                    &world.get(&entry, "last_status").await?,
                    &status_dead,
                )
                .await?,
            );
            let mut can_poll = {
                let first_12 = supports_usage.clone();
                if world.is_true(&first_12).await? {
                    {
                        let first_11 = Val::Bool(!world.is_true(&is_dead).await?);
                        if world.is_true(&first_11).await? {
                            {
                                let first_10 =
                                    Val::Bool(!equal(world, &slug, &text("anthropic")).await?);
                                if world.is_true(&first_10).await? {
                                    first_10
                                } else {
                                    {
                                        let first_9 = call(
                                            world,
                                            "builtins:bool",
                                            Args::new([active_token.clone()]),
                                        )
                                        .await?;
                                        if world.is_true(&first_9).await? {
                                            Val::Bool(
                                                equal(
                                                    world,
                                                    &world.get(&entry, "runtime_api_key").await?,
                                                    &active_token,
                                                )
                                                .await?,
                                            )
                                        } else {
                                            first_9
                                        }
                                    }
                                }
                            }
                        } else {
                            first_11
                        }
                    }
                } else {
                    first_12
                }
            };
            let base_url = if world.is_true(&can_poll).await? {
                call(
                    world,
                    "hermes_cli.inventory:_pool_entry_route_base_url",
                    Args::new([slug.clone(), entry.clone()]),
                )
                .await?
            } else {
                Val::None
            };
            if world.is_true(&can_poll).await?
                && (contains(
                    world,
                    &Val::tuple([text("openrouter"), text("openai-codex")]),
                    &slug,
                )
                .await?)
            {
                destination_bound = world
                    .look_up("agent.allowance.route:destination_bound")
                    .await?;
                can_poll = world
                    .call(
                        &destination_bound,
                        "__call__",
                        Args::new([
                            slug.clone(),
                            base_url.clone(),
                            world.get(&entry, "runtime_api_key").await?,
                        ]),
                    )
                    .await?;
            }
            let snapshot = if world.is_true(&can_poll).await? {
                world
                    .call(
                        &cached_account_usage,
                        "__call__",
                        Args::new([slug.clone()])
                            .with("identity_id", identity_id.clone())
                            .with("base_url", base_url.clone()),
                    )
                    .await?
            } else {
                Val::None
            };
            let stale = world
                .call(
                    &snapshot_is_stale,
                    "__call__",
                    Args::new([snapshot.clone()]),
                )
                .await?;
            let windows = if !world.is_true(&stale).await? {
                world
                    .call(&wire_windows, "__call__", Args::new([snapshot.clone()]))
                    .await?
            } else {
                list(vec![])
            };
            let cooldown_until = if world.is_true(&is_dead).await? {
                Val::None
            } else {
                world
                    .call(
                        &exhausted_until,
                        "__call__",
                        Args::new([entry.clone()]).with("sole_credential", sole.clone()),
                    )
                    .await?
            };
            let live_cooldown = if world.is_true(&cooldown_until).await?
                && (ordered(world, &cooldown_until, &now, std::cmp::Ordering::is_gt).await?)
            {
                cooldown_until.clone()
            } else {
                Val::None
            };
            let quota_exhausted = {
                let first_17 = call(world, "builtins:bool", Args::new([windows.clone()])).await?;
                if world.is_true(&first_17).await? {
                    Val::Bool({
                        let mut found_13 = false;
                        let mut each_15 = Each::of(world, &windows).await?;
                        'search_14: while let Some(thing_16) = each_15.next(world).await? {
                            let w = thing_16;
                            if ((equal(
                                world,
                                &world.call(&w, "get", Args::new([text("scope")])).await?,
                                &text("account"),
                            )
                            .await?)
                                && (!world
                                    .call(&w, "get", Args::new([text("used_percent")]))
                                    .await?
                                    .is_none())
                                && (ordered(
                                    world,
                                    &call(
                                        world,
                                        "builtins:float",
                                        Args::new([item(world, &w, &text("used_percent")).await?]),
                                    )
                                    .await?,
                                    &world
                                        .look_up("hermes_cli.inventory:_EXHAUSTED_WINDOW_PERCENT")
                                        .await?,
                                    std::cmp::Ordering::is_ge,
                                )
                                .await?))
                            {
                                found_13 = true;
                                break 'search_14;
                            }
                        }
                        found_13
                    })
                } else {
                    first_17
                }
            };
            if world.is_true(&is_dead).await? {
                state = text("unavailable");
            } else if !live_cooldown.is_none() || world.is_true(&quota_exhausted).await? {
                state = text("limited");
            } else if snapshot.is_none()
                || world.is_true(&stale).await?
                || !world.is_true(&windows).await?
            {
                state = text("unknown");
            } else {
                state = text("ready");
            }
            let account_row = {
                let new_18 = NewDict::default();
                new_18.put(text("id"), identity_id.clone());
                new_18.put(
                    text("label"),
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_19 = world.get(&entry, "label").await?;
                            if world.is_true(&first_19).await? {
                                first_19
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                );
                new_18.put(text("windows"), windows.clone());
                new_18.put(text("state"), state.clone());
                new_18.put(
                    text("resets_at"),
                    world
                        .call(
                            &account_resets_at,
                            "__call__",
                            Args::new([snapshot.clone(), live_cooldown.clone()]),
                        )
                        .await?,
                );
                new_18.done()
            };
            if contains(world, &seen, &dedupe_key).await? {
                existing = item(world, &seen, &dedupe_key).await?;
                rank = {
                    let new_20 = NewDict::default();
                    new_20.put(text("limited"), Val::Int(3));
                    new_20.put(text("ready"), Val::Int(2));
                    new_20.put(text("unknown"), Val::Int(1));
                    new_20.put(text("unavailable"), Val::Int(0));
                    new_20.done()
                };
                if ordered(
                    world,
                    &world
                        .call(
                            &rank,
                            "get",
                            Args::new([
                                item(world, &account_row, &text("state")).await?,
                                Val::Int(0),
                            ]),
                        )
                        .await?,
                    &world
                        .call(
                            &rank,
                            "get",
                            Args::new([item(world, &existing, &text("state")).await?, Val::Int(0)]),
                        )
                        .await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    let new_21 = account_row.clone();
                    put_item(
                        world,
                        &accounts,
                        &world
                            .call(&accounts, "index", Args::new([existing.clone()]))
                            .await?,
                        new_21,
                    )
                    .await?;
                    put_item(world, &seen, &dedupe_key, account_row.clone()).await?;
                }
                continue;
            }
            put_item(world, &seen, &dedupe_key, account_row.clone()).await?;
            world
                .call(&accounts, "append", Args::new([account_row.clone()]))
                .await?;
            if world.is_true(&can_poll).await? {
                world
                    .call(
                        &entry_requests,
                        "append",
                        Args::new([{
                            let new_22 = NewDict::default();
                            new_22.put(text("provider"), slug.clone());
                            new_22.put(text("identity_id"), identity_id.clone());
                            new_22.put(text("base_url"), base_url.clone());
                            new_22
                                .put(text("api_key"), world.get(&entry, "runtime_api_key").await?);
                            new_22.done()
                        }]),
                    )
                    .await?;
            }
        }
        Ok({
            let first_23 = accounts.clone();
            if world.is_true(&first_23).await? {
                first_23
            } else {
                Val::None
            }
        })
    })
}

/// `hermes_cli.inventory:_pool_entry_host`
fn pool_entry_host(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let entry = locals.take("entry");
        let norm_url = world.look_up("agent.credential_pool:_norm_url").await?;
        if equal(world, &slug, &text("openai-codex")).await? {
            let codex_pool_route_base_url = world
                .look_up("hermes_cli.auth_codex:_codex_pool_route_base_url")
                .await?;
            return world
                .call(
                    &norm_url,
                    "__call__",
                    Args::new([world
                        .call(
                            &codex_pool_route_base_url,
                            "__call__",
                            Args::new([world.get(&entry, "runtime_base_url").await?]),
                        )
                        .await?]),
                )
                .await;
        }
        world
            .call(
                &norm_url,
                "__call__",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([entry.clone(), text("runtime_base_url"), Val::None]),
                )
                .await?]),
            )
            .await
    })
}

/// `hermes_cli.inventory:_pool_entry_route_base_url`
fn pool_entry_route_base_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let entry = locals.take("entry");
        if equal(world, &slug, &text("openai-codex")).await? {
            let codex_pool_route_base_url = world
                .look_up("hermes_cli.auth_codex:_codex_pool_route_base_url")
                .await?;
            return world
                .call(
                    &codex_pool_route_base_url,
                    "__call__",
                    Args::new([world.get(&entry, "runtime_base_url").await?]),
                )
                .await;
        }
        if equal(world, &slug, &text("openrouter")).await? {
            let openrouter_base_url = world
                .look_up("hermes_constants:OPENROUTER_BASE_URL")
                .await?;
            return Ok({
                let first_1 = world.get(&entry, "runtime_base_url").await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    openrouter_base_url.clone()
                }
            });
        }
        Ok({
            let first_2 = call(
                world,
                "builtins:getattr",
                Args::new([entry.clone(), text("runtime_base_url"), Val::None]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                Val::None
            }
        })
    })
}

/// `hermes_cli.inventory:build_aux_picker_rows`
fn build_aux_picker_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current_provider = locals.take("current_provider");
        let current_model = locals.take("current_model");
        let current_base_url = locals.take("current_base_url");
        let max_models = locals.take("max_models");
        let ctx = world
            .call(
                &call(
                    world,
                    "hermes_cli.inventory:load_picker_context",
                    Args::default(),
                )
                .await?,
                "with_overrides",
                Args::default()
                    .with("current_provider", current_provider.clone())
                    .with("current_model", current_model.clone())
                    .with("current_base_url", current_base_url.clone()),
            )
            .await?;
        let rows = item(
            world,
            &call(
                world,
                "hermes_cli.inventory:build_models_payload",
                Args::new([ctx.clone()])
                    .with("for_picker", Val::Bool(true))
                    .with("probe_custom_providers", Val::Bool(false))
                    .with("probe_current_custom_provider", Val::Bool(true))
                    .with("max_models", max_models.clone()),
            )
            .await?,
            &text("providers"),
        )
        .await?;
        call(
            world,
            "hermes_cli.inventory:_without_slug",
            Args::new([rows.clone(), text("moa")]),
        )
        .await
    })
}

/// `hermes_cli.inventory:format_aux_picker_entries`
fn format_aux_picker_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let current_provider = locals.take("current_provider");
        let current_base_url = locals.take("current_base_url");
        let entries = list(vec![]);
        let current_slug = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = current_provider.clone();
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
        let has_base_url = call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_2 = current_base_url.clone();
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
        .await?;
        let mut each_3 = Each::of(world, &rows).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let row = thing_4;
            let slug = call(
                world,
                "builtins:str",
                Args::new([{
                    let first_5 = world.call(&row, "get", Args::new([text("slug")])).await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
            let name = {
                let first_6 = world.call(&row, "get", Args::new([text("name")])).await?;
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    slug.clone()
                }
            };
            let total = {
                let first_8 = world
                    .call(&row, "get", Args::new([text("total_models")]))
                    .await?;
                if world.is_true(&first_8).await? {
                    first_8
                } else {
                    call(
                        world,
                        "builtins:len",
                        Args::new([{
                            let first_7 =
                                world.call(&row, "get", Args::new([text("models")])).await?;
                            if world.is_true(&first_7).await? {
                                first_7
                            } else {
                                list(vec![])
                            }
                        }]),
                    )
                    .await?
                }
            };
            let model_hint = if world.is_true(&total).await? {
                {
                    let mut shown_9 = String::new();
                    shown_9.push_str(" — ");
                    shown_9 += &shown(world, &total, ' ', "").await?;
                    shown_9.push_str(" models");
                    Val::from(shown_9)
                }
            } else {
                text("")
            };
            let marker = if (equal(
                world,
                &world.call(&slug, "lower", Args::default()).await?,
                &current_slug,
            )
            .await?)
                && world.is_true(&current_slug).await?
                && !world.is_true(&has_base_url).await?
            {
                text("  ← current")
            } else {
                text("")
            };
            world
                .call(
                    &entries,
                    "append",
                    Args::new([Val::tuple([
                        slug.clone(),
                        {
                            let mut shown_10 = String::new();
                            shown_10 += &shown(world, &name, ' ', "").await?;
                            shown_10 += &shown(world, &model_hint, ' ', "").await?;
                            shown_10 += &shown(world, &marker, ' ', "").await?;
                            Val::from(shown_10)
                        },
                        call(
                            world,
                            "builtins:list",
                            Args::new([{
                                let first_11 =
                                    world.call(&row, "get", Args::new([text("models")])).await?;
                                if world.is_true(&first_11).await? {
                                    first_11
                                } else {
                                    list(vec![])
                                }
                            }]),
                        )
                        .await?,
                    ])]),
                )
                .await?;
        }
        Ok(entries.clone())
    })
}

/// `hermes_cli.inventory:_reasoning_catalog_reader`
fn reasoning_catalog_reader(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let mut nous_model_reasoning_capabilities = Val::None;
        let mut openrouter_model_reasoning_capabilities = Val::None;
        let mut warm_nous_reasoning_caps_async = Val::None;
        let mut warm_openrouter_reasoning_caps_async = Val::None;
        let mut done_1 = block(async {
            nous_model_reasoning_capabilities = world
                .look_up("hermes_cli.models_reasoning_caps:nous_model_reasoning_capabilities")
                .await?;
            openrouter_model_reasoning_capabilities = world
                .look_up("hermes_cli.models_reasoning_caps:openrouter_model_reasoning_capabilities")
                .await?;
            warm_nous_reasoning_caps_async = world
                .look_up("hermes_cli.models_reasoning_caps:warm_nous_reasoning_caps_async")
                .await?;
            warm_openrouter_reasoning_caps_async = world
                .look_up("hermes_cli.models_reasoning_caps:warm_openrouter_reasoning_caps_async")
                .await?;
            Ok(Flow::Next)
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
        let readers = {
            let new_3 = NewDict::default();
            new_3.put(
                text("nous"),
                Val::tuple([
                    warm_nous_reasoning_caps_async.clone(),
                    nous_model_reasoning_capabilities.clone(),
                ]),
            );
            new_3.put(
                text("openrouter"),
                Val::tuple([
                    warm_openrouter_reasoning_caps_async.clone(),
                    openrouter_model_reasoning_capabilities.clone(),
                ]),
            );
            new_3.done()
        };
        if !contains(world, &readers, &slug).await? {
            return Ok(Val::None);
        }
        let [part_4, part_5] = unpack(world, &item(world, &readers, &slug).await?).await?;
        let warm = part_4;
        let read = part_5;
        world.call(&warm, "__call__", Args::default()).await?;
        Ok(read.clone())
    })
}

/// `hermes_cli.inventory:_apply_capabilities`
fn apply_capabilities(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let metadata_config = locals.shared("metadata_config");
        let daybreak_offered = world
            .look_up("agent.codex_service_tiers:daybreak_offered")
            .await?;
        let extended_context_window = world
            .look_up("agent.codex_service_tiers:extended_context_window")
            .await?;
        let persistent_offered = world
            .look_up("agent.codex_service_tiers:persistent_offered")
            .await?;
        let ultrafast_offered = world
            .look_up("agent.codex_service_tiers:ultrafast_offered")
            .await?;
        let explicit_route_efforts = Shared::of(
            world
                .look_up("agent.reasoning_effort:explicit_route_efforts")
                .await?,
        );
        let model_supports_ultrafast = world
            .look_up("hermes_cli.models:model_supports_ultrafast")
            .await?;
        let resolve_fast_mode_overrides = world
            .look_up("hermes_cli.models:resolve_fast_mode_overrides")
            .await?;
        let explicit_efforts = world.closure(
            "hermes_cli.inventory:_apply_capabilities.<locals>._explicit_efforts",
            &[],
            apply_capabilities_explicit_efforts,
            vec![
                Param {
                    name: "slug",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "model",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "base_url",
                    kind: "",
                    default: None,
                },
            ],
            &[
                ("explicit_route_efforts", &explicit_route_efforts),
                ("metadata_config", &metadata_config),
            ],
        );
        let mut get_model_capabilities = Val::None;
        let mut done_1 = block(async {
            get_model_capabilities = world
                .look_up("agent.models_dev:get_model_capabilities")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    get_model_capabilities = Val::None;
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
        let model_cfg = world
            .call(
                &{
                    let first_3 = metadata_config.get();
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        NewDict::default().done()
                    }
                },
                "get",
                Args::new([text("model")]),
            )
            .await?;
        let app_server = {
            let first_5 = Val::Bool(
                world
                    .is_instance(&model_cfg, &world.name("builtins:dict")?)
                    .await?,
            );
            if world.is_true(&first_5).await? {
                Val::Bool(
                    equal(
                        world,
                        &world
                            .call(
                                &world
                                    .call(
                                        &call(
                                            world,
                                            "builtins:str",
                                            Args::new([{
                                                let first_4 = world
                                                    .call(
                                                        &model_cfg,
                                                        "get",
                                                        Args::new([text("openai_runtime")]),
                                                    )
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
                        &text("codex_app_server"),
                    )
                    .await?,
                )
            } else {
                first_5
            }
        };
        let mut model = Val::None;
        let mut reasoning = Val::None;
        let mut meta = Val::None;
        let mut fast = Val::None;
        let mut entry = Val::None;
        let mut window = Val::None;
        let mut levels = Val::None;
        let mut detail = Val::None;
        let mut each_6 = Each::of(world, &rows).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let row = thing_7;
            let slug = {
                let first_8 = world.call(&row, "get", Args::new([text("slug")])).await?;
                if world.is_true(&first_8).await? {
                    first_8
                } else {
                    text("")
                }
            };
            if equal(world, &slug, &text("moa")).await? {
                put_item(world, &row, &text("capabilities"), {
                    let new_9 = NewDict::default();
                    let mut each_10 = Each::of(world, &{
                        let first_12 = world.call(&row, "get", Args::new([text("models")])).await?;
                        if world.is_true(&first_12).await? {
                            first_12
                        } else {
                            list(vec![])
                        }
                    })
                    .await?;
                    while let Some(thing_11) = each_10.next(world).await? {
                        let m = thing_11;
                        new_9.put(m.clone(), {
                            let new_13 = NewDict::default();
                            new_13.put(text("fast"), Val::Bool(false));
                            new_13.put(text("reasoning"), Val::Bool(false));
                            new_13.done()
                        });
                    }
                    new_9.done()
                })
                .await?;
                continue;
            }
            let caps = NewDict::default().done();
            let read_reasoning_catalog = call(
                world,
                "hermes_cli.inventory:_reasoning_catalog_reader",
                Args::new([world.call(&slug, "lower", Args::default()).await?]),
            )
            .await?;
            let mut each_14 = Each::of(world, &{
                let first_16 = world.call(&row, "get", Args::new([text("models")])).await?;
                if world.is_true(&first_16).await? {
                    first_16
                } else {
                    list(vec![])
                }
            })
            .await?;
            while let Some(thing_15) = each_14.next(world).await? {
                model = thing_15;
                reasoning = Val::Bool(true);
                if !get_model_capabilities.is_none() && world.is_true(&slug).await? {
                    let mut done_17 = block(async {
                        meta = world
                            .call(
                                &get_model_capabilities,
                                "__call__",
                                Args::new([slug.clone(), model.clone()])
                                    .with("config", metadata_config.get()),
                            )
                            .await?;
                        if !meta.is_none()
                            && (!world.get(&meta, "supports_reasoning").await?.is_none())
                        {
                            reasoning = world.get(&meta, "supports_reasoning").await?;
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_18) = &done_17 {
                        let error_18 = error_18.clone();
                        if takes(world, &error_18, &world.name("builtins:Exception")?).await? {
                            done_17 = block(async {
                                reasoning = Val::Bool(true);
                                Ok(Flow::Next)
                            })
                            .await;
                        }
                    }
                    match done_17? {
                        Flow::Next => {}
                        Flow::Return(value) => return Ok(value),
                        Flow::Break => break,
                        Flow::Continue => continue,
                    }
                }
                fast = Val::Bool(
                    !world
                        .call(
                            &resolve_fast_mode_overrides,
                            "__call__",
                            Args::new([model.clone()])
                                .with("provider", slug.clone())
                                .with(
                                    "base_url",
                                    world
                                        .call(&row, "get", Args::new([text("api_url")]))
                                        .await?,
                                ),
                        )
                        .await?
                        .is_none(),
                );
                entry = {
                    let new_19 = NewDict::default();
                    new_19.put(text("fast"), fast.clone());
                    new_19.put(text("reasoning"), reasoning.clone());
                    new_19.done()
                };
                if world.is_true(&fast).await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &model_supports_ultrafast,
                                    "__call__",
                                    Args::new([model.clone()]),
                                )
                                .await?,
                        )
                        .await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &ultrafast_offered,
                                    "__call__",
                                    Args::new([model.clone()])
                                        .with("provider", slug.clone())
                                        .with(
                                            "base_url",
                                            world
                                                .call(&row, "get", Args::new([text("api_url")]))
                                                .await?,
                                        ),
                                )
                                .await?,
                        )
                        .await?
                {
                    put_item(world, &entry, &text("ultrafast"), Val::Bool(true)).await?;
                }
                if !world.is_true(&app_server).await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &daybreak_offered,
                                    "__call__",
                                    Args::new([model.clone()])
                                        .with("provider", slug.clone())
                                        .with(
                                            "base_url",
                                            world
                                                .call(&row, "get", Args::new([text("api_url")]))
                                                .await?,
                                        ),
                                )
                                .await?,
                        )
                        .await?
                {
                    put_item(world, &entry, &text("daybreak"), Val::Bool(true)).await?;
                }
                if world
                    .is_true(&{
                        window = world
                            .call(
                                &extended_context_window,
                                "__call__",
                                Args::new([model.clone()])
                                    .with("provider", slug.clone())
                                    .with(
                                        "base_url",
                                        world
                                            .call(&row, "get", Args::new([text("api_url")]))
                                            .await?,
                                    ),
                            )
                            .await?;
                        window.clone()
                    })
                    .await?
                {
                    put_item(world, &entry, &text("context_window"), window.clone()).await?;
                }
                if world.is_true(&reasoning).await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &persistent_offered,
                                    "__call__",
                                    Args::new([model.clone()])
                                        .with("provider", slug.clone())
                                        .with(
                                            "base_url",
                                            world
                                                .call(&row, "get", Args::new([text("api_url")]))
                                                .await?,
                                        ),
                                )
                                .await?,
                        )
                        .await?
                {
                    put_item(
                        world,
                        &entry,
                        &text("persistent_reasoning"),
                        Val::Bool(true),
                    )
                    .await?;
                }
                if world.is_true(&reasoning).await?
                    && world
                        .is_true(&{
                            levels = world
                                .call(
                                    &explicit_efforts,
                                    "__call__",
                                    Args::new([
                                        slug.clone(),
                                        model.clone(),
                                        world
                                            .call(&row, "get", Args::new([text("api_url")]))
                                            .await?,
                                    ]),
                                )
                                .await?;
                            levels.clone()
                        })
                        .await?
                {
                    put_item(
                        world,
                        &entry,
                        &text("reasoning_efforts"),
                        call(world, "builtins:list", Args::new([levels.clone()])).await?,
                    )
                    .await?;
                }
                if world.is_true(&reasoning).await? && !read_reasoning_catalog.is_none() {
                    let mut done_20 = block(async {
                        detail = world
                            .call(
                                &read_reasoning_catalog,
                                "__call__",
                                Args::new([model.clone()]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_21) = &done_20 {
                        let error_21 = error_21.clone();
                        if takes(world, &error_21, &world.name("builtins:Exception")?).await? {
                            done_20 = block(async {
                                detail = Val::None;
                                Ok(Flow::Next)
                            })
                            .await;
                        }
                    }
                    match done_20? {
                        Flow::Next => {}
                        Flow::Return(value) => return Ok(value),
                        Flow::Break => break,
                        Flow::Continue => continue,
                    }
                    if world.is_true(&detail).await?
                        && !(world
                            .is_true(
                                &world
                                    .call(&detail, "get", Args::new([text("supports_reasoning")]))
                                    .await?,
                            )
                            .await?)
                    {
                        put_item(world, &entry, &text("reasoning"), Val::Bool(false)).await?;
                    } else if world.is_true(&detail).await? {
                        put_item(
                            world,
                            &entry,
                            &text("can_disable_reasoning"),
                            Val::Bool(
                                !(world
                                    .is_true(
                                        &world
                                            .call(&detail, "get", Args::new([text("mandatory")]))
                                            .await?,
                                    )
                                    .await?),
                            ),
                        )
                        .await?;
                    }
                }
                put_item(world, &caps, &model, entry.clone()).await?;
            }
            put_item(world, &row, &text("capabilities"), caps.clone()).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.inventory:_apply_capabilities.<locals>._explicit_efforts`
fn apply_capabilities_explicit_efforts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let model = locals.take("model");
        let base_url = locals.take("base_url");
        let explicit_route_efforts = locals.shared("explicit_route_efforts");
        let metadata_config = locals.shared("metadata_config");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &explicit_route_efforts.get(),
                        "__call__",
                        Args::new([
                            slug.clone(),
                            model.clone(),
                            base_url.clone(),
                            metadata_config.get(),
                        ]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &call(
                                world,
                                "logging:getLogger",
                                Args::new([text("hermes_cli.inventory")]),
                            )
                            .await?,
                            "debug",
                            Args::new([
                                text("explicit efforts lookup failed for %s"),
                                model.clone(),
                            ])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::tuple([])));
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

/// `hermes_cli.inventory:_apply_featured`
fn apply_featured(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let metadata_config = locals.take("metadata_config");
        let mut get_model_info = Val::None;
        let mut done_1 = block(async {
            get_model_info = world.look_up("agent.models_dev:get_model_info").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    get_model_info = Val::None;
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
        let mut is_routing_aggregator = Val::None;
        let mut done_3 = block(async {
            is_routing_aggregator = world
                .look_up("hermes_cli.providers:is_routing_aggregator")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    is_routing_aggregator = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut pos = Val::None;
        let mut model = Val::None;
        let mut lab = Val::None;
        let mut date = Val::None;
        let mut info = Val::None;
        let mut entries = Val::None;
        let mut ranked = Val::None;
        let order = Shared::of(Val::None);
        let mut each_5 = Each::of(world, &rows).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let row = thing_6;
            let slug = world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_7 =
                                        world.call(&row, "get", Args::new([text("slug")])).await?;
                                    if world.is_true(&first_7).await? {
                                        first_7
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
            let models = {
                let first_8 = world.call(&row, "get", Args::new([text("models")])).await?;
                if world.is_true(&first_8).await? {
                    first_8
                } else {
                    list(vec![])
                }
            };
            if world
                .is_true(
                    &world
                        .call(&row, "get", Args::new([text("is_user_defined")]))
                        .await?,
                )
                .await?
                || !(world.is_true(&is_routing_aggregator).await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &is_routing_aggregator,
                                    "__call__",
                                    Args::new([slug.clone()]),
                                )
                                .await?,
                        )
                        .await?)
            {
                put_item(world, &row, &text("featured_models"), list(vec![])).await?;
                continue;
            }
            let mut by_lab = NewDict::default().done();
            let mut each_9 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([models.clone()])).await?,
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let [part_11, part_12] = unpack(world, &thing_10).await?;
                pos = part_11;
                model = part_12;
                lab = if contains(world, &model, &text("/")).await? {
                    item(
                        world,
                        &world
                            .call(&model, "split", Args::new([text("/"), Val::Int(1)]))
                            .await?,
                        &Val::Int(0),
                    )
                    .await?
                } else {
                    text("")
                };
                if !world.is_true(&lab).await? {
                    by_lab = NewDict::default().done();
                    break;
                }
                date = text("");
                if !get_model_info.is_none() {
                    info = {
                        let first_13 = world
                            .call(
                                &get_model_info,
                                "__call__",
                                Args::new([slug.clone(), model.clone()])
                                    .with("config", metadata_config.clone()),
                            )
                            .await?;
                        if world.is_true(&first_13).await? {
                            first_13
                        } else {
                            world
                                .call(
                                    &get_model_info,
                                    "__call__",
                                    Args::new([text("openrouter"), model.clone()])
                                        .with("config", metadata_config.clone()),
                                )
                                .await?
                        }
                    };
                    date = if world.is_true(&info).await? {
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([info.clone(), text("release_date"), text("")]),
                        )
                        .await?
                    } else {
                        text("")
                    };
                }
                world
                    .call(
                        &world
                            .call(
                                &by_lab,
                                "setdefault",
                                Args::new([lab.clone(), list(vec![])]),
                            )
                            .await?,
                        "append",
                        Args::new([Val::tuple([pos.clone(), date.clone(), model.clone()])]),
                    )
                    .await?;
            }
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([by_lab.clone()])).await?,
                &Val::Int(2),
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                put_item(world, &row, &text("featured_models"), list(vec![])).await?;
                continue;
            }
            let featured = list(vec![]);
            let mut each_14 = Each::of(
                world,
                &world.call(&by_lab, "values", Args::default()).await?,
            )
            .await?;
            while let Some(thing_15) = each_14.next(world).await? {
                entries = thing_15;
                ranked = call(
                    world,
                    "builtins:sorted",
                    Args::new([entries.clone()])
                        .with(
                            "key",
                            world.closure(
                                "hermes_cli.inventory:_apply_featured.<locals>.<lambda>",
                                &[],
                                apply_featured_lambda,
                                vec![Param {
                                    name: "e",
                                    kind: "",
                                    default: None,
                                }],
                                &[],
                            ),
                        )
                        .with("reverse", Val::Bool(true)),
                )
                .await?;
                world
                    .call(
                        &featured,
                        "extend",
                        Args::new([list({
                            let mut all_16 = Vec::new();
                            let mut each_17 = Each::of(
                                world,
                                &item(
                                    world,
                                    &ranked,
                                    &slice(
                                        world,
                                        Val::None,
                                        world
                                            .look_up("hermes_cli.inventory:_FEATURED_PER_LAB")
                                            .await?,
                                        Val::None,
                                    )
                                    .await?,
                                )
                                .await?,
                            )
                            .await?;
                            while let Some(thing_18) = each_17.next(world).await? {
                                let [part_19, part_20, part_21] = unpack(world, &thing_18).await?;
                                let _pos_2 = part_19;
                                let _date_2 = part_20;
                                let model_2 = part_21;
                                all_16.push(model_2.clone());
                            }
                            all_16
                        })]),
                    )
                    .await?;
            }
            order.set({
                let new_22 = NewDict::default();
                let mut each_23 = Each::of(
                    world,
                    &call(world, "builtins:enumerate", Args::new([models.clone()])).await?,
                )
                .await?;
                while let Some(thing_24) = each_23.next(world).await? {
                    let [part_25, part_26] = unpack(world, &thing_24).await?;
                    let i = part_25;
                    let m = part_26;
                    new_22.put(m.clone(), i.clone());
                }
                new_22.done()
            });
            put_item(
                world,
                &row,
                &text("featured_models"),
                call(
                    world,
                    "builtins:sorted",
                    Args::new([featured.clone()]).with(
                        "key",
                        world.closure(
                            "hermes_cli.inventory:_apply_featured.<locals>.<lambda>",
                            &[],
                            apply_featured_lambda_2,
                            vec![Param {
                                name: "m",
                                kind: "",
                                default: None,
                            }],
                            &[("order", &order)],
                        ),
                    ),
                )
                .await?,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.inventory:_apply_featured.<locals>.<lambda>`
fn apply_featured_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let e = locals.take("e");
        Ok(Val::tuple([
            item(world, &e, &Val::Int(1)).await?,
            negative(world, &item(world, &e, &Val::Int(0)).await?).await?,
        ]))
    })
}

/// `hermes_cli.inventory:_apply_featured.<locals>.<lambda>`
fn apply_featured_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        let order = locals.shared("order");
        Ok(item(world, &order.get(), &m).await?)
    })
}

/// `hermes_cli.inventory:_apply_row_aliases`
fn apply_row_aliases(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let custom_provider_aliases = world
            .look_up("hermes_cli.providers:custom_provider_aliases")
            .await?;
        let get_provider_profile = world.look_up("providers:get_provider_profile").await?;
        let mut profile = Val::None;
        let mut owned = Val::None;
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            let slug = call(
                world,
                "builtins:str",
                Args::new([world
                    .call(&row, "get", Args::new([text("slug"), text("")]))
                    .await?]),
            )
            .await?;
            if world
                .is_true(
                    &world
                        .call(&row, "get", Args::new([text("is_user_defined")]))
                        .await?,
                )
                .await?
            {
                put_item(
                    world,
                    &row,
                    &text("aliases"),
                    call(
                        world,
                        "builtins:sorted",
                        Args::new([world
                            .call(
                                &custom_provider_aliases,
                                "__call__",
                                Args::new([
                                    call(
                                        world,
                                        "builtins:str",
                                        Args::new([world
                                            .call(&row, "get", Args::new([text("name"), text("")]))
                                            .await?]),
                                    )
                                    .await?,
                                    slug.clone(),
                                ]),
                            )
                            .await?]),
                    )
                    .await?,
                )
                .await?;
            } else if (!{
                profile = world
                    .call(&get_provider_profile, "__call__", Args::new([slug.clone()]))
                    .await?;
                profile.clone()
            }
            .is_none())
                && (equal(world, &world.get(&profile, "name").await?, &slug).await?)
            {
                owned = call(
                    world,
                    "builtins:sorted",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        let mut each_4 =
                            Each::of(world, &world.get(&profile, "aliases").await?).await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let a = thing_5;
                            if !(equal(
                                world,
                                &call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([
                                        world
                                            .call(
                                                &get_provider_profile,
                                                "__call__",
                                                Args::new([a.clone()]),
                                            )
                                            .await?,
                                        text("name"),
                                        text(""),
                                    ]),
                                )
                                .await?,
                                &slug,
                            )
                            .await?)
                            {
                                continue;
                            }
                            all_3.push(a.clone());
                        }
                        all_3
                    })]),
                )
                .await?;
                if world.is_true(&owned).await? {
                    put_item(world, &row, &text("aliases"), owned.clone()).await?;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.inventory:_provider_auth_hint`
fn provider_auth_hint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let provider_registry = world.look_up("hermes_cli.auth:PROVIDER_REGISTRY").await?;
        let cfg = world
            .call(&provider_registry, "get", Args::new([slug.clone()]))
            .await?;
        let auth_type = if world.is_true(&cfg).await? {
            world.get(&cfg, "auth_type").await?
        } else {
            text("api_key")
        };
        let key_env = if world.is_true(&cfg).await?
            && world
                .is_true(&world.get(&cfg, "api_key_env_vars").await?)
                .await?
        {
            item(
                world,
                &world.get(&cfg, "api_key_env_vars").await?,
                &Val::Int(0),
            )
            .await?
        } else {
            text("")
        };
        Ok(Val::tuple([auth_type.clone(), key_env.clone()]))
    })
}

/// `hermes_cli.inventory:_row`
fn row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let name = locals.take("name");
        let is_current = locals.take("is_current");
        let extra = locals.take("extra");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("slug"), slug.clone());
            new_1.put(text("name"), name.clone());
            new_1.put(text("is_current"), is_current.clone());
            new_1.put(text("is_user_defined"), Val::Bool(false));
            new_1.all(&extra, world).await?;
            new_1.done()
        })
    })
}

/// `hermes_cli.inventory:_canonical_row`
fn canonical_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let cur = locals.take("cur");
        let extra = locals.take("extra");
        let provider_labels = world.look_up("hermes_cli.models:_PROVIDER_LABELS").await?;
        call(
            world,
            "hermes_cli.inventory:_row",
            Args::new([
                world.get(&entry, "slug").await?,
                world
                    .call(
                        &provider_labels,
                        "get",
                        Args::new([
                            world.get(&entry, "slug").await?,
                            world.get(&entry, "label").await?,
                        ]),
                    )
                    .await?,
                Val::Bool(
                    equal(
                        world,
                        &world
                            .call(&world.get(&entry, "slug").await?, "lower", Args::default())
                            .await?,
                        &cur,
                    )
                    .await?,
                ),
            ])
            .all_named(&extra, world)
            .await?,
        )
        .await
    })
}

/// `hermes_cli.inventory:_append_unconfigured_rows`
fn append_unconfigured_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let ctx = locals.take("ctx");
        let current_only = locals.take("current_only");
        let provider_aliases = world.look_up("hermes_cli.models:_PROVIDER_ALIASES").await?;
        let model_requires_account_discovery = world
            .look_up("hermes_cli.models:_model_requires_account_discovery")
            .await?;
        let listed_canonical_providers = world
            .look_up("hermes_cli.models_catalog_static:listed_canonical_providers")
            .await?;
        let seen = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &rows).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                all_1.push(
                    world
                        .call(
                            &item(world, &r, &text("slug")).await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                );
            }
            all_1
        })
        .await?;
        let cur = world
            .call(
                &{
                    let first_4 = world.get(&ctx, "current_provider").await?;
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        text("")
                    }
                },
                "lower",
                Args::default(),
            )
            .await?;
        let cur_model = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_5 = world.get(&ctx, "current_model").await?;
                        if world.is_true(&first_5).await? {
                            first_5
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
        let excluded = set(world, {
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(world, &{
                let first_9 = world.get(&ctx, "excluded_providers").await?;
                if world.is_true(&first_9).await? {
                    first_9
                } else {
                    list(vec![])
                }
            })
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let p = thing_8;
                if !world.is_true(&p).await? {
                    continue;
                }
                all_6.push(
                    world
                        .call(
                            &world
                                .call(
                                    &call(world, "builtins:str", Args::new([p.clone()])).await?,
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
            all_6
        })
        .await?;
        let names_for = NewDict::default().done();
        let mut each_10 = Each::of(
            world,
            &world
                .call(&provider_aliases, "items", Args::default())
                .await?,
        )
        .await?;
        while let Some(thing_11) = each_10.next(world).await? {
            let [part_12, part_13] = unpack(world, &thing_11).await?;
            let alias = part_12;
            let canon = part_13;
            world
                .call(
                    &world
                        .call(
                            &names_for,
                            "setdefault",
                            Args::new([
                                world.call(&canon, "lower", Args::default()).await?,
                                set(
                                    world,
                                    vec![world.call(&canon, "lower", Args::default()).await?],
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    "add",
                    Args::new([world.call(&alias, "lower", Args::default()).await?]),
                )
                .await?;
        }
        let extras = list(vec![]);
        let mut saved_model = Val::None;
        let mut auth_type = Val::None;
        let mut key_env = Val::None;
        let mut tail = Val::None;
        let mut warning = Val::None;
        let mut each_14 = Each::of(
            world,
            &world
                .call(&listed_canonical_providers, "__call__", Args::default())
                .await?,
        )
        .await?;
        while let Some(thing_15) = each_14.next(world).await? {
            let entry = thing_15;
            let slug = world
                .call(&world.get(&entry, "slug").await?, "lower", Args::default())
                .await?;
            if contains(world, &seen, &slug).await? {
                continue;
            }
            if world
                .is_true(
                    &op(
                        world,
                        Op::And,
                        &world
                            .call(
                                &names_for,
                                "get",
                                Args::new([slug.clone(), set(world, vec![slug.clone()]).await?]),
                            )
                            .await?,
                        &excluded,
                    )
                    .await?,
                )
                .await?
            {
                continue;
            }
            if world.is_true(&current_only).await?
                && (!equal(
                    world,
                    &world
                        .call(&world.get(&entry, "slug").await?, "lower", Args::default())
                        .await?,
                    &cur,
                )
                .await?)
            {
                continue;
            }
            if equal(
                world,
                &world
                    .call(&world.get(&entry, "slug").await?, "lower", Args::default())
                    .await?,
                &cur,
            )
            .await?
            {
                saved_model = if world
                    .is_true(
                        &world
                            .call(
                                &model_requires_account_discovery,
                                "__call__",
                                Args::new([world.get(&entry, "slug").await?, cur_model.clone()]),
                            )
                            .await?,
                    )
                    .await?
                {
                    text("")
                } else {
                    cur_model.clone()
                };
                let [part_16, part_17] = unpack(
                    world,
                    &call(
                        world,
                        "hermes_cli.inventory:_provider_auth_hint",
                        Args::new([world.get(&entry, "slug").await?]),
                    )
                    .await?,
                )
                .await?;
                auth_type = part_16;
                key_env = part_17;
                tail = if world.is_true(&cur_model).await? && !world.is_true(&saved_model).await? {
                    text("Astra requires successful account-scoped model discovery.")
                } else {
                    text("Showing the saved model only.")
                };
                warning = if (equal(world, &auth_type, &text("api_key")).await?)
                    && world.is_true(&key_env).await?
                {
                    {
                        let mut shown_18 = String::new();
                        shown_18.push_str("Configured provider missing usable credentials; paste ");
                        shown_18 += &shown(world, &key_env, ' ', "").await?;
                        shown_18.push_str(" to reactivate. ");
                        shown_18 += &shown(world, &tail, ' ', "").await?;
                        Val::from(shown_18)
                    }
                } else {
                    {
                        let mut shown_19 = String::new();
                        shown_19.push_str("Configured provider is not authenticated; run `hermes model` to reactivate. ");
                        shown_19 += &shown(world, &tail, ' ', "").await?;
                        Val::from(shown_19)
                    }
                };
                world
                    .call(
                        &extras,
                        "append",
                        Args::new([call(
                            world,
                            "hermes_cli.inventory:_canonical_row",
                            Args::new([entry.clone(), cur.clone()])
                                .with(
                                    "models",
                                    if world.is_true(&saved_model).await? {
                                        list(vec![saved_model.clone()])
                                    } else {
                                        list(vec![])
                                    },
                                )
                                .with(
                                    "total_models",
                                    if world.is_true(&saved_model).await? {
                                        Val::Int(1)
                                    } else {
                                        Val::Int(0)
                                    },
                                )
                                .with("source", text("configured-current"))
                                .with("authenticated", Val::Bool(false))
                                .with("auth_type", auth_type.clone())
                                .with("key_env", key_env.clone())
                                .with("warning", warning.clone()),
                        )
                        .await?]),
                    )
                    .await?;
                continue;
            }
            world
                .call(
                    &extras,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.inventory:_canonical_row",
                        Args::new([entry.clone(), cur.clone()])
                            .with("models", list(vec![]))
                            .with("total_models", Val::Int(0))
                            .with("source", text("canonical")),
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(extras.clone())
    })
}

/// `hermes_cli.inventory:_anthropic_oauth_credentials_present`
fn anthropic_oauth_credentials_present(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let read_claude_code_credentials = world
                .look_up("agent.anthropic_credentials:read_claude_code_credentials")
                .await?;
            let read_hermes_oauth_credentials = world
                .look_up("agent.anthropic_credentials:read_hermes_oauth_credentials")
                .await?;
            let readers = Val::tuple([
                read_hermes_oauth_credentials.clone(),
                read_claude_code_credentials.clone(),
            ]);
            if {
                let mut found_2 = false;
                let mut each_4 = Each::of(world, &readers).await?;
                'search_3: while let Some(thing_5) = each_4.next(world).await? {
                    let read = thing_5;
                    if (world
                        .is_true(
                            &world
                                .call(
                                    &{
                                        let first_6 =
                                            world.call(&read, "__call__", Args::default()).await?;
                                        if world.is_true(&first_6).await? {
                                            first_6
                                        } else {
                                            NewDict::default().done()
                                        }
                                    },
                                    "get",
                                    Args::new([text("accessToken")]),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        found_2 = true;
                        break 'search_3;
                    }
                }
                found_2
            } {
                return Ok(Flow::Return(Val::Bool(true)));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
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
        let mut done_8 = block(async {
            let auth_type_oauth = world
                .look_up("agent.credential_pool:AUTH_TYPE_OAUTH")
                .await?;
            let read_credential_pool = world
                .look_up("hermes_cli.auth:read_credential_pool")
                .await?;
            let mut each_9 = Each::of(
                world,
                &world
                    .call(
                        &read_credential_pool,
                        "__call__",
                        Args::new([text("anthropic")]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let entry = thing_10;
                if world
                    .is_instance(&entry, &world.name("builtins:dict")?)
                    .await?
                    && (equal(
                        world,
                        &world
                            .call(&entry, "get", Args::new([text("auth_type")]))
                            .await?,
                        &auth_type_oauth,
                    )
                    .await?)
                    && world
                        .is_true(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "builtins:str",
                                        Args::new([{
                                            let first_11 = world
                                                .call(
                                                    &entry,
                                                    "get",
                                                    Args::new([text("access_token")]),
                                                )
                                                .await?;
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
                        )
                        .await?
                {
                    return Ok(Flow::Return(Val::Bool(true)));
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_12) = &done_8 {
            let error_12 = error_12.clone();
            if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
                done_8 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_8? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.inventory:_filter_explicit_provider_rows`
fn filter_explicit_provider_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let ctx = locals.take("ctx");
        let is_provider_explicitly_configured = Shared::of(
            world
                .look_up("hermes_cli.auth:is_provider_explicitly_configured")
                .await?,
        );
        let current_slug = Shared::of(
            world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_1 = world.get(&ctx, "current_provider").await?;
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
        );
        let is_explicit = world.closure(
            "hermes_cli.inventory:_filter_explicit_provider_rows.<locals>._is_explicit",
            &[],
            filter_explicit_provider_rows_is_explicit,
            vec![
                Param {
                    name: "row",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "slug",
                    kind: "",
                    default: None,
                },
            ],
            &[
                ("current_slug", &current_slug),
                (
                    "is_provider_explicitly_configured",
                    &is_provider_explicitly_configured,
                ),
            ],
        );
        let mut slug = Val::None;
        Ok(list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &rows).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let row = thing_4;
                if !(world
                    .is_true(&{
                        slug = world
                            .call(
                                &world
                                    .call(
                                        &call(
                                            world,
                                            "builtins:str",
                                            Args::new([world
                                                .call(
                                                    &row,
                                                    "get",
                                                    Args::new([text("slug"), text("")]),
                                                )
                                                .await?]),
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
                        slug.clone()
                    })
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &is_explicit,
                                    "__call__",
                                    Args::new([row.clone(), slug.clone()]),
                                )
                                .await?,
                        )
                        .await?)
                {
                    continue;
                }
                all_2.push(row.clone());
            }
            all_2
        }))
    })
}

/// `hermes_cli.inventory:_filter_explicit_provider_rows.<locals>._is_explicit`
fn filter_explicit_provider_rows_is_explicit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let slug = locals.take("slug");
        let current_slug = locals.shared("current_slug");
        let is_provider_explicitly_configured = locals.shared("is_provider_explicitly_configured");
        if world
            .is_true(
                &world
                    .call(&row, "get", Args::new([text("is_user_defined")]))
                    .await?,
            )
            .await?
            || (world.is_true(&current_slug.get()).await?
                && (equal(world, &slug, &current_slug.get()).await?))
            || (equal(
                world,
                &world.call(&row, "get", Args::new([text("source")])).await?,
                &text("local-runtime"),
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        if equal(world, &slug, &text("moa")).await? {
            return call(
                world,
                "hermes_cli.inventory:_raw_config_has_enabled_moa_preset",
                Args::default(),
            )
            .await;
        }
        Ok({
            let first_2 = {
                let first_3 = Val::Bool(equal(world, &slug, &text("anthropic")).await?);
                if world.is_true(&first_3).await? {
                    call(
                        world,
                        "hermes_cli.inventory:_anthropic_oauth_credentials_present",
                        Args::default(),
                    )
                    .await?
                } else {
                    first_3
                }
            };
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = call(
                        world,
                        "hermes_cli.inventory:_external_process_signed_in",
                        Args::new([slug.clone()]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world
                            .call(
                                &is_provider_explicitly_configured.get(),
                                "__call__",
                                Args::new([slug.clone()]),
                            )
                            .await?
                    }
                }
            }
        })
    })
}

/// `hermes_cli.inventory:_external_process_signed_in`
fn external_process_signed_in(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let mut done_1 = block(async {
            let provider_registry = world.look_up("hermes_cli.auth:PROVIDER_REGISTRY").await?;
            let get_external_process_provider_status = world
                .look_up("hermes_cli.auth:get_external_process_provider_status")
                .await?;
            let pconfig = world
                .call(&provider_registry, "get", Args::new([slug.clone()]))
                .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([{
                        let first_3 = pconfig.clone();
                        if world.is_true(&first_3).await? {
                            {
                                let first_2 = Val::Bool(
                                    equal(
                                        world,
                                        &world.get(&pconfig, "auth_type").await?,
                                        &text("external_process"),
                                    )
                                    .await?,
                                );
                                if world.is_true(&first_2).await? {
                                    world
                                        .call(
                                            &world
                                                .call(
                                                    &get_external_process_provider_status,
                                                    "__call__",
                                                    Args::new([slug.clone()]),
                                                )
                                                .await?,
                                            "get",
                                            Args::new([text("auth_verified")]),
                                        )
                                        .await?
                                } else {
                                    first_2
                                }
                            }
                        } else {
                            first_3
                        }
                    }]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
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

/// `hermes_cli.inventory:_external_process_next_step`
fn external_process_next_step(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let declared_login_command = world
            .look_up("agent.turn_failure_copy:declared_login_command")
            .await?;
        let get_external_process_provider_status = world
            .look_up("hermes_cli.auth:get_external_process_provider_status")
            .await?;
        let plugin_profile = world
            .look_up("hermes_cli.auth_plugin_providers:plugin_profile")
            .await?;
        let profile_cli_selector = world
            .look_up("hermes_constants:profile_cli_selector")
            .await?;
        let profile = world
            .call(&plugin_profile, "__call__", Args::new([slug.clone()]))
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .call(
                                &get_external_process_provider_status,
                                "__call__",
                                Args::new([slug.clone()]),
                            )
                            .await?,
                        "get",
                        Args::new([text("configured")]),
                    )
                    .await?,
            )
            .await?)
        {
            let hint_fn = call(
                world,
                "builtins:getattr",
                Args::new([profile.clone(), text("missing_command_hint"), Val::None]),
            )
            .await?;
            return Ok({
                let first_3 = if world
                    .is_true(&call(world, "builtins:callable", Args::new([hint_fn.clone()])).await?)
                    .await?
                {
                    world.call(&hint_fn, "__call__", Args::default()).await?
                } else {
                    Val::None
                };
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("install `");
                        shown_1 += &shown(
                            world,
                            &{
                                let first_2 = call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([profile.clone(), text("process_command"), text("")]),
                                )
                                .await?;
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    slug.clone()
                                }
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str("`, then run `hermes model`");
                        Val::from(shown_1)
                    }
                }
            });
        }
        let login = world
            .call(
                &declared_login_command,
                "__call__",
                Args::new([profile.clone()]),
            )
            .await?;
        Ok(if world.is_true(&login).await? {
            {
                let mut shown_4 = String::new();
                shown_4.push_str("sign in with `");
                shown_4 += &shown(world, &login, ' ', "").await?;
                shown_4.push_str("`");
                Val::from(shown_4)
            }
        } else {
            {
                let mut shown_5 = String::new();
                shown_5.push_str("run `hermes ");
                shown_5 += &shown(
                    world,
                    &world
                        .call(&profile_cli_selector, "__call__", Args::default())
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_5.push_str("model` to sign in");
                Val::from(shown_5)
            }
        })
    })
}

/// `hermes_cli.inventory:_raw_config_has_enabled_moa_preset`
fn raw_config_has_enabled_moa_preset(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut raw = Val::None;
        let mut done_1 = block(async {
            let read_raw_config = world.look_up("hermes_cli.config:read_raw_config").await?;
            raw = world
                .call(&read_raw_config, "__call__", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        let moa = if world
            .is_instance(&raw, &world.name("builtins:dict")?)
            .await?
        {
            world.call(&raw, "get", Args::new([text("moa")])).await?
        } else {
            Val::None
        };
        if !(world
            .is_instance(&moa, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let presets = world
            .call(&moa, "get", Args::new([text("presets")]))
            .await?;
        if world
            .is_instance(&presets, &world.name("builtins:dict")?)
            .await?
        {
            return Ok(Val::Bool({
                let mut found_3 = false;
                let mut each_5 = Each::of(
                    world,
                    &world.call(&presets, "items", Args::default()).await?,
                )
                .await?;
                'search_4: while let Some(thing_6) = each_5.next(world).await? {
                    let [part_7, part_8] = unpack(world, &thing_6).await?;
                    let name = part_7;
                    let preset = part_8;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "builtins:str",
                                        Args::new([{
                                            let first_9 = name.clone();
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
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    if (!(world
                        .is_instance(&preset, &world.name("builtins:dict")?)
                        .await?)
                        || world
                            .is_true(
                                &world
                                    .call(
                                        &preset,
                                        "get",
                                        Args::new([text("enabled"), Val::Bool(true)]),
                                    )
                                    .await?,
                            )
                            .await?)
                    {
                        found_3 = true;
                        break 'search_4;
                    }
                }
                found_3
            }));
        }
        let legacy_keys = set(
            world,
            vec![
                text("reference_models"),
                text("aggregator"),
                text("reference_temperature"),
                text("aggregator_temperature"),
                text("max_tokens"),
                text("reference_max_tokens"),
                text("fanout"),
            ],
        )
        .await?;
        Ok({
            let first_10 = Val::Bool({
                let mut found_11 = false;
                let mut each_13 = Each::of(world, &legacy_keys).await?;
                'search_12: while let Some(thing_14) = each_13.next(world).await? {
                    let key = thing_14;
                    if (contains(world, &moa, &key).await?) {
                        found_11 = true;
                        break 'search_12;
                    }
                }
                found_11
            });
            if world.is_true(&first_10).await? {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(&moa, "get", Args::new([text("enabled"), Val::Bool(true)]))
                        .await?]),
                )
                .await?
            } else {
                first_10
            }
        })
    })
}

/// `hermes_cli.inventory:_apply_picker_hints`
fn apply_picker_hints(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            let [part_3, part_4] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.inventory:_provider_auth_hint",
                    Args::new([item(world, &row, &text("slug")).await?]),
                )
                .await?,
            )
            .await?;
            let auth_type = part_3;
            let key_env = part_4;
            if equal(world, &auth_type, &text("external_process")).await? {
                put_item(
                    world,
                    &row,
                    &text("authenticated"),
                    call(
                        world,
                        "hermes_cli.inventory:_external_process_signed_in",
                        Args::new([item(world, &row, &text("slug")).await?]),
                    )
                    .await?,
                )
                .await?;
                put_item(world, &row, &text("auth_type"), auth_type.clone()).await?;
                if !(world
                    .is_true(&item(world, &row, &text("authenticated")).await?)
                    .await?)
                {
                    put_item(
                        world,
                        &row,
                        &text("warning"),
                        call(
                            world,
                            "hermes_cli.inventory:_external_process_next_step",
                            Args::new([item(world, &row, &text("slug")).await?]),
                        )
                        .await?,
                    )
                    .await?;
                }
                continue;
            }
            if contains(world, &row, &text("authenticated")).await? {
                continue;
            }
            let is_skeleton = Val::Bool(
                (equal(
                    world,
                    &world.call(&row, "get", Args::new([text("source")])).await?,
                    &text("canonical"),
                )
                .await?)
                    && !(world
                        .is_true(&world.call(&row, "get", Args::new([text("models")])).await?)
                        .await?),
            );
            put_item(
                world,
                &row,
                &text("authenticated"),
                Val::Bool(!world.is_true(&is_skeleton).await?),
            )
            .await?;
            if !world.is_true(&is_skeleton).await?
                || world
                    .is_true(
                        &world
                            .call(&row, "get", Args::new([text("is_user_defined")]))
                            .await?,
                    )
                    .await?
            {
                continue;
            }
            put_item(world, &row, &text("auth_type"), auth_type.clone()).await?;
            put_item(world, &row, &text("key_env"), key_env.clone()).await?;
            put_item(
                world,
                &row,
                &text("warning"),
                if (equal(world, &auth_type, &text("api_key")).await?)
                    && world.is_true(&key_env).await?
                {
                    {
                        let mut shown_5 = String::new();
                        shown_5.push_str("paste ");
                        shown_5 += &shown(world, &key_env, ' ', "").await?;
                        shown_5.push_str(" to activate");
                        Val::from(shown_5)
                    }
                } else {
                    {
                        let mut shown_6 = String::new();
                        shown_6.push_str("run `hermes model` to configure (");
                        shown_6 += &shown(world, &auth_type, ' ', "").await?;
                        shown_6.push_str(")");
                        Val::from(shown_6)
                    }
                },
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.inventory:_reorder_canonical`
fn reorder_canonical(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let canonical_providers = world
            .look_up("hermes_cli.models:CANONICAL_PROVIDERS")
            .await?;
        let order = Shared::of({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:enumerate",
                    Args::new([canonical_providers.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let i = part_4;
                let e = part_5;
                new_1.put(world.get(&e, "slug").await?, i.clone());
            }
            new_1.done()
        });
        let canon = call(
            world,
            "builtins:sorted",
            Args::new([list({
                let mut all_6 = Vec::new();
                let mut each_7 = Each::of(world, &rows).await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let r = thing_8;
                    if !(contains(world, &order.get(), &item(world, &r, &text("slug")).await?)
                        .await?)
                    {
                        continue;
                    }
                    all_6.push(r.clone());
                }
                all_6
            })])
            .with(
                "key",
                world.closure(
                    "hermes_cli.inventory:_reorder_canonical.<locals>.<lambda>",
                    &[],
                    reorder_canonical_lambda,
                    vec![Param {
                        name: "r",
                        kind: "",
                        default: None,
                    }],
                    &[("order", &order)],
                ),
            ),
        )
        .await?;
        let extras = list({
            let mut all_9 = Vec::new();
            let mut each_10 = Each::of(world, &rows).await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let r = thing_11;
                if !(!contains(world, &order.get(), &item(world, &r, &text("slug")).await?).await?)
                {
                    continue;
                }
                all_9.push(r.clone());
            }
            all_9
        });
        op(world, Op::Add, &canon, &extras).await
    })
}

/// `hermes_cli.inventory:_reorder_canonical.<locals>.<lambda>`
fn reorder_canonical_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let r = locals.take("r");
        let order = locals.shared("order");
        Ok(item(world, &order.get(), &item(world, &r, &text("slug")).await?).await?)
    })
}

/// `hermes_cli.inventory:_attach_nous_plan_usage`
fn attach_nous_plan_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let warm = locals.take("warm");
        let mut usage = Val::None;
        let mut done_1 = block(async {
            let replace = world.look_up("dataclasses:replace").await?;
            let read_credential_pool = world
                .look_up("hermes_cli.auth:read_credential_pool")
                .await?;
            let nous_picker_usage = world
                .look_up("hermes_cli.model_picker_usage:nous_picker_usage")
                .await?;
            if ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world
                        .call(&read_credential_pool, "__call__", Args::new([text("nous")]))
                        .await?]),
                )
                .await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            usage = world
                .call(
                    &nous_picker_usage,
                    "__call__",
                    Args::default().with("warm", warm.clone()),
                )
                .await?;
            if usage.is_none() && !world.is_true(&warm).await? {
                let shape = world
                    .call(
                        &nous_picker_usage,
                        "__call__",
                        Args::default().with("any_age", Val::Bool(true)),
                    )
                    .await?;
                if !shape.is_none() {
                    usage = world
                        .call(
                            &replace,
                            "__call__",
                            Args::new([shape.clone()])
                                .with("gauges", Val::tuple([]))
                                .with("paused_reason", Val::None)
                                .with("credits_pay", Val::None),
                        )
                        .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &call(
                                world,
                                "logging:getLogger",
                                Args::new([text("hermes_cli.inventory")]),
                            )
                            .await?,
                            "debug",
                            Args::new([text("Nous plan usage unavailable")])
                                .with("exc_info", error_2.clone()),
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
        if !usage.is_none() {
            put_item(
                world,
                &row,
                &text("plan_usage"),
                world.call(&usage, "to_payload", Args::default()).await?,
            )
            .await?;
            if !(world
                .is_true(&world.get(&usage, "paused_reason").await?)
                .await?)
                && !(world
                    .is_true(&world.call(&row, "get", Args::new([text("usage")])).await?)
                    .await?)
                && !({
                    let mut found_7 = false;
                    let mut each_9 = Each::of(world, &world.get(&usage, "gauges").await?).await?;
                    'search_8: while let Some(thing_10) = each_9.next(world).await? {
                        let g = thing_10;
                        if (ordered(
                            world,
                            &world.get(&g, "left_fraction").await?,
                            &Val::Float(0.0),
                            std::cmp::Ordering::is_le,
                        )
                        .await?)
                        {
                            found_7 = true;
                            break 'search_8;
                        }
                    }
                    found_7
                })
            {
                let windows = list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(world, &world.get(&usage, "gauges").await?).await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let g = thing_5;
                        if !(world.is_true(&world.get(&g, "resets_at_ms").await?).await?) {
                            continue;
                        }
                        all_3.push(
                            call(
                                world,
                                "hermes_cli.inventory:_plan_usage_window",
                                Args::new([g.clone()]),
                            )
                            .await?,
                        );
                    }
                    all_3
                });
                if world.is_true(&windows).await? {
                    put_item(world, &row, &text("usage"), {
                        let new_6 = NewDict::default();
                        new_6.put(text("windows"), windows.clone());
                        new_6.done()
                    })
                    .await?;
                }
            }
        }
        Ok(usage.clone())
    })
}

/// `hermes_cli.inventory:_plan_usage_window`
fn plan_usage_window(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let g = locals.take("g");
        let datetime = world.look_up("datetime:datetime").await?;
        let windowgauge = world.look_up("agent.usage_gauges:WindowGauge").await?;
        let gauge_title = world.look_up("agent.usage_gauges:gauge_title").await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("label"),
                world
                    .call(
                        &gauge_title,
                        "__call__",
                        Args::new([world
                            .call(
                                &windowgauge,
                                "__call__",
                                Args::new([
                                    world.get(&g, "label").await?,
                                    world.get(&g, "scope").await?,
                                    {
                                        let first_2 = world.get(&g, "title").await?;
                                        if world.is_true(&first_2).await? {
                                            first_2
                                        } else {
                                            world.get(&g, "label").await?
                                        }
                                    },
                                    Val::Int(0),
                                ]),
                            )
                            .await?]),
                    )
                    .await?,
            );
            new_1.put(
                text("used_percent"),
                call(
                    world,
                    "builtins:round",
                    Args::new([
                        op(
                            world,
                            Op::Mul,
                            &world.get(&g, "used_fraction").await?,
                            &Val::Float(100.0),
                        )
                        .await?,
                        Val::Int(2),
                    ]),
                )
                .await?,
            );
            new_1.put(
                text("resets_at"),
                world
                    .call(
                        &world
                            .call(
                                &datetime,
                                "fromtimestamp",
                                Args::new([
                                    op(
                                        world,
                                        Op::Div,
                                        &world.get(&g, "resets_at_ms").await?,
                                        &Val::Int(1000),
                                    )
                                    .await?,
                                    world.look_up("hermes_cli.inventory:UTC").await?,
                                ]),
                            )
                            .await?,
                        "isoformat",
                        Args::default(),
                    )
                    .await?,
            );
            new_1.put(
                text("scope"),
                if equal(world, &world.get(&g, "scope").await?, &text("all")).await? {
                    text("account")
                } else {
                    text("model")
                },
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.inventory:_apply_pricing`
fn apply_pricing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let force_fresh_nous_tier = locals.take("force_fresh_nous_tier");
        let cached_only = locals.take("cached_only");
        let allow_nous_plan = locals.take("allow_nous_plan");
        let format_price_per_mtok = world
            .look_up("hermes_cli.models_pricing:_format_price_per_mtok")
            .await?;
        let compute_sale_discount = world
            .look_up("hermes_cli.models_pricing:compute_sale_discount")
            .await?;
        let get_pricing_for_provider = world
            .look_up("hermes_cli.models_pricing:get_pricing_for_provider")
            .await?;
        let check_nous_free_tier = world
            .look_up("hermes_cli.models:check_nous_free_tier")
            .await?;
        let get_cached_nous_free_tier = world
            .look_up("hermes_cli.models:get_cached_nous_free_tier")
            .await?;
        let partition_nous_models_by_tier = world
            .look_up("hermes_cli.models:partition_nous_models_by_tier")
            .await?;
        let mut nous_free_tier = Val::None;
        let mut pricing_kwargs = Val::None;
        let mut raw_pricing = Val::None;
        let mut mid = Val::None;
        let mut p = Val::None;
        let mut inp_raw = Val::None;
        let mut out_raw = Val::None;
        let mut cache_raw = Val::None;
        let mut inp = Val::None;
        let mut out = Val::None;
        let mut entry = Val::None;
        let mut sale = Val::None;
        let mut discount_percent = Val::None;
        let mut was_prompt_raw = Val::None;
        let mut was_out_raw = Val::None;
        let mut key = Val::None;
        let mut was_raw = Val::None;
        let mut usage_basis = Val::None;
        let mut usage_free_models = Val::None;
        let mut usage_multiplier = Val::None;
        let mut v = Val::None;
        let mut basis = Val::None;
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            let slug = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([world
                            .call(&row, "get", Args::new([text("slug"), text("")]))
                            .await?]),
                    )
                    .await?,
                    "lower",
                    Args::default(),
                )
                .await?;
            let models = {
                let first_3 = world.call(&row, "get", Args::new([text("models")])).await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    list(vec![])
                }
            };
            if !world.is_true(&models).await? {
                continue;
            }
            if world
                .is_true(
                    &world
                        .call(&row, "get", Args::new([text("free_tier_row")]))
                        .await?,
                )
                .await?
            {
                continue;
            }
            let mut done_4 = block(async {
                pricing_kwargs = if world.is_true(&cached_only).await? {
                    {
                        let new_5 = NewDict::default();
                        new_5.put(text("cached_only"), Val::Bool(true));
                        new_5.done()
                    }
                } else {
                    NewDict::default().done()
                };
                if world
                    .is_true(
                        &world
                            .call(&slug, "startswith", Args::new([text("custom:")]))
                            .await?,
                    )
                    .await?
                {
                    put_item(
                        world,
                        &pricing_kwargs,
                        &text("base_url"),
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_6 = world
                                    .call(&row, "get", Args::new([text("api_url")]))
                                    .await?;
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                    )
                    .await?;
                }
                raw_pricing = {
                    let first_7 = world
                        .call(
                            &get_pricing_for_provider,
                            "__call__",
                            Args::new([slug.clone()])
                                .all_named(&pricing_kwargs, world)
                                .await?,
                        )
                        .await?;
                    if world.is_true(&first_7).await? {
                        first_7
                    } else {
                        NewDict::default().done()
                    }
                };
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_4 {
                let error_8 = error_8.clone();
                if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                    done_4 = block(async {
                        raw_pricing = NewDict::default().done();
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_4? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            let mut cached_nous_tier = Val::None;
            let plan_usage = if (equal(world, &slug, &text("nous")).await?)
                && world.is_true(&allow_nous_plan).await?
            {
                call(
                    world,
                    "hermes_cli.inventory:_attach_nous_plan_usage",
                    Args::new([row.clone()])
                        .with("warm", Val::Bool(!world.is_true(&cached_only).await?)),
                )
                .await?
            } else {
                Val::None
            };
            if (equal(world, &slug, &text("nous")).await?) && world.is_true(&cached_only).await? {
                cached_nous_tier = world
                    .call(&get_cached_nous_free_tier, "__call__", Args::default())
                    .await?;
                if cached_nous_tier.is_none() {
                    put_item(world, &row, &text("free_tier_pending"), Val::Bool(true)).await?;
                    put_item(
                        world,
                        &row,
                        &text("unavailable_models"),
                        call(world, "builtins:list", Args::new([models.clone()])).await?,
                    )
                    .await?;
                    if !(world
                        .is_true(
                            &world
                                .call(&row, "get", Args::new([text("warning")]))
                                .await?,
                        )
                        .await?)
                    {
                        put_item(world, &row, &text("warning"), text("Checking Nous plan entitlement… models unlock on the next picker open or refresh.")).await?;
                    }
                    continue;
                }
            }
            if !world.is_true(&raw_pricing).await? {
                if equal(world, &slug, &text("nous")).await? {
                    put_item(
                        world,
                        &row,
                        &text("free_tier"),
                        call(
                            world,
                            "builtins:bool",
                            Args::new([cached_nous_tier.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    put_item(world, &row, &text("pricing_pending"), Val::Bool(true)).await?;
                    put_item(
                        world,
                        &row,
                        &text("unavailable_models"),
                        if world.is_true(&cached_nous_tier).await? {
                            call(world, "builtins:list", Args::new([models.clone()])).await?
                        } else {
                            list(vec![])
                        },
                    )
                    .await?;
                }
                continue;
            }
            let formatted = NewDict::default().done();
            let mut each_9 = Each::of(world, &models).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                mid = thing_10;
                p = world
                    .call(&raw_pricing, "get", Args::new([mid.clone()]))
                    .await?;
                if !world.is_true(&p).await? {
                    continue;
                }
                let [part_11, part_12] = unpack(
                    world,
                    &Val::tuple([
                        world
                            .call(&p, "get", Args::new([text("prompt"), text("")]))
                            .await?,
                        world
                            .call(&p, "get", Args::new([text("completion"), text("")]))
                            .await?,
                    ]),
                )
                .await?;
                inp_raw = part_11;
                out_raw = part_12;
                cache_raw = world
                    .call(&p, "get", Args::new([text("input_cache_read"), text("")]))
                    .await?;
                inp = if !equal(world, &inp_raw, &text("")).await? {
                    world
                        .call(
                            &format_price_per_mtok,
                            "__call__",
                            Args::new([inp_raw.clone()]),
                        )
                        .await?
                } else {
                    text("")
                };
                out = if !equal(world, &out_raw, &text("")).await? {
                    world
                        .call(
                            &format_price_per_mtok,
                            "__call__",
                            Args::new([out_raw.clone()]),
                        )
                        .await?
                } else {
                    text("")
                };
                entry = {
                    let new_13 = NewDict::default();
                    new_13.put(text("input"), inp.clone());
                    new_13.put(text("output"), out.clone());
                    new_13.put(
                        text("cache"),
                        if world.is_true(&cache_raw).await? {
                            world
                                .call(
                                    &format_price_per_mtok,
                                    "__call__",
                                    Args::new([cache_raw.clone()]),
                                )
                                .await?
                        } else {
                            Val::None
                        },
                    );
                    new_13.put(
                        text("free"),
                        Val::Bool(
                            (equal(world, &inp, &text("free")).await?)
                                && (contains(world, &Val::tuple([text("free"), text("")]), &out)
                                    .await?),
                        ),
                    );
                    new_13.done()
                };
                if equal(world, &slug, &text("nous")).await? {
                    sale = world
                        .call(
                            &compute_sale_discount,
                            "__call__",
                            Args::new([
                                inp_raw.clone(),
                                out_raw.clone(),
                                world.call(&p, "get", Args::new([text("original")])).await?,
                            ]),
                        )
                        .await?;
                    if !sale.is_none() {
                        let [part_14, part_15, part_16] = unpack(world, &sale).await?;
                        discount_percent = part_14;
                        was_prompt_raw = part_15;
                        was_out_raw = part_16;
                        put_item(
                            world,
                            &entry,
                            &text("discount_percent"),
                            discount_percent.clone(),
                        )
                        .await?;
                        let mut each_17 = Each::of(
                            world,
                            &Val::tuple([
                                Val::tuple([text("was_input"), was_prompt_raw.clone()]),
                                Val::tuple([text("was_output"), was_out_raw.clone()]),
                            ]),
                        )
                        .await?;
                        while let Some(thing_18) = each_17.next(world).await? {
                            let [part_19, part_20] = unpack(world, &thing_18).await?;
                            key = part_19;
                            was_raw = part_20;
                            if !equal(world, &was_raw, &text("")).await? {
                                put_item(
                                    world,
                                    &entry,
                                    &key,
                                    world
                                        .call(
                                            &format_price_per_mtok,
                                            "__call__",
                                            Args::new([was_raw.clone()]),
                                        )
                                        .await?,
                                )
                                .await?;
                            }
                        }
                    }
                }
                put_item(world, &formatted, &mid, entry.clone()).await?;
            }
            if world.is_true(&formatted).await? {
                put_item(world, &row, &text("pricing"), formatted.clone()).await?;
            }
            if equal(world, &slug, &text("nous")).await? {
                let mut done_21 = block(async {
                    if nous_free_tier.is_none() {
                        nous_free_tier = if world.is_true(&cached_only).await? {
                            cached_nous_tier.clone()
                        } else {
                            world
                                .call(
                                    &check_nous_free_tier,
                                    "__call__",
                                    Args::default()
                                        .with("force_fresh", force_fresh_nous_tier.clone()),
                                )
                                .await?
                        };
                    }
                    put_item(
                        world,
                        &row,
                        &text("free_tier"),
                        call(world, "builtins:bool", Args::new([nous_free_tier.clone()])).await?,
                    )
                    .await?;
                    put_item(
                        world,
                        &row,
                        &text("unavailable_models"),
                        if world.is_true(&nous_free_tier).await? {
                            item(
                                world,
                                &world
                                    .call(
                                        &partition_nous_models_by_tier,
                                        "__call__",
                                        Args::new([
                                            call(
                                                world,
                                                "builtins:list",
                                                Args::new([models.clone()]),
                                            )
                                            .await?,
                                            raw_pricing.clone(),
                                        ])
                                        .with("free_tier", Val::Bool(true)),
                                    )
                                    .await?,
                                &Val::Int(1),
                            )
                            .await?
                        } else {
                            list(vec![])
                        },
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_22) = &done_21 {
                    let error_22 = error_22.clone();
                    if takes(world, &error_22, &world.name("builtins:Exception")?).await? {
                        done_21 = block(async {
                            put_item(world, &row, &text("free_tier"), Val::Bool(false)).await?;
                            put_item(world, &row, &text("unavailable_models"), list(vec![]))
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_21? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                if !plan_usage.is_none() {
                    usage_basis = world
                        .look_up("hermes_cli.model_picker_usage:usage_basis")
                        .await?;
                    usage_free_models = world
                        .look_up("hermes_cli.model_picker_usage:usage_free_models")
                        .await?;
                    usage_multiplier = world
                        .look_up("hermes_cli.model_picker_usage:usage_multiplier")
                        .await?;
                    put_item(world, &row, &text("usage_multipliers"), {
                        let new_23 = NewDict::default();
                        let mut each_24 = Each::of(world, &models).await?;
                        while let Some(thing_25) = each_24.next(world).await? {
                            let m = thing_25;
                            if !(!{
                                v = world
                                    .call(
                                        &usage_multiplier,
                                        "__call__",
                                        Args::new([world
                                            .call(&raw_pricing, "get", Args::new([m.clone()]))
                                            .await?]),
                                    )
                                    .await?;
                                v.clone()
                            }
                            .is_none())
                            {
                                continue;
                            }
                            new_23.put(m.clone(), v.clone());
                        }
                        new_23.done()
                    })
                    .await?;
                    basis = if world
                        .is_true(&item(world, &row, &text("usage_multipliers")).await?)
                        .await?
                    {
                        world
                            .call(&usage_basis, "__call__", Args::default())
                            .await?
                    } else {
                        Val::None
                    };
                    put_item(
                        world,
                        &row,
                        &text("usage_basis"),
                        if world.is_true(&basis).await? {
                            item(world, &basis, &text("model_id")).await?
                        } else {
                            Val::None
                        },
                    )
                    .await?;
                    put_item(
                        world,
                        &row,
                        &text("usage_basis_name"),
                        if world.is_true(&basis).await? {
                            item(world, &basis, &text("name")).await?
                        } else {
                            Val::None
                        },
                    )
                    .await?;
                    put_item(
                        world,
                        &row,
                        &text("usage_free_models"),
                        world
                            .call(
                                &usage_free_models,
                                "__call__",
                                Args::new([
                                    call(world, "builtins:list", Args::new([models.clone()]))
                                        .await?,
                                    raw_pricing.clone(),
                                ]),
                            )
                            .await?,
                    )
                    .await?;
                    put_item(
                        world,
                        &row,
                        &text("plan_usage"),
                        world
                            .call(
                                &world
                                    .call(
                                        &plan_usage,
                                        "with_pricing",
                                        Args::new([{
                                            let new_26 = NewDict::default();
                                            let mut each_27 = Each::of(world, &models).await?;
                                            while let Some(thing_28) = each_27.next(world).await? {
                                                let m = thing_28;
                                                new_26.put(
                                                    m.clone(),
                                                    world
                                                        .call(
                                                            &raw_pricing,
                                                            "get",
                                                            Args::new([m.clone()]),
                                                        )
                                                        .await?,
                                                );
                                            }
                                            new_26.done()
                                        }]),
                                    )
                                    .await?,
                                "to_payload",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.inventory:inject_local_runtime_row`
fn inject_local_runtime_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut rows = locals.take("rows");
        let ctx = locals.take("ctx");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.inventory:_local_runtime_excluded",
                    Args::new([ctx.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::tuple([rows.clone(), Val::None]));
        }
        let local_row = call(
            world,
            "hermes_cli.inventory:_local_runtime_row",
            Args::new([ctx.clone()]),
        )
        .await?;
        if local_row.is_none() {
            return Ok(Val::tuple([rows.clone(), Val::None]));
        }
        rows = op(
            world,
            Op::Add,
            &call(
                world,
                "hermes_cli.inventory:_without_slug",
                Args::new([rows.clone(), text("llamacpp")]),
            )
            .await?,
            &list(vec![local_row.clone()]),
        )
        .await?;
        let managed_url = Shared::of(
            if world
                .is_true(
                    &world
                        .call(&local_row, "get", Args::new([text("is_current")]))
                        .await?,
                )
                .await?
            {
                call(
                    world,
                    "hermes_cli.inventory:_managed_runtime_url",
                    Args::default(),
                )
                .await?
            } else {
                text("")
            },
        );
        if world.is_true(&managed_url.get()).await? {
            let staged = Shared::of(
                call(
                    world,
                    "builtins:set",
                    Args::new([item(world, &local_row, &text("models")).await?]),
                )
                .await?,
            );
            let is_managed_custom = world.closure(
                "hermes_cli.inventory:inject_local_runtime_row.<locals>._is_managed_custom",
                &[],
                inject_local_runtime_row_is_managed_custom,
                vec![Param {
                    name: "row",
                    kind: "",
                    default: None,
                }],
                &[("managed_url", &managed_url), ("staged", &staged)],
            );
            rows = list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &rows).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let r = thing_3;
                    if !(!(world
                        .is_true(
                            &world
                                .call(&is_managed_custom, "__call__", Args::new([r.clone()]))
                                .await?,
                        )
                        .await?))
                    {
                        continue;
                    }
                    all_1.push(r.clone());
                }
                all_1
            });
        }
        Ok(Val::tuple([rows.clone(), local_row.clone()]))
    })
}

/// `hermes_cli.inventory:inject_local_runtime_row.<locals>._is_managed_custom`
fn inject_local_runtime_row_is_managed_custom(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let managed_url = locals.shared("managed_url");
        let staged = locals.shared("staged");
        let models = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &{
                let first_4 = world.call(&row, "get", Args::new([text("models")])).await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    list(vec![])
                }
            })
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let m = thing_3;
                all_1.push(call(world, "builtins:str", Args::new([m.clone()])).await?);
            }
            all_1
        })
        .await?;
        Ok({
            let first_8 = Val::Bool(
                equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.inventory:_slug",
                        Args::new([row.clone()]),
                    )
                    .await?,
                    &text("custom"),
                )
                .await?,
            );
            if world.is_true(&first_8).await? {
                {
                    let first_7 = call(world, "builtins:bool", Args::new([models.clone()])).await?;
                    if world.is_true(&first_7).await? {
                        {
                            let first_6 = Val::Bool(
                                ordered(world, &models, &staged.get(), std::cmp::Ordering::is_le)
                                    .await?,
                            );
                            if world.is_true(&first_6).await? {
                                Val::Bool(
                                    equal(
                                        world,
                                        &world
                                            .call(
                                                &world
                                                    .call(
                                                        &call(
                                                            world,
                                                            "builtins:str",
                                                            Args::new([{
                                                                let first_5 = world
                                                                    .call(
                                                                        &row,
                                                                        "get",
                                                                        Args::new([text(
                                                                            "api_url",
                                                                        )]),
                                                                    )
                                                                    .await?;
                                                                if world.is_true(&first_5).await? {
                                                                    first_5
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
                                                "rstrip",
                                                Args::new([text("/")]),
                                            )
                                            .await?,
                                        &managed_url.get(),
                                    )
                                    .await?,
                                )
                            } else {
                                first_6
                            }
                        }
                    } else {
                        first_7
                    }
                }
            } else {
                first_8
            }
        })
    })
}

/// `hermes_cli.inventory:_local_runtime_excluded`
fn local_runtime_excluded(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ctx = locals.take("ctx");
        let llamacpp_aliases = world
            .look_up("hermes_cli.providers:LLAMACPP_ALIASES")
            .await?;
        let excluded = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &{
                let first_4 = world.get(&ctx, "excluded_providers").await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    list(vec![])
                }
            })
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                if !world.is_true(&p).await? {
                    continue;
                }
                all_1.push(
                    world
                        .call(
                            &world
                                .call(
                                    &call(world, "builtins:str", Args::new([p.clone()])).await?,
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
        call(
            world,
            "builtins:bool",
            Args::new([op(
                world,
                Op::And,
                &excluded,
                &call(world, "builtins:set", Args::new([llamacpp_aliases.clone()])).await?,
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.inventory:_managed_runtime_url`
fn managed_runtime_url(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut managed = Val::None;
        let mut done_1 = block(async {
            let state_endpoint = world
                .look_up("hermes_cli.local_runtime.endpoint:_state_endpoint")
                .await?;
            managed = world
                .call(&state_endpoint, "__call__", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("")));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_3 = world
                                    .call(
                                        &{
                                            let first_4 = managed.clone();
                                            if world.is_true(&first_4).await? {
                                                first_4
                                            } else {
                                                NewDict::default().done()
                                            }
                                        },
                                        "get",
                                        Args::new([text("base_url")]),
                                    )
                                    .await?;
                                if world.is_true(&first_3).await? {
                                    first_3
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
                "rstrip",
                Args::new([text("/")]),
            )
            .await
    })
}

/// `hermes_cli.inventory:_local_runtime_row`
fn local_runtime_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ctx = locals.take("ctx");
        let mut done_1 = block(async {
            let staged_model_ids = world
                .look_up("hermes_cli.local_runtime.bootstrap:staged_model_ids")
                .await?;
            let llamacpp_aliases = world
                .look_up("hermes_cli.providers:LLAMACPP_ALIASES")
                .await?;
            let llamacpp_provider_id = world
                .look_up("hermes_cli.providers:LLAMACPP_PROVIDER_ID")
                .await?;
            let staged = world
                .call(&staged_model_ids, "__call__", Args::default())
                .await?;
            if !world.is_true(&staged).await? {
                return Ok(Flow::Return(Val::None));
            }
            let mut current = Val::Bool(
                contains(
                    world,
                    &llamacpp_aliases,
                    &world
                        .call(
                            &world
                                .call(
                                    &{
                                        let first_2 = world.get(&ctx, "current_provider").await?;
                                        if world.is_true(&first_2).await? {
                                            first_2
                                        } else {
                                            text("")
                                        }
                                    },
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                )
                .await?,
            );
            if !world.is_true(&current).await? {
                let mut done_3 = block(async {
                    let state_endpoint = world
                        .look_up("hermes_cli.local_runtime.endpoint:_state_endpoint")
                        .await?;
                    let managed = world
                        .call(&state_endpoint, "__call__", Args::default())
                        .await?;
                    current = call(
                        world,
                        "builtins:bool",
                        Args::new([{
                            let first_5 = managed.clone();
                            if world.is_true(&first_5).await? {
                                Val::Bool(
                                    equal(
                                        world,
                                        &world
                                            .call(
                                                &world
                                                    .call(
                                                        &{
                                                            let first_4 = world
                                                                .get(&ctx, "current_base_url")
                                                                .await?;
                                                            if world.is_true(&first_4).await? {
                                                                first_4
                                                            } else {
                                                                text("")
                                                            }
                                                        },
                                                        "strip",
                                                        Args::default(),
                                                    )
                                                    .await?,
                                                "rstrip",
                                                Args::new([text("/")]),
                                            )
                                            .await?,
                                        &world
                                            .call(
                                                &item(world, &managed, &text("base_url")).await?,
                                                "rstrip",
                                                Args::new([text("/")]),
                                            )
                                            .await?,
                                    )
                                    .await?,
                                )
                            } else {
                                first_5
                            }
                        }]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_6) = &done_3 {
                    let error_6 = error_6.clone();
                    if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                        done_3 = block(async {
                            current = Val::Bool(false);
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_3? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            }
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.inventory:_row",
                    Args::new([llamacpp_provider_id.clone(), text("Local"), current.clone()])
                        .with("models", staged.clone())
                        .with(
                            "total_models",
                            call(world, "builtins:len", Args::new([staged.clone()])).await?,
                        )
                        .with("source", text("local-runtime"))
                        .with("authenticated", Val::Bool(true))
                        .with("auth_type", text("local"))
                        .with("warning", Val::None),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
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

/// `hermes_cli.inventory:_prewarm_pricing_async`
fn prewarm_pricing_async(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let current_provider = locals.take("current_provider");
        let current_base_url = locals.take("current_base_url");
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        let pricing_cache_scope = world
            .look_up("hermes_cli.models_pricing:pricing_cache_scope")
            .await?;
        let slugs = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &rows).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                if !(world
                    .is_true(&world.call(&row, "get", Args::new([text("slug")])).await?)
                    .await?)
                {
                    continue;
                }
                all_1.push(Val::tuple([
                    world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_4 =
                                        world.call(&row, "get", Args::new([text("slug")])).await?;
                                    if world.is_true(&first_4).await? {
                                        first_4
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    if world
                        .is_true(
                            &world
                                .call(
                                    &world
                                        .call(
                                            &call(
                                                world,
                                                "builtins:str",
                                                Args::new([{
                                                    let first_5 = world
                                                        .call(
                                                            &row,
                                                            "get",
                                                            Args::new([text("slug")]),
                                                        )
                                                        .await?;
                                                    if world.is_true(&first_5).await? {
                                                        first_5
                                                    } else {
                                                        text("")
                                                    }
                                                }]),
                                            )
                                            .await?,
                                            "lower",
                                            Args::default(),
                                        )
                                        .await?,
                                    "startswith",
                                    Args::new([text("custom:")]),
                                )
                                .await?,
                        )
                        .await?
                    {
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_6 = world
                                    .call(&row, "get", Args::new([text("api_url")]))
                                    .await?;
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?
                    } else {
                        text("")
                    },
                ]));
            }
            all_1
        })
        .await?;
        let endpoint_scope = call(
            world,
            "builtins:tuple",
            Args::new([call(
                world,
                "builtins:sorted",
                Args::new([list({
                    let mut all_7 = Vec::new();
                    let mut each_8 = Each::of(world, &slugs).await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        let [part_10, part_11] = unpack(world, &thing_9).await?;
                        let slug = part_10;
                        let base_url = part_11;
                        all_7.push(Val::tuple([
                            slug.clone(),
                            world
                                .call(
                                    &pricing_cache_scope,
                                    "__call__",
                                    Args::new([slug.clone()])
                                        .with("base_url", base_url.clone())
                                        .with("current_provider", current_provider.clone())
                                        .with("current_base_url", current_base_url.clone()),
                                )
                                .await?,
                        ]));
                    }
                    all_7
                })]),
            )
            .await?]),
        )
        .await?;
        let prewarm_key = Shared::of(Val::tuple([
            world
                .call(&hermes_home_key, "__call__", Args::default())
                .await?,
            endpoint_scope.clone(),
        ]));
        let scope_12 = world
            .look_up("hermes_cli.inventory:_pricing_prewarm_lock")
            .await?;
        enter(world, &scope_12).await?;
        let done_13 = block(async {
            let current = world
                .call(
                    &world
                        .look_up("hermes_cli.inventory:_pricing_prewarm_threads")
                        .await?,
                    "get",
                    Args::new([prewarm_key.get()]),
                )
                .await?;
            if !current.is_none()
                && world
                    .is_true(&world.call(&current, "is_alive", Args::default()).await?)
                    .await?
            {
                return Ok(Flow::Return(current.clone()));
            }
            let worker_rows = Shared::of(list({
                let mut all_14 = Vec::new();
                let mut each_15 = Each::of(world, &rows).await?;
                while let Some(thing_16) = each_15.next(world).await? {
                    let row = thing_16;
                    all_14.push({
                        let new_17 = NewDict::default();
                        new_17.all(&row, world).await?;
                        new_17.put(
                            text("models"),
                            call(
                                world,
                                "builtins:list",
                                Args::new([{
                                    let first_18 = world
                                        .call(&row, "get", Args::new([text("models")]))
                                        .await?;
                                    if world.is_true(&first_18).await? {
                                        first_18
                                    } else {
                                        list(vec![])
                                    }
                                }]),
                            )
                            .await?,
                        );
                        new_17.done()
                    });
                }
                all_14
            }));
            let worker = world.closure(
                "hermes_cli.inventory:_prewarm_pricing_async.<locals>._worker",
                &[],
                prewarm_pricing_async_worker,
                vec![],
                &[("prewarm_key", &prewarm_key), ("worker_rows", &worker_rows)],
            );
            let thread = call(
                world,
                "hermes_cli.inventory:Thread",
                Args::default()
                    .with(
                        "target",
                        world
                            .get(
                                &call(world, "hermes_cli.inventory:copy_context", Args::default())
                                    .await?,
                                "run",
                            )
                            .await?,
                    )
                    .with("args", Val::tuple([worker.clone()]))
                    .with("name", text("hermes-picker-pricing-prewarm"))
                    .with("daemon", Val::Bool(true)),
            )
            .await?;
            let new_19 = thread.clone();
            put_item(
                world,
                &world
                    .look_up("hermes_cli.inventory:_pricing_prewarm_threads")
                    .await?,
                &prewarm_key.get(),
                new_19,
            )
            .await?;
            world.call(&thread, "start", Args::default()).await?;
            return Ok(Flow::Return(thread.clone()));
        })
        .await;
        match leave(world, &scope_12, done_13).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.inventory:_prewarm_pricing_async.<locals>._worker`
fn prewarm_pricing_async_worker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prewarm_key = locals.shared("prewarm_key");
        let worker_rows = locals.shared("worker_rows");
        let done_1 = block(async {
            call(
                world,
                "hermes_cli.inventory:_apply_pricing",
                Args::new([worker_rows.get()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            let scope_3 = world
                .look_up("hermes_cli.inventory:_pricing_prewarm_lock")
                .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                if is_same(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.inventory:_pricing_prewarm_threads")
                                .await?,
                            "get",
                            Args::new([prewarm_key.get()]),
                        )
                        .await?,
                    &call(
                        world,
                        "hermes_cli.inventory:current_thread",
                        Args::default(),
                    )
                    .await?,
                ) {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.inventory:_pricing_prewarm_threads")
                                .await?,
                            "pop",
                            Args::new([prewarm_key.get(), Val::None]),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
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

/// `hermes_cli.inventory:_moa_provider_row`
fn moa_provider_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current_provider = locals.take("current_provider");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.inventory:_raw_config_has_enabled_moa_preset",
                    Args::default(),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
let load_config = world.look_up("hermes_cli.config:load_config").await?;
let normalize_moa_config = world.look_up("hermes_cli.moa_config:normalize_moa_config").await?;
let cfg = world.call(&normalize_moa_config, "__call__", Args::new([{ let first_2 = world.call(&world.call(&load_config, "__call__", Args::default()).await?, "get", Args::new([text("moa")])).await?;
if world.is_true(&first_2).await? { first_2 } else { NewDict::default().done() } }])).await?;
let models = call(world, "builtins:list", Args::new([world.call(&world.call(&cfg, "get", Args::new([text("presets"), NewDict::default().done()])).await?, "keys", Args::default()).await?])).await?;
if !world.is_true(&models).await? {
return Ok(Flow::Return(Val::None));
}
return Ok(Flow::Return(call(world, "hermes_cli.inventory:_row", Args::new([text("moa"), text("Mixture of Agents"), Val::Bool(equal(world, &world.call(&{ let first_3 = current_provider.clone();
if world.is_true(&first_3).await? { first_3 } else { text("") } }, "lower", Args::default()).await?, &text("moa")).await?)]).with("models", models.clone()).with("total_models", call(world, "builtins:len", Args::new([models.clone()])).await?).with("source", text("virtual")).with("authenticated", Val::Bool(true)).with("auth_type", text("virtual")).with("warning", text("Aggregator is the acting model billed for the run; references only advise once per user turn by default."))).await?));
}).await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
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

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.inventory:ConfigContext.allow_nous_plan",
        config_context_allow_nous_plan
    ),
    code!(
        "hermes_cli.inventory:ConfigContext.with_overrides",
        config_context_with_overrides
    ),
    code!(
        "hermes_cli.inventory:load_picker_context",
        load_picker_context
    ),
    code!(
        "hermes_cli.inventory:session_picker_context",
        session_picker_context
    ),
    code!("hermes_cli.inventory:_slug", slug),
    code!("hermes_cli.inventory:_without_slug", without_slug),
    code!(
        "hermes_cli.inventory:build_models_payload",
        build_models_payload
    ),
    code!(
        "hermes_cli.inventory:_strip_aggregator_overlaps",
        strip_aggregator_overlaps
    ),
    code!(
        "hermes_cli.inventory:build_model_options_payload",
        build_model_options_payload
    ),
    code!("hermes_cli.inventory:_apply_limits", apply_limits),
    code!("hermes_cli.inventory:_session_usage", session_usage),
    code!("hermes_cli.inventory:_apply_usage", apply_usage),
    code!("hermes_cli.inventory:_iso_from_epoch", iso_from_epoch),
    code!("hermes_cli.inventory:_usage_fetch_mode", usage_fetch_mode),
    code!(
        "hermes_cli.inventory:_pool_usage_accounts",
        pool_usage_accounts
    ),
    code!("hermes_cli.inventory:_pool_entry_host", pool_entry_host),
    code!(
        "hermes_cli.inventory:_pool_entry_route_base_url",
        pool_entry_route_base_url
    ),
    code!(
        "hermes_cli.inventory:build_aux_picker_rows",
        build_aux_picker_rows
    ),
    code!(
        "hermes_cli.inventory:format_aux_picker_entries",
        format_aux_picker_entries
    ),
    code!(
        "hermes_cli.inventory:_reasoning_catalog_reader",
        reasoning_catalog_reader
    ),
    code!(
        "hermes_cli.inventory:_apply_capabilities",
        apply_capabilities
    ),
    code!("hermes_cli.inventory:_apply_featured", apply_featured),
    code!("hermes_cli.inventory:_apply_row_aliases", apply_row_aliases),
    code!(
        "hermes_cli.inventory:_provider_auth_hint",
        provider_auth_hint
    ),
    code!("hermes_cli.inventory:_row", row),
    code!("hermes_cli.inventory:_canonical_row", canonical_row),
    code!(
        "hermes_cli.inventory:_append_unconfigured_rows",
        append_unconfigured_rows
    ),
    code!(
        "hermes_cli.inventory:_anthropic_oauth_credentials_present",
        anthropic_oauth_credentials_present
    ),
    code!(
        "hermes_cli.inventory:_filter_explicit_provider_rows",
        filter_explicit_provider_rows
    ),
    code!(
        "hermes_cli.inventory:_external_process_signed_in",
        external_process_signed_in
    ),
    code!(
        "hermes_cli.inventory:_external_process_next_step",
        external_process_next_step
    ),
    code!(
        "hermes_cli.inventory:_raw_config_has_enabled_moa_preset",
        raw_config_has_enabled_moa_preset
    ),
    code!(
        "hermes_cli.inventory:_apply_picker_hints",
        apply_picker_hints
    ),
    code!("hermes_cli.inventory:_reorder_canonical", reorder_canonical),
    code!(
        "hermes_cli.inventory:_attach_nous_plan_usage",
        attach_nous_plan_usage
    ),
    code!("hermes_cli.inventory:_plan_usage_window", plan_usage_window),
    code!("hermes_cli.inventory:_apply_pricing", apply_pricing),
    code!(
        "hermes_cli.inventory:inject_local_runtime_row",
        inject_local_runtime_row
    ),
    code!(
        "hermes_cli.inventory:_local_runtime_excluded",
        local_runtime_excluded
    ),
    code!(
        "hermes_cli.inventory:_managed_runtime_url",
        managed_runtime_url
    ),
    code!("hermes_cli.inventory:_local_runtime_row", local_runtime_row),
    code!(
        "hermes_cli.inventory:_prewarm_pricing_async",
        prewarm_pricing_async
    ),
    code!("hermes_cli.inventory:_moa_provider_row", moa_provider_row),
];
