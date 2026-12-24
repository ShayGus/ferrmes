//! `hermes_cli.left_core_migration.homes` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.left_core_migration.homes:_host_isolated`
fn host_isolated(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let config_loader = world.look_up("gateway.config_loader").await?;
        let isolation_host = world
            .look_up("hermes_cli.plugin_isolation:ISOLATION_HOST")
            .await?;
        let isolation_mode = world
            .look_up("hermes_cli.plugin_isolation:isolation_mode")
            .await?;
        let mut config = Val::None;
        let mut done_1 = block(async {
            config = world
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
                                .look_up("hermes_cli.left_core_migration.homes:logger")
                                .await?,
                            "debug",
                            Args::new([text("left-core: unreadable config for %s"), home.clone()])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    let apply_managed_overlay = world
                        .look_up("hermes_cli.managed_scope:apply_managed_overlay")
                        .await?;
                    config = world
                        .call(
                            &apply_managed_overlay,
                            "__call__",
                            Args::new([NewDict::default().done()]),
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
        Ok(Val::Bool(
            equal(
                world,
                &world
                    .call(&isolation_mode, "__call__", Args::new([config.clone()]))
                    .await?,
                &isolation_host,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.left_core_migration.homes:_isolation_remedy`
fn isolation_remedy(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let is_key_managed = world
            .look_up("hermes_cli.managed_scope:is_key_managed")
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &is_key_managed,
                        "__call__",
                        Args::new([text("plugins.isolation")]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(text(
                "your administrator pins plugins.isolation: host (managed config), so ask them to allow in_process",
            ));
        }
        Ok(text("set plugins.isolation: in_process to keep it"))
    })
}

/// `hermes_cli.left_core_migration.homes:_isolation_notice`
fn isolation_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lost = locals.shared("lost");
        let notice = world.closure(
            "hermes_cli.left_core_migration.homes:_isolation_notice.<locals>.notice",
            &[],
            isolation_notice_notice,
            vec![
                Param {
                    name: "home",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "process_env",
                    kind: "=",
                    default: Some(Val::Bool(false)),
                },
            ],
            &[("lost", &lost)],
        );
        Ok(notice.clone())
    })
}

/// `hermes_cli.left_core_migration.homes:_isolation_notice.<locals>.notice`
fn isolation_notice_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let lost = locals.shared("lost");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.left_core_migration.homes:_host_isolated",
                    Args::new([home.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(text(""));
        }
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("This profile runs with plugins.isolation: host, where ");
            shown_1 += &shown(world, &lost.get(), ' ', "").await?;
            shown_1.push_str("; ");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.left_core_migration.homes:_isolation_remedy",
                    Args::default(),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(".");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.left_core_migration.homes:_read_config`
fn read_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let read_config_doc = world
            .look_up("hermes_cli.config_backend:read_config_doc")
            .await?;
        let mut data = Val::None;
        let mut done_1 = block(async {
            data = world
                .call(
                    &read_config_doc,
                    "__call__",
                    Args::new([op(world, Op::Div, &home, &text("config.yaml")).await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(NewDict::default().done()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(
            if world
                .is_instance(&data, &world.name("builtins:dict")?)
                .await?
            {
                data.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `hermes_cli.left_core_migration.homes:_layered_config`
fn layered_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let config_loader = world.look_up("gateway.config_loader").await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &config_loader,
                        "read_yaml_layers",
                        Args::new([home.clone()]),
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
                                .look_up("hermes_cli.left_core_migration.homes:logger")
                                .await?,
                            "debug",
                            Args::new([text("left-core: unreadable config for %s"), home.clone()])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(NewDict::default().done()));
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

/// `hermes_cli.left_core_migration.homes:_merged_platform_block`
fn merged_platform_block(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let name = locals.take("name");
        let config_loader = world.look_up("gateway.config_loader").await?;
        world
            .call(
                &world
                    .call(
                        &config_loader,
                        "platform_blocks",
                        Args::new([home.clone()]).with(
                            "also",
                            call(
                                world,
                                "builtins:frozenset",
                                Args::new([set(world, vec![name.clone()]).await?]),
                            )
                            .await?,
                        ),
                    )
                    .await?,
                "get",
                Args::new([name.clone()]),
            )
            .await
    })
}

/// `hermes_cli.left_core_migration.homes:platform_configured_on`
fn platform_configured_on(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let name = locals.take("name");
        call(
            world,
            "hermes_cli.left_core_migration.homes:_block_on",
            Args::new([call(
                world,
                "hermes_cli.left_core_migration.homes:_merged_platform_block",
                Args::new([home.clone(), name.clone()]),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.left_core_migration.homes:_block_on`
fn block_on(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let block_ = locals.take("block");
        if block_.is_none() {
            return Ok(Val::Bool(false));
        }
        let platform = call(
            world,
            "hermes_cli.left_core_migration.homes:_platform_config",
            Args::new([block_.clone()]),
        )
        .await?;
        Ok({
            let first_3 = world.get(&platform, "enabled").await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                {
                    let first_2 = Val::Bool(!contains(world, &block_, &text("enabled")).await?);
                    if world.is_true(&first_2).await? {
                        call(
                            world,
                            "builtins:bool",
                            Args::new([world
                                .call(
                                    &call(
                                        world,
                                        "builtins:str",
                                        Args::new([{
                                            let first_1 = world.get(&platform, "token").await?;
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
                                .await?]),
                        )
                        .await?
                    } else {
                        first_2
                    }
                }
            }
        })
    })
}

/// `hermes_cli.left_core_migration.homes:_platform_config`
fn platform_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let block_ = locals.take("block");
        let platformconfig = world.look_up("gateway.config:PlatformConfig").await?;
        world
            .call(
                &platformconfig,
                "from_dict",
                Args::new([{
                    let new_1 = NewDict::default();
                    new_1.all(&block_, world).await?;
                    new_1.put(text("home_channel"), Val::None);
                    new_1.done()
                }]),
            )
            .await
    })
}

/// `hermes_cli.left_core_migration.homes:_toolset_listed`
fn toolset_listed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let names = locals.take("names");
        let own_platform = locals.take("own_platform");
        let rows = world
            .call(&config, "get", Args::new([text("platform_toolsets")]))
            .await?;
        let parse_platform_toolsets_value = world
            .look_up("hermes_cli.toolset_validation:parse_platform_toolsets_value")
            .await?;
        let selections = if world
            .is_instance(&rows, &world.name("builtins:dict")?)
            .await?
        {
            list({
                let mut all_1 = Vec::new();
                let mut each_2 =
                    Each::of(world, &world.call(&rows, "items", Args::default()).await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let platform = part_4;
                    let sel = part_5;
                    if !(!equal(world, &platform, &own_platform).await?) {
                        continue;
                    }
                    all_1.push(
                        world
                            .call(
                                &parse_platform_toolsets_value,
                                "__call__",
                                Args::new([sel.clone()]),
                            )
                            .await?,
                    );
                }
                all_1
            })
        } else {
            list(vec![])
        };
        world
            .call(
                &selections,
                "append",
                Args::new([world
                    .call(&config, "get", Args::new([text("toolsets")]))
                    .await?]),
            )
            .await?;
        Ok(Val::Bool({
            let mut found_6 = false;
            let mut each_8 = Each::of(world, &selections).await?;
            'search_7: while let Some(thing_9) = each_8.next(world).await? {
                let sel = thing_9;
                if world
                    .is_instance(&sel, &world.name("builtins:list")?)
                    .await?
                    && {
                        let mut found_10 = false;
                        let mut each_12 = Each::of(world, &sel).await?;
                        'search_11: while let Some(thing_13) = each_12.next(world).await? {
                            let item_ = thing_13;
                            if contains(
                                world,
                                &names,
                                &call(world, "builtins:str", Args::new([item_.clone()])).await?,
                            )
                            .await?
                            {
                                found_10 = true;
                                break 'search_11;
                            }
                        }
                        found_10
                    }
                {
                    found_6 = true;
                    break 'search_7;
                }
            }
            found_6
        }))
    })
}

/// `hermes_cli.left_core_migration.homes:_auth_store`
fn auth_store(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let read_json_or_empty = world.look_up("utils:read_json_or_empty").await?;
        world
            .call(
                &read_json_or_empty,
                "__call__",
                Args::new([op(world, Op::Div, &home, &text("auth.json")).await?]),
            )
            .await
    })
}

/// `hermes_cli.left_core_migration.homes:_plugins_listed`
fn plugins_listed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let mut identity = locals.take("identity");
        let plugin_listed = world
            .look_up("hermes_cli.plugin_identity:plugin_listed")
            .await?;
        let config_loader = world.look_up("gateway.config_loader").await?;
        let mut plugins = Val::None;
        let mut done_1 = block(async {
            plugins = world
                .call(
                    &world
                        .call(
                            &config_loader,
                            "read_yaml_layers",
                            Args::new([home.clone()]),
                        )
                        .await?,
                    "get",
                    Args::new([text("plugins")]),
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
                                .look_up("hermes_cli.left_core_migration.homes:logger")
                                .await?,
                            "debug",
                            Args::new([text("left-core: unreadable config for %s"), home.clone()])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::tuple([
                        Val::Bool(false),
                        Val::Bool(false),
                    ])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        plugins = if world
            .is_instance(&plugins, &world.name("builtins:dict")?)
            .await?
        {
            plugins.clone()
        } else {
            NewDict::default().done()
        };
        identity = call(world, "builtins:frozenset", Args::new([identity.clone()])).await?;
        Ok(Val::tuple([
            world
                .call(
                    &plugin_listed,
                    "__call__",
                    Args::new([
                        identity.clone(),
                        world
                            .call(&plugins, "get", Args::new([text("enabled")]))
                            .await?,
                    ]),
                )
                .await?,
            world
                .call(
                    &plugin_listed,
                    "__call__",
                    Args::new([
                        identity.clone(),
                        world
                            .call(&plugins, "get", Args::new([text("disabled")]))
                            .await?,
                    ]),
                )
                .await?,
        ]))
    })
}

/// `hermes_cli.left_core_migration.homes:_plugin_lists`
fn plugin_lists(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let plugin = locals.take("plugin");
        let also = locals.take("also");
        let plugin_identity = world
            .look_up("hermes_cli.plugin_identity:plugin_identity")
            .await?;
        call(
            world,
            "hermes_cli.left_core_migration.homes:_plugins_listed",
            Args::new([
                home.clone(),
                op(
                    world,
                    Op::Or,
                    &world
                        .call(&plugin_identity, "__call__", Args::new([plugin.clone()]))
                        .await?,
                    &call(world, "builtins:set", Args::new([also.clone()])).await?,
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.left_core_migration.homes:_tree_lists`
fn tree_lists(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let plugin = locals.take("plugin");
        let tree_identity = world
            .look_up("hermes_cli.plugin_identity:tree_identity")
            .await?;
        call(
            world,
            "hermes_cli.left_core_migration.homes:_plugins_listed",
            Args::new([
                home.clone(),
                world
                    .call(
                        &tree_identity,
                        "__call__",
                        Args::new([
                            op(world, Op::Div, &home, &text("plugins")).await?,
                            op(
                                world,
                                Op::Div,
                                &op(world, Op::Div, &home, &text("plugins")).await?,
                                &plugin,
                            )
                            .await?,
                        ])
                        .with("default", plugin.clone()),
                    )
                    .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.left_core_migration.homes:_bundled_plugin_selected`
fn bundled_plugin_selected(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let plugin = locals.take("plugin");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.left_core_migration.homes:_plugin_lists",
                Args::new([home.clone(), plugin.clone()]),
            )
            .await?,
        )
        .await?;
        let enabled = part_1;
        let disabled = part_2;
        Ok({
            let first_3 = enabled.clone();
            if world.is_true(&first_3).await? {
                Val::Bool(!world.is_true(&disabled).await?)
            } else {
                first_3
            }
        })
    })
}

/// `hermes_cli.left_core_migration.homes:_home_env`
fn home_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let name = locals.take("name");
        let process_env = locals.take("process_env");
        let current_secret_scope = world
            .look_up("agent.secret_scope:current_secret_scope")
            .await?;
        let current_secret_scope_home = world
            .look_up("agent.secret_scope:current_secret_scope_home")
            .await?;
        let resolve_home_dotenv = world
            .look_up("hermes_cli.env_loader:resolve_home_dotenv")
            .await?;
        let get_routing_process_hermes_home = world
            .look_up("hermes_constants:get_routing_process_hermes_home")
            .await?;
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        let mut value = world
            .call(
                &world
                    .call(
                        &world
                            .call(&resolve_home_dotenv, "__call__", Args::new([home.clone()]))
                            .await?,
                        "get",
                        Args::new([name.clone(), text("")]),
                    )
                    .await?,
                "strip",
                Args::default(),
            )
            .await?;
        let scope_home = world
            .call(&current_secret_scope_home, "__call__", Args::default())
            .await?;
        if !world.is_true(&value).await?
            && world.is_true(&scope_home).await?
            && (equal(
                world,
                &world
                    .call(
                        &hermes_home_key,
                        "__call__",
                        Args::new([scope_home.clone()]),
                    )
                    .await?,
                &world
                    .call(&hermes_home_key, "__call__", Args::new([home.clone()]))
                    .await?,
            )
            .await?)
        {
            value = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_1 = world
                                .call(
                                    &{
                                        let first_2 = world
                                            .call(
                                                &current_secret_scope,
                                                "__call__",
                                                Args::default(),
                                            )
                                            .await?;
                                        if world.is_true(&first_2).await? {
                                            first_2
                                        } else {
                                            NewDict::default().done()
                                        }
                                    },
                                    "get",
                                    Args::new([name.clone()]),
                                )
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
        }
        if !world.is_true(&value).await?
            && world.is_true(&process_env).await?
            && (equal(
                world,
                &world
                    .call(&hermes_home_key, "__call__", Args::new([home.clone()]))
                    .await?,
                &world
                    .call(
                        &hermes_home_key,
                        "__call__",
                        Args::new([world
                            .call(
                                &get_routing_process_hermes_home,
                                "__call__",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?,
            )
            .await?)
        {
            value = world
                .call(
                    &call(world, "os:environ.get", Args::new([name.clone(), text("")])).await?,
                    "strip",
                    Args::default(),
                )
                .await?;
        }
        Ok(value.clone())
    })
}

/// `hermes_cli.left_core_migration.homes:plugin_present`
fn plugin_present(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plugin = locals.take("plugin");
        let home = locals.take("home");
        world
            .call(
                &op(
                    world,
                    Op::Div,
                    &op(world, Op::Div, &home, &text("plugins")).await?,
                    &plugin,
                )
                .await?,
                "is_dir",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.left_core_migration.homes:_placed`
fn placed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let plugin = locals.take("plugin");
        op(
            world,
            Op::Div,
            &op(world, Op::Div, &home, &text("cache")).await?,
            &{
                let mut shown_1 = String::new();
                shown_1.push_str("left-core.placed-");
                shown_1 += &shown(world, &plugin, ' ', "").await?;
                Val::from(shown_1)
            },
        )
        .await
    })
}

/// `hermes_cli.left_core_migration.homes:_placed_copy_removed`
fn placed_copy_removed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let plugin = locals.take("plugin");
        let placed_marker = world
            .look_up("hermes_cli.default_plugins:placed_marker")
            .await?;
        Ok({
            let first_2 = Val::Bool(
                !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.left_core_migration.homes:plugin_present",
                            Args::new([plugin.clone(), home.clone()]),
                        )
                        .await?,
                    )
                    .await?),
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 = world
                        .call(
                            &call(
                                world,
                                "hermes_cli.left_core_migration.homes:_placed",
                                Args::new([home.clone(), plugin.clone()]),
                            )
                            .await?,
                            "exists",
                            Args::default(),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world
                            .call(
                                &world
                                    .call(
                                        &placed_marker,
                                        "__call__",
                                        Args::new([home.clone(), plugin.clone()]),
                                    )
                                    .await?,
                                "exists",
                                Args::default(),
                            )
                            .await?
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `hermes_cli.left_core_migration.homes:_installing`
fn installing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let plugin = locals.take("plugin");
        op(
            world,
            Op::Div,
            &op(world, Op::Div, &home, &text("cache")).await?,
            &{
                let mut shown_1 = String::new();
                shown_1.push_str("left-core.installing-");
                shown_1 += &shown(world, &plugin, ' ', "").await?;
                Val::from(shown_1)
            },
        )
        .await
    })
}

/// `hermes_cli.left_core_migration.homes:left_core_unfinished`
fn left_core_unfinished(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let plugin = locals.take("plugin");
        Ok({
            let first_1 = world
                .call(
                    &call(
                        world,
                        "hermes_cli.left_core_migration.homes:_placed",
                        Args::new([home.clone(), plugin.clone()]),
                    )
                    .await?,
                    "exists",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &call(
                            world,
                            "hermes_cli.left_core_migration.homes:_installing",
                            Args::new([home.clone(), plugin.clone()]),
                        )
                        .await?,
                        "exists",
                        Args::default(),
                    )
                    .await?
            }
        })
    })
}

/// `hermes_cli.left_core_migration.homes:_installed_for_good`
fn installed_for_good(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let plugin = locals.take("plugin");
        let left_unfinished = world
            .look_up("hermes_cli.default_plugins:left_unfinished")
            .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.left_core_migration.homes:plugin_present",
                    Args::new([plugin.clone(), home.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let owed = {
            let first_1 = call(
                world,
                "hermes_cli.left_core_migration.homes:left_core_unfinished",
                Args::new([home.clone(), plugin.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &left_unfinished,
                        "__call__",
                        Args::new([home.clone(), plugin.clone()]),
                    )
                    .await?
            }
        };
        Ok({
            let first_2 = Val::Bool(!world.is_true(&owed).await?);
            if world.is_true(&first_2).await? {
                first_2
            } else {
                call(
                    world,
                    "builtins:any",
                    Args::new([call(
                        world,
                        "hermes_cli.left_core_migration.homes:_tree_lists",
                        Args::new([home.clone(), plugin.clone()]),
                    )
                    .await?]),
                )
                .await?
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.left_core_migration.homes:_host_isolated",
        host_isolated
    ),
    code!(
        "hermes_cli.left_core_migration.homes:_isolation_remedy",
        isolation_remedy
    ),
    code!(
        "hermes_cli.left_core_migration.homes:_isolation_notice",
        isolation_notice
    ),
    code!(
        "hermes_cli.left_core_migration.homes:_read_config",
        read_config
    ),
    code!(
        "hermes_cli.left_core_migration.homes:_layered_config",
        layered_config
    ),
    code!(
        "hermes_cli.left_core_migration.homes:_merged_platform_block",
        merged_platform_block
    ),
    code!(
        "hermes_cli.left_core_migration.homes:platform_configured_on",
        platform_configured_on
    ),
    code!("hermes_cli.left_core_migration.homes:_block_on", block_on),
    code!(
        "hermes_cli.left_core_migration.homes:_platform_config",
        platform_config
    ),
    code!(
        "hermes_cli.left_core_migration.homes:_toolset_listed",
        toolset_listed
    ),
    code!(
        "hermes_cli.left_core_migration.homes:_auth_store",
        auth_store
    ),
    code!(
        "hermes_cli.left_core_migration.homes:_plugins_listed",
        plugins_listed
    ),
    code!(
        "hermes_cli.left_core_migration.homes:_plugin_lists",
        plugin_lists
    ),
    code!(
        "hermes_cli.left_core_migration.homes:_tree_lists",
        tree_lists
    ),
    code!(
        "hermes_cli.left_core_migration.homes:_bundled_plugin_selected",
        bundled_plugin_selected
    ),
    code!("hermes_cli.left_core_migration.homes:_home_env", home_env),
    code!(
        "hermes_cli.left_core_migration.homes:plugin_present",
        plugin_present
    ),
    code!("hermes_cli.left_core_migration.homes:_placed", placed),
    code!(
        "hermes_cli.left_core_migration.homes:_placed_copy_removed",
        placed_copy_removed
    ),
    code!(
        "hermes_cli.left_core_migration.homes:_installing",
        installing
    ),
    code!(
        "hermes_cli.left_core_migration.homes:left_core_unfinished",
        left_core_unfinished
    ),
    code!(
        "hermes_cli.left_core_migration.homes:_installed_for_good",
        installed_for_good
    ),
];
