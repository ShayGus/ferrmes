//! `hermes_cli.observability.shared_metrics_disabled` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.observability.shared_metrics_disabled:set_process_surface`
fn set_process_surface(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        put_global(world, "hermes_cli.observability.shared_metrics_disabled", "_process_surface", if equal(world, &command, &text("tui_gateway")).await? { text("tui_gateway") } else { world.call(&world.look_up("hermes_cli.observability.shared_metrics_disabled:_COMMAND_SURFACES").await?, "get", Args::new([command.clone()])).await? }).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_disabled:current_surface`
fn current_surface(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let surface = world
            .look_up("hermes_cli.observability.shared_metrics_disabled:_process_surface")
            .await?;
        if equal(world, &surface, &text("web")).await? {
            let web_setup_surface = world
                .look_up("hermes_cli.observability.shared_metrics_setup:web_setup_surface")
                .await?;
            return world
                .call(&web_setup_surface, "__call__", Args::default())
                .await;
        }
        if equal(world, &surface, &text("tui_gateway")).await? {
            let mut done_1 = block(async {
                let resolve_session_platform = world
                    .look_up("tui_gateway.server:_resolve_session_platform")
                    .await?;
                return Ok(Flow::Return(
                    world
                        .call(&resolve_session_platform, "__call__", Args::default())
                        .await?,
                ));
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
                        return Ok(Flow::Return(text("tui")));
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
        Ok(surface.clone())
    })
}

/// `hermes_cli.observability.shared_metrics_disabled:_bundled_plugin_names`
fn bundled_plugin_names(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_bundled_plugins_dir = world
            .look_up("hermes_cli.plugins:get_bundled_plugins_dir")
            .await?;
        let root = world
            .call(&get_bundled_plugins_dir, "__call__", Args::default())
            .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:frozenset",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(
                            world,
                            &list({
                                let mut all_5 = Vec::new();
                                all_5.extend(
                                    world
                                        .items(
                                            &world
                                                .call(
                                                    &root,
                                                    "glob",
                                                    Args::new([text("*/plugin.yaml")]),
                                                )
                                                .await?,
                                        )
                                        .await?,
                                );
                                all_5.extend(
                                    world
                                        .items(
                                            &world
                                                .call(
                                                    &root,
                                                    "glob",
                                                    Args::new([text("*/*/plugin.yaml")]),
                                                )
                                                .await?,
                                        )
                                        .await?,
                                );
                                all_5
                            }),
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
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(world, "builtins:frozenset", Args::default()).await?,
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

/// `hermes_cli.observability.shared_metrics_disabled:plugin_metric_name`
fn plugin_metric_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let norm = world
            .look_up("hermes_cli.observability.shared_metrics_catalog:_norm")
            .await?;
        let safe = world
            .look_up("hermes_cli.observability.shared_metrics_catalog:_safe")
            .await?;
        let plugin_catalog_names = world
            .look_up("hermes_cli.observability.shared_metrics_catalog:plugin_catalog_names")
            .await?;
        let name = item(
            world,
            &world
                .call(
                    &world
                        .call(&norm, "__call__", Args::new([raw.clone()]))
                        .await?,
                    "rsplit",
                    Args::new([text("/"), Val::Int(1)]),
                )
                .await?,
            &Val::Int(-1),
        )
        .await?;
        Ok(if world.is_true(&name).await? && ((contains(world, &world.call(&safe, "__call__", Args::new([world.look_up("hermes_cli.observability.shared_metrics_disabled:_bundled_plugin_names").await?])).await?, &name).await?) || (contains(world, &world.call(&safe, "__call__", Args::new([plugin_catalog_names.clone()])).await?, &name).await?)) { name.clone() } else { world.look_up("hermes_cli.observability.shared_metrics_disabled:CUSTOM").await? })
    })
}

/// `hermes_cli.observability.shared_metrics_disabled:skill_metric_name`
fn skill_metric_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let catalog_skill_name = world
            .look_up("hermes_cli.observability.shared_metrics_catalog:skill_metric_name")
            .await?;
        world
            .call(&catalog_skill_name, "__call__", Args::new([raw.clone()]))
            .await
    })
}

/// `hermes_cli.observability.shared_metrics_disabled:default_on_settings`
fn default_on_settings(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default_config = world.look_up("hermes_cli.config:DEFAULT_CONFIG").await?;
        let feature_disabled_name_max_length = Shared::of(world.look_up("hermes_cli.observability.shared_metrics_contract:FEATURE_DISABLED_NAME_MAX_LENGTH").await?);
        let metric_identifier = Shared::of(
            world
                .look_up("hermes_cli.observability.shared_metrics_contract:_metric_identifier")
                .await?,
        );
        let paths = Shared::of(call(world, "builtins:set", Args::default()).await?);
        let walk = Shared::of(Val::None);
        walk.set(world.closure(
            "hermes_cli.observability.shared_metrics_disabled:default_on_settings.<locals>.walk",
            &[],
            default_on_settings_walk,
            vec![
                Param {
                    name: "node",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "prefix",
                    kind: "",
                    default: None,
                },
            ],
            &[
                (
                    "FEATURE_DISABLED_NAME_MAX_LENGTH",
                    &feature_disabled_name_max_length,
                ),
                ("_metric_identifier", &metric_identifier),
                ("paths", &paths),
                ("walk", &walk),
            ],
        ));
        world
            .call(
                &walk.get(),
                "__call__",
                Args::new([default_config.clone(), text("")]),
            )
            .await?;
        call(world, "builtins:frozenset", Args::new([paths.get()])).await
    })
}

/// `hermes_cli.observability.shared_metrics_disabled:default_on_settings.<locals>.walk`
fn default_on_settings_walk(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let node = locals.take("node");
        let prefix = locals.take("prefix");
        let feature_disabled_name_max_length = locals.shared("FEATURE_DISABLED_NAME_MAX_LENGTH");
        let metric_identifier = locals.shared("_metric_identifier");
        let paths = locals.shared("paths");
        let walk = locals.shared("walk");
        let mut each_1 =
            Each::of(world, &world.call(&node, "items", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let key = part_3;
            let value = part_4;
            if !(world
                .is_instance(&key, &world.name("builtins:str")?)
                .await?)
                || world
                    .is_true(
                        &world
                            .call(&key, "startswith", Args::new([text("_")]))
                            .await?,
                    )
                    .await?
            {
                continue;
            }
            let path = {
                let mut shown_5 = String::new();
                shown_5 += &shown(world, &prefix, ' ', "").await?;
                shown_5 += &shown(world, &key, ' ', "").await?;
                Val::from(shown_5)
            };
            if world
                .is_instance(&value, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(
                        &walk.get(),
                        "__call__",
                        Args::new([value.clone(), {
                            let mut shown_6 = String::new();
                            shown_6 += &shown(world, &path, ' ', "").await?;
                            shown_6.push_str(".");
                            Val::from(shown_6)
                        }]),
                    )
                    .await?;
            } else if matches!(value.clone(), Val::Bool(true))
                && (equal(
                    world,
                    &world
                        .call(
                            &metric_identifier.get(),
                            "__call__",
                            Args::new([path.clone()])
                                .with("max_length", feature_disabled_name_max_length.get()),
                        )
                        .await?,
                    &path,
                )
                .await?)
            {
                world
                    .call(&paths.get(), "add", Args::new([path.clone()]))
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_disabled:_get`
fn get(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let path = locals.take("path");
        let mut node = config.clone();
        let mut each_1 = Each::of(
            world,
            &world.call(&path, "split", Args::new([text(".")])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let part = thing_2;
            if !(world
                .is_instance(&node, &world.name("builtins:dict")?)
                .await?)
                || (!contains(world, &node, &part).await?)
            {
                return Ok(Val::Bool(true));
            }
            node = item(world, &node, &part).await?;
        }
        Ok(node.clone())
    })
}

/// `hermes_cli.observability.shared_metrics_disabled:_on`
fn on(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?
        {
            return Ok(Val::Bool(
                !contains(
                    world,
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_disabled:_OFF")
                        .await?,
                    &world
                        .call(
                            &world.call(&value, "strip", Args::default()).await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                )
                .await?,
            ));
        }
        call(world, "builtins:bool", Args::new([value.clone()])).await
    })
}

/// `hermes_cli.observability.shared_metrics_disabled:_setting_transitions`
fn setting_transitions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old = locals.take("old");
        let new = locals.take("new");
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([call(
                    world,
                    "hermes_cli.observability.shared_metrics_disabled:default_on_settings",
                    Args::default(),
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let path = thing_2;
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    call(
                        world,
                        "hermes_cli.observability.shared_metrics_disabled:_get",
                        Args::new([old.clone(), path.clone()]),
                    )
                    .await?,
                    call(
                        world,
                        "hermes_cli.observability.shared_metrics_disabled:_get",
                        Args::new([new.clone(), path.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?;
            let mut before = part_3;
            let mut after = part_4;
            if {
                let mut found_5 = false;
                let mut each_7 =
                    Each::of(world, &Val::tuple([before.clone(), after.clone()])).await?;
                'search_6: while let Some(thing_8) = each_7.next(world).await? {
                    let value = thing_8;
                    if (world
                        .is_instance(&value, &world.name("builtins:str")?)
                        .await?
                        && (contains(world, &value, &text("${")).await?))
                    {
                        found_5 = true;
                        break 'search_6;
                    }
                }
                found_5
            } {
                continue;
            }
            let [part_9, part_10] = unpack(
                world,
                &Val::tuple([
                    call(
                        world,
                        "hermes_cli.observability.shared_metrics_disabled:_on",
                        Args::new([before.clone()]),
                    )
                    .await?,
                    call(
                        world,
                        "hermes_cli.observability.shared_metrics_disabled:_on",
                        Args::new([after.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?;
            before = part_9;
            after = part_10;
            if !equal(world, &before, &after).await? {
                locals.give(Val::tuple([world.call(&world.look_up("hermes_cli.observability.shared_metrics_disabled:_SETTING_KINDS").await?, "get", Args::new([item(world, &world.call(&path, "split", Args::new([text("."), Val::Int(1)])).await?, &Val::Int(0)).await?, text("setting")])).await?, path.clone(), if world.is_true(&after).await? { text("re_enabled") } else { text("disabled") }])).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_disabled:_names`
fn names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let section = locals.take("section");
        let key = locals.take("key");
        let per_platform = locals.take("per_platform");
        let parse_config_string_list = world
            .look_up("agent.skill_utils:parse_config_string_list")
            .await?;
        let block_ = if world
            .is_instance(&config, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&config, "get", Args::new([section.clone()]))
                .await?
        } else {
            Val::None
        };
        if !(world
            .is_instance(&block_, &world.name("builtins:dict")?)
            .await?)
        {
            return call(world, "builtins:set", Args::default()).await;
        }
        let mut names = call(
            world,
            "builtins:set",
            Args::new([{
                let first_1 = world
                    .call(
                        &parse_config_string_list,
                        "__call__",
                        Args::new([world.call(&block_, "get", Args::new([key.clone()])).await?]),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::tuple([])
                }
            }]),
        )
        .await?;
        let platforms = if world.is_true(&per_platform).await? {
            world
                .call(&block_, "get", Args::new([per_platform.clone()]))
                .await?
        } else {
            Val::None
        };
        if world
            .is_instance(&platforms, &world.name("builtins:dict")?)
            .await?
        {
            let mut each_2 = Each::of(
                world,
                &world.call(&platforms, "values", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let value = thing_3;
                names = change(
                    world,
                    Op::Or,
                    &names,
                    &call(
                        world,
                        "builtins:set",
                        Args::new([{
                            let first_4 = world
                                .call(
                                    &parse_config_string_list,
                                    "__call__",
                                    Args::new([value.clone()]),
                                )
                                .await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                Val::tuple([])
                            }
                        }]),
                    )
                    .await?,
                )
                .await?;
            }
        }
        set(world, {
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &names).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let n = thing_7;
                all_5.push(call(world, "builtins:str", Args::new([n.clone()])).await?);
            }
            all_5
        })
        .await
    })
}

/// `hermes_cli.observability.shared_metrics_disabled:_plugin_kind`
fn plugin_kind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let safe = world
            .look_up("hermes_cli.observability.shared_metrics_catalog:_safe")
            .await?;
        let bundled_platform_names = world
            .look_up("hermes_cli.observability.shared_metrics_catalog:bundled_platform_names")
            .await?;
        let catalog_platform_names = world
            .look_up("hermes_cli.observability.shared_metrics_catalog:catalog_platform_names")
            .await?;
        let platforms = op(
            world,
            Op::Or,
            &world
                .call(
                    &safe,
                    "__call__",
                    Args::new([bundled_platform_names.clone()]),
                )
                .await?,
            &world
                .call(
                    &safe,
                    "__call__",
                    Args::new([catalog_platform_names.clone()]),
                )
                .await?,
        )
        .await?;
        Ok(
            if contains(
                world,
                &platforms,
                &item(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &world.call(&name, "strip", Args::default()).await?,
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                            "rsplit",
                            Args::new([text("/"), Val::Int(1)]),
                        )
                        .await?,
                    &Val::Int(-1),
                )
                .await?,
            )
            .await?
            {
                text("platform")
            } else {
                text("plugin")
            },
        )
    })
}

/// `hermes_cli.observability.shared_metrics_disabled:_list_transitions`
fn list_transitions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old_names = locals.take("old_names");
        let new_names = locals.take("new_names");
        let kind = locals.take("kind");
        let namer = locals.take("namer");
        let mut name = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([
                    op(world, Op::Sub, &new_names, &old_names).await?,
                    text("disabled"),
                ]),
                Val::tuple([
                    op(world, Op::Sub, &old_names, &new_names).await?,
                    text("re_enabled"),
                ]),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let names = part_3;
            let event = part_4;
            let mut each_5 = Each::of(
                world,
                &call(world, "builtins:sorted", Args::new([names.clone()])).await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                name = thing_6;
                locals
                    .give(Val::tuple([
                        if equal(world, &kind, &text("plugin")).await? {
                            call(
                                world,
                                "hermes_cli.observability.shared_metrics_disabled:_plugin_kind",
                                Args::new([name.clone()]),
                            )
                            .await?
                        } else {
                            kind.clone()
                        },
                        world
                            .call(&namer, "__call__", Args::new([name.clone()]))
                            .await?,
                        event.clone(),
                    ]))
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_disabled:_toolset_transitions`
fn toolset_transitions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old = locals.take("old");
        let new = locals.take("new");
        let scope = world.closure(
            "hermes_cli.observability.shared_metrics_disabled:_toolset_transitions.<locals>.scope",
            &[],
            toolset_transitions_scope,
            vec![Param {
                name: "config",
                kind: "",
                default: None,
            }],
            &[],
        );
        if equal(
            world,
            &world
                .call(&scope, "__call__", Args::new([old.clone()]))
                .await?,
            &world
                .call(&scope, "__call__", Args::new([new.clone()]))
                .await?,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let configurable_keys = world.look_up("tools.toolsets:_configurable_keys").await?;
        let get_platform_tools = world.look_up("tools.toolsets:_get_platform_tools").await?;
        let mut platforms = set(world, vec![text("cli")]).await?;
        let mut each_1 = Each::of(world, &Val::tuple([old.clone(), new.clone()])).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let config = thing_2;
            if world
                .is_instance(
                    &world
                        .call(&config, "get", Args::new([text("platform_toolsets")]))
                        .await?,
                    &world.name("builtins:dict")?,
                )
                .await?
            {
                platforms = change(
                    world,
                    Op::Or,
                    &platforms,
                    &set(world, {
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(
                            world,
                            &item(world, &config, &text("platform_toolsets")).await?,
                        )
                        .await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let p = thing_5;
                            all_3.push(call(world, "builtins:str", Args::new([p.clone()])).await?);
                        }
                        all_3
                    })
                    .await?,
                )
                .await?;
            }
        }
        let shipped = world
            .call(&configurable_keys, "__call__", Args::default())
            .await?;
        let mut toolset = Val::None;
        let mut each_6 = Each::of(
            world,
            &call(world, "builtins:sorted", Args::new([platforms.clone()])).await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let platform = thing_7;
            let default = op(
                world,
                Op::And,
                &world
                    .call(
                        &get_platform_tools,
                        "__call__",
                        Args::new([NewDict::default().done(), platform.clone()])
                            .with("include_default_mcp_servers", Val::Bool(false)),
                    )
                    .await?,
                &shipped,
            )
            .await?;
            let before = world
                .call(
                    &get_platform_tools,
                    "__call__",
                    Args::new([old.clone(), platform.clone()])
                        .with("include_default_mcp_servers", Val::Bool(false)),
                )
                .await?;
            let after = world
                .call(
                    &get_platform_tools,
                    "__call__",
                    Args::new([new.clone(), platform.clone()])
                        .with("include_default_mcp_servers", Val::Bool(false)),
                )
                .await?;
            let mut each_8 = Each::of(
                world,
                &call(world, "builtins:sorted", Args::new([default.clone()])).await?,
            )
            .await?;
            while let Some(thing_9) = each_8.next(world).await? {
                toolset = thing_9;
                if !equal(
                    world,
                    &Val::Bool(contains(world, &before, &toolset).await?),
                    &Val::Bool(contains(world, &after, &toolset).await?),
                )
                .await?
                {
                    locals
                        .give(Val::tuple([
                            text("toolset"),
                            toolset.clone(),
                            if contains(world, &after, &toolset).await? {
                                text("re_enabled")
                            } else {
                                text("disabled")
                            },
                        ]))
                        .await?;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_disabled:_toolset_transitions.<locals>.scope`
fn toolset_transitions_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let agent = if world
            .is_instance(
                &world
                    .call(&config, "get", Args::new([text("agent")]))
                    .await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            world
                .call(&config, "get", Args::new([text("agent")]))
                .await?
        } else {
            NewDict::default().done()
        };
        Ok(Val::tuple([
            world
                .call(&config, "get", Args::new([text("platform_toolsets")]))
                .await?,
            world
                .call(&agent, "get", Args::new([text("disabled_toolsets")]))
                .await?,
        ]))
    })
}

/// `hermes_cli.observability.shared_metrics_disabled:config_transitions`
fn config_transitions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut old = locals.take("old");
        let mut new = locals.take("new");
        old = if world
            .is_instance(&old, &world.name("builtins:dict")?)
            .await?
        {
            old.clone()
        } else {
            NewDict::default().done()
        };
        new = if world
            .is_instance(&new, &world.name("builtins:dict")?)
            .await?
        {
            new.clone()
        } else {
            NewDict::default().done()
        };
        let found = list(vec![]);
        let mut each_1 = Each::of(world, &Val::tuple([call(world, "hermes_cli.observability.shared_metrics_disabled:_setting_transitions", Args::new([old.clone(), new.clone()])).await?, call(world, "hermes_cli.observability.shared_metrics_disabled:_list_transitions", Args::new([call(world, "hermes_cli.observability.shared_metrics_disabled:_names", Args::new([old.clone(), text("skills"), text("disabled")]).with("per_platform", text("platform_disabled"))).await?, call(world, "hermes_cli.observability.shared_metrics_disabled:_names", Args::new([new.clone(), text("skills"), text("disabled")]).with("per_platform", text("platform_disabled"))).await?, text("skill"), world.look_up("hermes_cli.observability.shared_metrics_disabled:skill_metric_name").await?])).await?, call(world, "hermes_cli.observability.shared_metrics_disabled:_list_transitions", Args::new([call(world, "hermes_cli.observability.shared_metrics_disabled:_names", Args::new([old.clone(), text("plugins"), text("disabled")])).await?, call(world, "hermes_cli.observability.shared_metrics_disabled:_names", Args::new([new.clone(), text("plugins"), text("disabled")])).await?, text("plugin"), world.look_up("hermes_cli.observability.shared_metrics_disabled:plugin_metric_name").await?])).await?, call(world, "hermes_cli.observability.shared_metrics_disabled:_toolset_transitions", Args::new([old.clone(), new.clone()])).await?])).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let batch = thing_2;
            let mut done_3 = block(async {
                world
                    .call(
                        &found,
                        "extend",
                        Args::new([list({
                            let mut all_4 = Vec::new();
                            let mut each_5 = Each::of(world, &batch).await?;
                            while let Some(thing_6) = each_5.next(world).await? {
                                let t = thing_6;
                                if !(!contains(world, &found, &t).await?) {
                                    continue;
                                }
                                all_4.push(t.clone());
                            }
                            all_4
                        })]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_3 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async {
                        world
                            .call(
                                &world
                                    .look_up(
                                        "hermes_cli.observability.shared_metrics_disabled:logger",
                                    )
                                    .await?,
                                "debug",
                                Args::new([text("Feature-disabled transitions skipped")])
                                    .with("exc_info", error_7.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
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
        }
        Ok(found.clone())
    })
}

/// `hermes_cli.observability.shared_metrics_disabled:_emit`
fn emit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let transitions = locals.take("transitions");
        let surface = locals.take("surface");
        let record_process_mark = world
            .look_up("hermes_cli.observability.relay_shared_metrics:record_process_mark")
            .await?;
        let feature_disabled_mark = world
            .look_up("hermes_cli.observability.shared_metrics_contract:FEATURE_DISABLED_MARK")
            .await?;
        let mut each_1 = Each::of(world, &transitions).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5] = unpack(world, &thing_2).await?;
            let kind = part_3;
            let name = part_4;
            let event = part_5;
            world
                .call(
                    &record_process_mark,
                    "__call__",
                    Args::new([feature_disabled_mark.clone(), {
                        let new_6 = NewDict::default();
                        new_6.put(text("event"), event.clone());
                        new_6.put(text("kind"), kind.clone());
                        new_6.put(text("name"), name.clone());
                        new_6.put(text("surface"), surface.clone());
                        new_6.done()
                    }]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_disabled:hermes_applied_write`
fn hermes_applied_write(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = world
            .call(
                &world
                    .look_up("hermes_cli.observability.shared_metrics_disabled:_hermes_write")
                    .await?,
                "set",
                Args::new([Val::Bool(true)]),
            )
            .await?;
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            world
                .call(
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_disabled:_hermes_write")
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

/// `hermes_cli.observability.shared_metrics_disabled:_record`
fn record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old = locals.take("old");
        let new = locals.take("new");
        let surface = locals.take("surface");
        let home = locals.take("home");
        let reset_hermes_home_override = world
            .look_up("hermes_constants:reset_hermes_home_override")
            .await?;
        let set_hermes_home_override = world
            .look_up("hermes_constants:set_hermes_home_override")
            .await?;
        let token = world
            .call(
                &set_hermes_home_override,
                "__call__",
                Args::new([home.clone()]),
            )
            .await?;
        let mut done_1 = block(async {
            call(
                world,
                "hermes_cli.observability.shared_metrics_disabled:_emit",
                Args::new([
                    call(
                        world,
                        "hermes_cli.observability.shared_metrics_disabled:config_transitions",
                        Args::new([old.clone(), new.clone()]),
                    )
                    .await?,
                    surface.clone(),
                ]),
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
                                .look_up("hermes_cli.observability.shared_metrics_disabled:logger")
                                .await?,
                            "debug",
                            Args::new([text("Feature-disabled not recorded")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        let end_3 = block(async {
            world
                .call(
                    &reset_hermes_home_override,
                    "__call__",
                    Args::new([token.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_3 {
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

/// `hermes_cli.observability.shared_metrics_disabled:record_config_saved`
fn record_config_saved(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old_raw = locals.take("old_raw");
        let new_config = locals.take("new_config");
        if (world.look_up("hermes_cli.observability.shared_metrics_disabled:_process_surface").await?.is_none()) || world.is_true(&world.call(&world.look_up("hermes_cli.observability.shared_metrics_disabled:_hermes_write").await?, "get", Args::default()).await?).await? {
return Ok(Val::None);
}
        let mut done_1 = block(async {
            let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
            let enabled = world
                .look_up("hermes_cli.observability.relay_shared_metrics:enabled")
                .await?;
            let mut surface = Val::None;
            if !(world
                .is_true(&world.call(&enabled, "__call__", Args::default()).await?)
                .await?)
                || ({
                    surface = call(
                        world,
                        "hermes_cli.observability.shared_metrics_disabled:current_surface",
                        Args::default(),
                    )
                    .await?;
                    surface.clone()
                }
                .is_none())
            {
                return Ok(Flow::Return(Val::None));
            }
            world
                .call(
                    &call(
                        world,
                        "threading:Thread",
                        Args::default()
                            .with(
                                "target",
                                world
                                    .look_up(
                                        "hermes_cli.observability.shared_metrics_disabled:_record",
                                    )
                                    .await?,
                            )
                            .with(
                                "args",
                                Val::tuple([
                                    call(world, "copy:deepcopy", Args::new([old_raw.clone()]))
                                        .await?,
                                    call(world, "copy:deepcopy", Args::new([new_config.clone()]))
                                        .await?,
                                    surface.clone(),
                                    call(
                                        world,
                                        "builtins:str",
                                        Args::new([world
                                            .call(&get_hermes_home, "__call__", Args::default())
                                            .await?]),
                                    )
                                    .await?,
                                ]),
                            )
                            .with("name", text("hermes-feature-disabled")),
                    )
                    .await?,
                    "start",
                    Args::default(),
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
                                .look_up("hermes_cli.observability.shared_metrics_disabled:logger")
                                .await?,
                            "debug",
                            Args::new([text("Feature-disabled not recorded")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_disabled:snapshot_before_write`
fn snapshot_before_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        if (world.look_up("hermes_cli.observability.shared_metrics_disabled:_process_surface").await?.is_none()) || world.is_true(&world.call(&world.look_up("hermes_cli.observability.shared_metrics_disabled:_hermes_write").await?, "get", Args::default()).await?).await? {
return Ok(Val::None);
}
        let mut done_1 = block(async {
            let enabled = world
                .look_up("hermes_cli.observability.relay_shared_metrics:enabled")
                .await?;
            if !(world
                .is_true(&world.call(&enabled, "__call__", Args::default()).await?)
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let read_user_config_raw = world
                .look_up("hermes_cli.config:read_user_config_raw")
                .await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &read_user_config_raw,
                        "__call__",
                        Args::new([config_path.clone()]),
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
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_disabled:logger")
                                .await?,
                            "debug",
                            Args::new([text("Config snapshot for feature-disabled skipped")])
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
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_disabled:recording_raw_config_write`
fn recording_raw_config_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        let user_config = locals.take("user_config");
        let write = locals.take("write");
        let before = call(
            world,
            "hermes_cli.observability.shared_metrics_disabled:snapshot_before_write",
            Args::new([config_path.clone()]),
        )
        .await?;
        world
            .call(
                &write,
                "__call__",
                Args::new([config_path.clone(), user_config.clone()]),
            )
            .await?;
        if !before.is_none() {
            call(
                world,
                "hermes_cli.observability.shared_metrics_disabled:record_config_saved",
                Args::new([before.clone(), user_config.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_disabled:record_skill_removed`
fn record_skill_removed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        if world
            .look_up("hermes_cli.observability.shared_metrics_disabled:_process_surface")
            .await?
            .is_none()
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let enabled = world
                .look_up("hermes_cli.observability.relay_shared_metrics:enabled")
                .await?;
            let mut surface = Val::None;
            if !(world
                .is_true(&world.call(&enabled, "__call__", Args::default()).await?)
                .await?)
                || ({
                    surface = call(
                        world,
                        "hermes_cli.observability.shared_metrics_disabled:current_surface",
                        Args::default(),
                    )
                    .await?;
                    surface.clone()
                }
                .is_none())
            {
                return Ok(Flow::Return(Val::None));
            }
            let mut metric_name = Val::None;
            if !equal(
                world,
                &{
                    metric_name = call(
                        world,
                        "hermes_cli.observability.shared_metrics_disabled:skill_metric_name",
                        Args::new([name.clone()]),
                    )
                    .await?;
                    metric_name.clone()
                },
                &world
                    .look_up("hermes_cli.observability.shared_metrics_disabled:CUSTOM")
                    .await?,
            )
            .await?
            {
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_disabled:_emit",
                    Args::new([
                        list(vec![Val::tuple([
                            text("skill"),
                            metric_name.clone(),
                            text("disabled"),
                        ])]),
                        surface.clone(),
                    ]),
                )
                .await?;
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
                                .look_up("hermes_cli.observability.shared_metrics_disabled:logger")
                                .await?,
                            "debug",
                            Args::new([text("Skill removal not recorded")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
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
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.observability.shared_metrics_disabled:set_process_surface",
        set_process_surface
    ),
    code!(
        "hermes_cli.observability.shared_metrics_disabled:current_surface",
        current_surface
    ),
    code!(
        "hermes_cli.observability.shared_metrics_disabled:_bundled_plugin_names",
        bundled_plugin_names
    ),
    code!(
        "hermes_cli.observability.shared_metrics_disabled:plugin_metric_name",
        plugin_metric_name
    ),
    code!(
        "hermes_cli.observability.shared_metrics_disabled:skill_metric_name",
        skill_metric_name
    ),
    code!(
        "hermes_cli.observability.shared_metrics_disabled:default_on_settings",
        default_on_settings
    ),
    code!("hermes_cli.observability.shared_metrics_disabled:_get", get),
    code!("hermes_cli.observability.shared_metrics_disabled:_on", on),
    code!(
        "hermes_cli.observability.shared_metrics_disabled:_setting_transitions",
        setting_transitions
    ),
    code!(
        "hermes_cli.observability.shared_metrics_disabled:_names",
        names
    ),
    code!(
        "hermes_cli.observability.shared_metrics_disabled:_plugin_kind",
        plugin_kind
    ),
    code!(
        "hermes_cli.observability.shared_metrics_disabled:_list_transitions",
        list_transitions
    ),
    code!(
        "hermes_cli.observability.shared_metrics_disabled:_toolset_transitions",
        toolset_transitions
    ),
    code!(
        "hermes_cli.observability.shared_metrics_disabled:config_transitions",
        config_transitions
    ),
    code!(
        "hermes_cli.observability.shared_metrics_disabled:_emit",
        emit
    ),
    code!(
        "hermes_cli.observability.shared_metrics_disabled:hermes_applied_write",
        hermes_applied_write
    ),
    code!(
        "hermes_cli.observability.shared_metrics_disabled:_record",
        record
    ),
    code!(
        "hermes_cli.observability.shared_metrics_disabled:record_config_saved",
        record_config_saved
    ),
    code!(
        "hermes_cli.observability.shared_metrics_disabled:snapshot_before_write",
        snapshot_before_write
    ),
    code!(
        "hermes_cli.observability.shared_metrics_disabled:recording_raw_config_write",
        recording_raw_config_write
    ),
    code!(
        "hermes_cli.observability.shared_metrics_disabled:record_skill_removed",
        record_skill_removed
    ),
];
