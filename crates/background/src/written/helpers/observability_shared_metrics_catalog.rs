//! `hermes_cli.observability.shared_metrics_catalog` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.observability.shared_metrics_catalog:_skill_dir_names`
fn skill_dir_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:frozenset",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(
                            world,
                            &world
                                .call(&root, "rglob", Args::new([text("SKILL.md")]))
                                .await?,
                        )
                        .await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let p = thing_4;
                            all_2.push(
                                world
                                    .call(
                                        &world.get(&p, "parent.name").await?,
                                        "lower",
                                        Args::default(),
                                    )
                                    .await?,
                            );
                        }
                        all_2
                    })]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(world, "builtins:frozenset", Args::default()).await?,
                    ));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_catalog:_yaml_stems`
fn yaml_stems(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:frozenset",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(
                            world,
                            &world
                                .call(&root, "glob", Args::new([text("*.yaml")]))
                                .await?,
                        )
                        .await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let p = thing_4;
                            all_2.push(
                                world
                                    .call(&world.get(&p, "stem").await?, "lower", Args::default())
                                    .await?,
                            );
                        }
                        all_2
                    })]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(world, "builtins:frozenset", Args::default()).await?,
                    ));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_catalog:bundled_skill_names`
fn bundled_skill_names(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_bundled_skills_dir = world
            .look_up("hermes_constants:get_bundled_skills_dir")
            .await?;
        let get_optional_skills_dir = world
            .look_up("hermes_constants:get_optional_skills_dir")
            .await?;
        op(
            world,
            Op::Or,
            &call(
                world,
                "hermes_cli.observability.shared_metrics_catalog:_skill_dir_names",
                Args::new([world
                    .call(
                        &get_bundled_skills_dir,
                        "__call__",
                        Args::new([op(
                            world,
                            Op::Div,
                            &world
                                .look_up(
                                    "hermes_cli.observability.shared_metrics_catalog:_REPO_ROOT",
                                )
                                .await?,
                            &text("skills"),
                        )
                        .await?]),
                    )
                    .await?]),
            )
            .await?,
            &call(
                world,
                "hermes_cli.observability.shared_metrics_catalog:_skill_dir_names",
                Args::new([world
                    .call(
                        &get_optional_skills_dir,
                        "__call__",
                        Args::new([op(
                            world,
                            Op::Div,
                            &world
                                .look_up(
                                    "hermes_cli.observability.shared_metrics_catalog:_REPO_ROOT",
                                )
                                .await?,
                            &text("optional-skills"),
                        )
                        .await?]),
                    )
                    .await?]),
            )
            .await?,
        )
        .await
    })
}

/// `hermes_cli.observability.shared_metrics_catalog:plugin_catalog_names`
fn plugin_catalog_names(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.observability.shared_metrics_catalog:_yaml_stems",
            Args::new([op(
                world,
                Op::Div,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_catalog:_REPO_ROOT")
                    .await?,
                &text("plugin-catalog"),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.observability.shared_metrics_catalog:provider_names`
fn provider_names(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let providers = world.look_up("providers").await?;
        let provider_aliases = world.look_up("hermes_cli.auth:_PROVIDER_ALIASES").await?;
        let builtin_provider_ids = world
            .look_up("hermes_cli.auth:BUILTIN_PROVIDER_IDS")
            .await?;
        let catalog_aliases = world
            .look_up("hermes_cli.models_catalog_static:_PROVIDER_ALIASES")
            .await?;
        let aliases = world.look_up("hermes_cli.providers:ALIASES").await?;
        let hermes_overlays = world
            .look_up("hermes_cli.providers:HERMES_OVERLAYS")
            .await?;
        world
            .call(&providers, "list_providers", Args::default())
            .await?;
        let bundled = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&providers, "_REGISTRY").await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let name = part_4;
                let _profile = part_5;
                if !(equal(
                    world,
                    &world
                        .call(
                            &world.get(&providers, "_SOURCES").await?,
                            "get",
                            Args::new([name.clone()]),
                        )
                        .await?,
                    &text("bundled"),
                )
                .await?)
                {
                    continue;
                }
                let mut each_6 = Each::of(
                    world,
                    &Val::tuple({
                        let mut all_8 = Vec::new();
                        all_8.push(name.clone());
                        all_8.extend(world.items(&world.get(&_profile, "aliases").await?).await?);
                        all_8
                    }),
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let alias = thing_7;
                    all_1.push(alias.clone());
                }
            }
            all_1
        })
        .await?;
        world
            .call(
                &builtin_provider_ids,
                "union",
                Args::new([
                    hermes_overlays.clone(),
                    aliases.clone(),
                    provider_aliases.clone(),
                    catalog_aliases.clone(),
                    bundled.clone(),
                    Val::tuple([
                        text("openrouter"),
                        world
                            .look_up("hermes_cli.observability.shared_metrics_catalog:CUSTOM")
                            .await?,
                    ]),
                ]),
            )
            .await
    })
}

/// `hermes_cli.observability.shared_metrics_catalog:custom_provider_aliases`
fn custom_provider_aliases(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let auth = world.look_up("hermes_cli.auth").await?;
        let models = world.look_up("hermes_cli.models").await?;
        let providers = world.look_up("hermes_cli.providers").await?;
        let tables = Val::tuple([
            world.get(&providers, "ALIASES").await?,
            call(
                world,
                "builtins:getattr",
                Args::new([
                    auth.clone(),
                    text("_PROVIDER_ALIASES"),
                    NewDict::default().done(),
                ]),
            )
            .await?,
            call(
                world,
                "builtins:getattr",
                Args::new([
                    models.clone(),
                    text("_PROVIDER_ALIASES"),
                    NewDict::default().done(),
                ]),
            )
            .await?,
        ]);
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &tables).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let table = thing_3;
                    let mut each_4 =
                        Each::of(world, &world.call(&table, "items", Args::default()).await?)
                            .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let [part_6, part_7] = unpack(world, &thing_5).await?;
                        let alias = part_6;
                        let canon = part_7;
                        if !(equal(
                            world,
                            &canon,
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_catalog:CUSTOM")
                                .await?,
                        )
                        .await?)
                        {
                            continue;
                        }
                        all_1.push(alias.clone());
                    }
                }
                all_1
            })]),
        )
        .await
    })
}

/// `hermes_cli.observability.shared_metrics_catalog:bundled_platform_names`
fn bundled_platform_names(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_bundled_plugins_dir = world
            .look_up("hermes_cli.plugins:get_bundled_plugins_dir")
            .await?;
        let root = op(
            world,
            Op::Div,
            &world
                .call(&get_bundled_plugins_dir, "__call__", Args::default())
                .await?,
            &text("platforms"),
        )
        .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:frozenset",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 =
                            Each::of(world, &world.call(&root, "iterdir", Args::default()).await?)
                                .await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let p = thing_4;
                            if !(world
                                .is_true(
                                    &world
                                        .call(
                                            &op(world, Op::Div, &p, &text("plugin.yaml")).await?,
                                            "is_file",
                                            Args::default(),
                                        )
                                        .await?,
                                )
                                .await?)
                            {
                                continue;
                            }
                            all_2.push(
                                world
                                    .call(&world.get(&p, "name").await?, "lower", Args::default())
                                    .await?,
                            );
                        }
                        all_2
                    })]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(world, "builtins:frozenset", Args::default()).await?,
                    ));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_catalog:catalog_platform_names`
fn catalog_platform_names(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let catalog_tiers = world
            .look_up("hermes_cli.plugin_catalog:CATALOG_TIERS")
            .await?;
        let load_catalog = world
            .look_up("hermes_cli.plugin_catalog:load_catalog")
            .await?;
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(&load_catalog, "__call__", Args::default())
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let e = thing_3;
                    if !((equal(world, &world.get(&e, "category").await?, &text("platform"))
                        .await?)
                        && (contains(world, &catalog_tiers, &world.get(&e, "tier").await?).await?))
                    {
                        continue;
                    }
                    all_1.push(world.get(&e, "name").await?);
                }
                all_1
            })]),
        )
        .await
    })
}

/// `hermes_cli.observability.shared_metrics_catalog:platform_metric_name`
fn platform_metric_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let core = locals.take("core");
        let name = call(
            world,
            "hermes_cli.observability.shared_metrics_catalog:_norm",
            Args::new([call(
                world,
                "builtins:getattr",
                Args::new([raw.clone(), text("value"), raw.clone()]),
            )
            .await?]),
        )
        .await?;
        if (contains(world, &core, &name).await?) || (contains(world, &call(world, "hermes_cli.observability.shared_metrics_catalog:_safe", Args::new([world.look_up("hermes_cli.observability.shared_metrics_catalog:bundled_platform_names").await?])).await?, &name).await?) {
return Ok(name.clone());
}
        if !world.is_true(&name).await? {
            return Ok(text("plugin"));
        }
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.observability.shared_metrics_catalog:_catalog_platform_owner",
                Args::new([
                    call(
                        world,
                        "builtins:str",
                        Args::new([world
                            .call(&get_hermes_home, "__call__", Args::default())
                            .await?]),
                    )
                    .await?,
                    name.clone(),
                ]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("plugin")
            }
        })
    })
}

/// `hermes_cli.observability.shared_metrics_catalog:_catalog_platform_owner`
fn catalog_platform_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let platform = locals.take("platform");
        let mut done_1 = block(async {
let inspect = world.look_up("inspect").await?;
let platform_registry = world.look_up("gateway.platform_registry:platform_registry").await?;
let read_sidecar_rows = world.look_up("hermes_cli.plugins_provenance:read_sidecar_rows").await?;
let entry = world.call(&platform_registry, "get", Args::new([platform.clone()])).await?;
if entry.is_none() || (!equal(world, &call(world, "builtins:getattr", Args::new([entry.clone(), text("source"), text("")])).await?, &text("plugin")).await?) {
return Ok(Flow::Return(Val::None));
}
let plugins_dir = world.call(&op(world, Op::Div, &call(world, "hermes_cli.observability.shared_metrics_catalog:Path", Args::new([home.clone()])).await?, &text("plugins")).await?, "resolve", Args::default()).await?;
let code_path = world.call(&call(world, "hermes_cli.observability.shared_metrics_catalog:Path", Args::new([world.call(&inspect, "getfile", Args::new([world.get(&entry, "adapter_factory").await?])).await?])).await?, "resolve", Args::default()).await?;
if !(world.is_true(&world.call(&code_path, "is_relative_to", Args::new([plugins_dir.clone()])).await?).await?) || (equal(world, &world.get(&code_path, "parent").await?, &plugins_dir).await?) {
return Ok(Flow::Return(Val::None));
}
let mut row = world.call(&world.call(&read_sidecar_rows, "__call__", Args::new([plugins_dir.clone()])).await?, "get", Args::new([item(world, &world.get(&world.call(&code_path, "relative_to", Args::new([plugins_dir.clone()])).await?, "parts").await?, &Val::Int(0)).await?])).await?;
row = if world.is_instance(&row, &world.name("builtins:dict")?).await? { row.clone() } else { NewDict::default().done() };
let block_ = world.call(&row, "get", Args::new([text("catalog")])).await?;
let name = call(world, "hermes_cli.observability.shared_metrics_catalog:_norm", Args::new([if world.is_instance(&block_, &world.name("builtins:dict")?).await? { world.call(&block_, "get", Args::new([text("name")])).await? } else { world.call(&row, "get", Args::new([text("catalog_name")])).await? }])).await?;
return Ok(Flow::Return(if contains(world, &call(world, "hermes_cli.observability.shared_metrics_catalog:_safe", Args::new([world.look_up("hermes_cli.observability.shared_metrics_catalog:catalog_platform_names").await?])).await?, &name).await? { name.clone() } else { Val::None }));
}).await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_catalog:logger")
                                .await?,
                            "debug",
                            Args::new([text("Shared-metrics platform provenance unavailable")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_catalog:_norm`
fn norm(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
            {
                world
                    .call(
                        &world.call(&value, "strip", Args::default()).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?
            } else {
                text("")
            },
        )
    })
}

/// `hermes_cli.observability.shared_metrics_catalog:_safe`
fn safe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let loader = locals.take("loader");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world.call(&loader, "__call__", Args::default()).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_catalog:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("Shared-metrics catalog %s unavailable"),
                                world.get(&loader, "__name__").await?,
                            ])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(
                        call(world, "builtins:frozenset", Args::default()).await?,
                    ));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_catalog:skill_metric_name`
fn skill_metric_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let name = call(
            world,
            "hermes_cli.observability.shared_metrics_catalog:_norm",
            Args::new([raw.clone()]),
        )
        .await?;
        Ok(
            if contains(
                world,
                &call(
                    world,
                    "hermes_cli.observability.shared_metrics_catalog:_safe",
                    Args::new([world
                        .look_up(
                            "hermes_cli.observability.shared_metrics_catalog:bundled_skill_names",
                        )
                        .await?]),
                )
                .await?,
                &name,
            )
            .await?
            {
                name.clone()
            } else {
                world
                    .look_up("hermes_cli.observability.shared_metrics_catalog:CUSTOM")
                    .await?
            },
        )
    })
}

/// `hermes_cli.observability.shared_metrics_catalog:provider_metric_name`
fn provider_metric_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let provider_identifier_max_length = world
            .look_up(
                "hermes_cli.observability.shared_metrics_contract:PROVIDER_IDENTIFIER_MAX_LENGTH",
            )
            .await?;
        let metric_identifier = world
            .look_up("hermes_cli.observability.shared_metrics_contract:_metric_identifier")
            .await?;
        let mut name = world
            .call(
                &metric_identifier,
                "__call__",
                Args::new([raw.clone()]).with("max_length", provider_identifier_max_length.clone()),
            )
            .await?;
        if equal(world, &name, &text("unknown")).await? {
            return Ok(name.clone());
        }
        if world.is_true(&world.call(&name, "startswith", Args::new([world.look_up("hermes_cli.observability.shared_metrics_catalog:CUSTOM").await?])).await?).await? || (contains(world, &call(world, "hermes_cli.observability.shared_metrics_catalog:_safe", Args::new([world.look_up("hermes_cli.observability.shared_metrics_catalog:custom_provider_aliases").await?])).await?, &name).await?) {
return world.look_up("hermes_cli.observability.shared_metrics_catalog:CUSTOM").await;
}
        name = world
            .call(
                &world
                    .look_up("hermes_cli.observability.shared_metrics_catalog:_CANONICAL_PROVIDERS")
                    .await?,
                "get",
                Args::new([name.clone(), name.clone()]),
            )
            .await?;
        Ok(
            if (contains(
                world,
                &call(
                    world,
                    "hermes_cli.observability.shared_metrics_catalog:_safe",
                    Args::new([world
                        .look_up("hermes_cli.observability.shared_metrics_catalog:provider_names")
                        .await?]),
                )
                .await?,
                &name,
            )
            .await?)
                || world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.observability.shared_metrics_catalog:_models_dev_provider",
                            Args::new([name.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                name.clone()
            } else {
                world
                    .look_up("hermes_cli.observability.shared_metrics_catalog:CUSTOM")
                    .await?
            },
        )
    })
}

/// `hermes_cli.observability.shared_metrics_catalog:_models_dev_provider`
fn models_dev_provider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let mut done_1 = block(async {
            let get_provider_info = world.look_up("agent.models_dev:get_provider_info").await?;
            return Ok(Flow::Return(Val::Bool(
                !world
                    .call(
                        &get_provider_info,
                        "__call__",
                        Args::new([name.clone()]).with("allow_network", Val::Bool(false)),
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
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.observability.shared_metrics_catalog:_skill_dir_names",
        skill_dir_names
    ),
    code!(
        "hermes_cli.observability.shared_metrics_catalog:_yaml_stems",
        yaml_stems
    ),
    code!(
        "hermes_cli.observability.shared_metrics_catalog:bundled_skill_names",
        bundled_skill_names
    ),
    code!(
        "hermes_cli.observability.shared_metrics_catalog:plugin_catalog_names",
        plugin_catalog_names
    ),
    code!(
        "hermes_cli.observability.shared_metrics_catalog:provider_names",
        provider_names
    ),
    code!(
        "hermes_cli.observability.shared_metrics_catalog:custom_provider_aliases",
        custom_provider_aliases
    ),
    code!(
        "hermes_cli.observability.shared_metrics_catalog:bundled_platform_names",
        bundled_platform_names
    ),
    code!(
        "hermes_cli.observability.shared_metrics_catalog:catalog_platform_names",
        catalog_platform_names
    ),
    code!(
        "hermes_cli.observability.shared_metrics_catalog:platform_metric_name",
        platform_metric_name
    ),
    code!(
        "hermes_cli.observability.shared_metrics_catalog:_catalog_platform_owner",
        catalog_platform_owner
    ),
    code!(
        "hermes_cli.observability.shared_metrics_catalog:_norm",
        norm
    ),
    code!(
        "hermes_cli.observability.shared_metrics_catalog:_safe",
        safe
    ),
    code!(
        "hermes_cli.observability.shared_metrics_catalog:skill_metric_name",
        skill_metric_name
    ),
    code!(
        "hermes_cli.observability.shared_metrics_catalog:provider_metric_name",
        provider_metric_name
    ),
    code!(
        "hermes_cli.observability.shared_metrics_catalog:_models_dev_provider",
        models_dev_provider
    ),
];
