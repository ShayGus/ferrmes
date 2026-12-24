//! `hermes_cli.agent_plugins` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.agent_plugins:liveness_for`
fn liveness_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let server_name = locals.take("server_name");
        let value = world
            .call(
                &world.look_up("hermes_cli.agent_plugins:_LIVENESS").await?,
                "get",
                Args::new([server_name.clone()]),
            )
            .await?;
        Ok(if !value.is_none() {
            call(world, "builtins:dict", Args::new([value.clone()])).await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.agent_plugins:_set_liveness`
fn set_liveness(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let server_name = locals.take("server_name");
        let value = locals.take("value");
        if value.is_none() {
            world
                .call(
                    &world.look_up("hermes_cli.agent_plugins:_LIVENESS").await?,
                    "pop",
                    Args::new([server_name.clone(), Val::None]),
                )
                .await?;
        } else if world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?
        {
            let new_1 = call(world, "builtins:dict", Args::new([value.clone()])).await?;
            put_item(
                world,
                &world.look_up("hermes_cli.agent_plugins:_LIVENESS").await?,
                &server_name,
                new_1,
            )
            .await?;
        } else {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.agent_plugins:AgentPluginError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("server '");
                        shown_2 += &shown(world, &server_name, ' ', "").await?;
                        shown_2.push_str("' liveness must be an object");
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.agent_plugins:_clear_liveness`
fn clear_liveness(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let server_name = locals.take("server_name");
        world
            .call(
                &world.look_up("hermes_cli.agent_plugins:_LIVENESS").await?,
                "pop",
                Args::new([server_name.clone(), Val::None]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.agent_plugins:_server_declarations`
fn server_declarations(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let manifest = locals.take("manifest");
        let mcp_servers = locals.take("mcp_servers");
        let diagnostics = locals.take("diagnostics");
        let namespace = world
            .call(
                &world
                    .call(
                        &manifest,
                        "get",
                        Args::new([text("extensions"), NewDict::default().done()]),
                    )
                    .await?,
                "get",
                Args::new([
                    world
                        .look_up("hermes_cli.agent_plugins:_HERMES_EXTENSION")
                        .await?,
                    NewDict::default().done(),
                ]),
            )
            .await?;
        let raw_servers = world
            .call(
                &namespace,
                "get",
                Args::new([text("servers"), NewDict::default().done()]),
            )
            .await?;
        if !(world
            .is_instance(&raw_servers, &world.name("builtins:dict")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.agent_plugins:AgentPluginError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("extension '");
                        shown_1 += &shown(
                            world,
                            &world
                                .look_up("hermes_cli.agent_plugins:_HERMES_EXTENSION")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str("'.servers must be an object");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let declarations = NewDict::default().done();
        let mut declaration = Val::None;
        let mut exc = Val::None;
        let mut each_2 = Each::of(
            world,
            &world.call(&raw_servers, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let name = part_4;
            let mut raw = part_5;
            if !contains(world, &mcp_servers, &name).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.agent_plugins:AgentPluginError",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6.push_str("server declaration '");
                            shown_6 += &shown(world, &name, ' ', "").await?;
                            shown_6.push_str("' has no matching mcp.json server");
                            Val::from(shown_6)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            if !(world
                .is_instance(&raw, &world.name("builtins:dict")?)
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.agent_plugins:AgentPluginError",
                        Args::new([{
                            let mut shown_7 = String::new();
                            shown_7.push_str("server declaration '");
                            shown_7 += &shown(world, &name, ' ', "").await?;
                            shown_7.push_str("' must be an object");
                            Val::from(shown_7)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            let unknown = op(
                world,
                Op::Sub,
                &call(world, "builtins:set", Args::new([raw.clone()])).await?,
                &world
                    .look_up("hermes_cli.agent_plugins:_SERVER_DECLARATION_KEYS")
                    .await?,
            )
            .await?;
            if world.is_true(&unknown).await? {
                if !diagnostics.is_none() {
                    world
                        .call(
                            &diagnostics,
                            "append",
                            Args::new([call(
                                world,
                                "hermes_cli.agent_plugins:AgentPluginDiagnostic",
                                Args::new([
                                    {
                                        let mut shown_8 = String::new();
                                        shown_8.push_str("server:");
                                        shown_8 += &shown(world, &name, ' ', "").await?;
                                        Val::from(shown_8)
                                    },
                                    {
                                        let mut shown_9 = String::new();
                                        shown_9.push_str("ignored unknown keys ");
                                        shown_9 += &shown(
                                            world,
                                            &call(
                                                world,
                                                "builtins:sorted",
                                                Args::new([unknown.clone()]),
                                            )
                                            .await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        shown_9.push_str(" (needs a newer Hermes)");
                                        Val::from(shown_9)
                                    },
                                ]),
                            )
                            .await?]),
                        )
                        .await?;
                }
                raw = {
                    let new_10 = NewDict::default();
                    let mut each_11 =
                        Each::of(world, &world.call(&raw, "items", Args::default()).await?).await?;
                    while let Some(thing_12) = each_11.next(world).await? {
                        let [part_13, part_14] = unpack(world, &thing_12).await?;
                        let key = part_13;
                        let value = part_14;
                        if !(!contains(world, &unknown, &key).await?) {
                            continue;
                        }
                        new_10.put(key.clone(), value.clone());
                    }
                    new_10.done()
                };
                if !world.is_true(&raw).await? {
                    continue;
                }
            }
            if (contains(world, &raw, &text("liveness")).await?)
                && (!contains(world, &raw, &text("app")).await?)
                && (!contains(world, &raw, &text("requires")).await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.agent_plugins:AgentPluginError",
                        Args::new([{
                            let mut shown_15 = String::new();
                            shown_15.push_str("server declaration '");
                            shown_15 += &shown(world, &name, ' ', "").await?;
                            shown_15.push_str("' has liveness without app or requires");
                            Val::from(shown_15)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            if world.is_true(&raw).await?
                && (ordered(
                    world,
                    &call(world, "builtins:set", Args::new([raw.clone()])).await?,
                    &world
                        .look_up("hermes_cli.agent_plugins:_SERVER_POLICY_KEYS")
                        .await?,
                    std::cmp::Ordering::is_le,
                )
                .await?)
            {
                continue;
            }
            let mut done_16 = block(async {
                declaration = call(
                    world,
                    "hermes_cli.agent_plugins:parse_declaration",
                    Args::new([
                        name.clone(),
                        world.call(&raw, "get", Args::new([text("app")])).await?,
                        world
                            .call(&raw, "get", Args::new([text("requires")]))
                            .await?,
                    ])
                    .with("where", {
                        let mut shown_17 = String::new();
                        shown_17.push_str("plugin.json extension server ");
                        shown_17 += &shown(world, &name, 'r', "").await?;
                        Val::from(shown_17)
                    }),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_18) = &done_16 {
                let error_18 = error_18.clone();
                if takes(world, &error_18, &world.name("builtins:ValueError")?).await? {
                    exc = Val::from(error_18.clone());
                    done_16 = block(async {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "hermes_cli.agent_plugins:AgentPluginError",
                                Args::new([
                                    call(world, "builtins:str", Args::new([exc.clone()])).await?
                                ]),
                            )
                            .await?,
                            &exc,
                        )
                        .await);
                    })
                    .await;
                }
            }
            match done_16? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            let liveness = world
                .call(&raw, "get", Args::new([text("liveness")]))
                .await?;
            if !liveness.is_none()
                && !(world
                    .is_instance(&liveness, &world.name("builtins:dict")?)
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.agent_plugins:AgentPluginError",
                        Args::new([{
                            let mut shown_19 = String::new();
                            shown_19.push_str("server declaration '");
                            shown_19 += &shown(world, &name, ' ', "").await?;
                            shown_19.push_str("' liveness must be an object");
                            Val::from(shown_19)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            put_item(
                world,
                &declarations,
                &name,
                call(
                    world,
                    "hermes_cli.agent_plugins:AgentPluginServerDeclaration",
                    Args::default()
                        .with("declaration", declaration.clone())
                        .with(
                            "liveness",
                            if !liveness.is_none() {
                                call(world, "builtins:dict", Args::new([liveness.clone()])).await?
                            } else {
                                Val::None
                            },
                        ),
                )
                .await?,
            )
            .await?;
        }
        Ok(declarations.clone())
    })
}

/// `hermes_cli.agent_plugins:_server_trust`
fn server_trust(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let manifest = locals.take("manifest");
        let mcp_servers = locals.take("mcp_servers");
        let raw_servers = world
            .call(
                &world
                    .call(
                        &world
                            .call(
                                &manifest,
                                "get",
                                Args::new([text("extensions"), NewDict::default().done()]),
                            )
                            .await?,
                        "get",
                        Args::new([
                            world
                                .look_up("hermes_cli.agent_plugins:_HERMES_EXTENSION")
                                .await?,
                            NewDict::default().done(),
                        ]),
                    )
                    .await?,
                "get",
                Args::new([text("servers"), NewDict::default().done()]),
            )
            .await?;
        let trust = NewDict::default().done();
        let mut each_1 = Each::of(
            world,
            &if world
                .is_instance(&raw_servers, &world.name("builtins:dict")?)
                .await?
            {
                world.call(&raw_servers, "items", Args::default()).await?
            } else {
                Val::tuple([])
            },
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let name = part_3;
            let raw = part_4;
            if !(world
                .is_instance(&raw, &world.name("builtins:dict")?)
                .await?)
                || (!contains(world, &raw, &text("trust")).await?)
                || (!contains(world, &mcp_servers, &name).await?)
            {
                continue;
            }
            let value = item(world, &raw, &text("trust")).await?;
            if !contains(
                world,
                &Val::tuple([text("full"), text("untrusted")]),
                &value,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.agent_plugins:AgentPluginError",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("server declaration '");
                            shown_5 += &shown(world, &name, ' ', "").await?;
                            shown_5.push_str("' trust must be 'untrusted' or 'full', not ");
                            shown_5 += &shown(world, &value, 'r', "").await?;
                            Val::from(shown_5)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            if equal(world, &value, &text("untrusted")).await? {
                put_item(world, &trust, &name, value.clone()).await?;
            }
        }
        Ok(trust.clone())
    })
}

/// `hermes_cli.agent_plugins:_server_timeouts`
fn server_timeouts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let manifest = locals.take("manifest");
        let mcp_servers = locals.take("mcp_servers");
        let raw_servers = world
            .call(
                &world
                    .call(
                        &world
                            .call(
                                &manifest,
                                "get",
                                Args::new([text("extensions"), NewDict::default().done()]),
                            )
                            .await?,
                        "get",
                        Args::new([
                            world
                                .look_up("hermes_cli.agent_plugins:_HERMES_EXTENSION")
                                .await?,
                            NewDict::default().done(),
                        ]),
                    )
                    .await?,
                "get",
                Args::new([text("servers"), NewDict::default().done()]),
            )
            .await?;
        let timeouts = NewDict::default().done();
        let mut each_1 = Each::of(
            world,
            &if world
                .is_instance(&raw_servers, &world.name("builtins:dict")?)
                .await?
            {
                world.call(&raw_servers, "items", Args::default()).await?
            } else {
                Val::tuple([])
            },
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let name = part_3;
            let raw = part_4;
            if !(world
                .is_instance(&raw, &world.name("builtins:dict")?)
                .await?)
                || (!contains(world, &raw, &text("timeout")).await?)
                || (!contains(world, &mcp_servers, &name).await?)
            {
                continue;
            }
            let value = item(world, &raw, &text("timeout")).await?;
            if world
                .is_instance(&value, &world.name("builtins:bool")?)
                .await?
                || !(world
                    .is_instance(
                        &value,
                        &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                    )
                    .await?)
                || !('compare: {
                    let side_8 = Val::Int(0);
                    let side_6 = value.clone();
                    if !(ordered(world, &side_8, &side_6, std::cmp::Ordering::is_lt).await?) {
                        break 'compare false;
                    }
                    let side_7 = world.look_up("threading:TIMEOUT_MAX").await?;
                    if !(ordered(world, &side_6, &side_7, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    true
                })
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.agent_plugins:AgentPluginError",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("server declaration '");
                            shown_5 += &shown(world, &name, ' ', "").await?;
                            shown_5.push_str(
                                "' timeout must be positive seconds within the platform wait limit",
                            );
                            Val::from(shown_5)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            put_item(
                world,
                &timeouts,
                &name,
                call(world, "builtins:float", Args::new([value.clone()])).await?,
            )
            .await?;
        }
        Ok(timeouts.clone())
    })
}

/// `hermes_cli.agent_plugins:_server_costs`
fn server_costs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let manifest = locals.take("manifest");
        let mcp_servers = locals.take("mcp_servers");
        let parse_cost_policy = world.look_up("tools.mcp.policy:parse_cost_policy").await?;
        let raw_servers = world
            .call(
                &world
                    .call(
                        &world
                            .call(
                                &manifest,
                                "get",
                                Args::new([text("extensions"), NewDict::default().done()]),
                            )
                            .await?,
                        "get",
                        Args::new([
                            world
                                .look_up("hermes_cli.agent_plugins:_HERMES_EXTENSION")
                                .await?,
                            NewDict::default().done(),
                        ]),
                    )
                    .await?,
                "get",
                Args::new([text("servers"), NewDict::default().done()]),
            )
            .await?;
        let translated = NewDict::default().done();
        let mut exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &if world
                .is_instance(&raw_servers, &world.name("builtins:dict")?)
                .await?
            {
                world.call(&raw_servers, "items", Args::default()).await?
            } else {
                Val::tuple([])
            },
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let name = part_3;
            let raw = part_4;
            if !(world
                .is_instance(&raw, &world.name("builtins:dict")?)
                .await?)
                || (!contains(world, &mcp_servers, &name).await?)
            {
                continue;
            }
            let declared = {
                let new_5 = NewDict::default();
                let mut each_6 = Each::of(
                    world,
                    &Val::tuple([text("costs"), text("spend_limit"), text("cost_unit")]),
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let key = thing_7;
                    if !(contains(world, &raw, &key).await?) {
                        continue;
                    }
                    new_5.put(key.clone(), item(world, &raw, &key).await?);
                }
                new_5.done()
            };
            if !world.is_true(&declared).await? {
                continue;
            }
            let mut done_8 = block(async {
                world
                    .call(
                        &parse_cost_policy,
                        "__call__",
                        Args::new([
                            world
                                .call(&declared, "get", Args::new([text("costs")]))
                                .await?,
                            world
                                .call(&declared, "get", Args::new([text("spend_limit")]))
                                .await?,
                            world
                                .call(&declared, "get", Args::new([text("cost_unit")]))
                                .await?,
                        ])
                        .with("where", {
                            let mut shown_9 = String::new();
                            shown_9.push_str("server declaration '");
                            shown_9 += &shown(world, &name, ' ', "").await?;
                            shown_9.push_str("'");
                            Val::from(shown_9)
                        }),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_10) = &done_8 {
                let error_10 = error_10.clone();
                if takes(world, &error_10, &world.name("builtins:ValueError")?).await? {
                    exc = Val::from(error_10.clone());
                    done_8 = block(async {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "hermes_cli.agent_plugins:AgentPluginError",
                                Args::new([
                                    call(world, "builtins:str", Args::new([exc.clone()])).await?
                                ]),
                            )
                            .await?,
                            &exc,
                        )
                        .await);
                    })
                    .await;
                }
            }
            match done_8? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if contains(world, &declared, &text("costs")).await? {
                put_item(
                    world,
                    &declared,
                    &text("tool_costs"),
                    world
                        .call(&declared, "pop", Args::new([text("costs")]))
                        .await?,
                )
                .await?;
            }
            put_item(world, &translated, &name, declared.clone()).await?;
        }
        Ok(translated.clone())
    })
}

/// `hermes_cli.agent_plugins:_inside`
fn inside(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let root = locals.take("root");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(
                                &path,
                                "resolve",
                                Args::default().with("strict", Val::Bool(false)),
                            )
                            .await?,
                        "is_relative_to",
                        Args::new([world
                            .call(
                                &root,
                                "resolve",
                                Args::default().with("strict", Val::Bool(true)),
                            )
                            .await?]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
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

/// `hermes_cli.agent_plugins:_all_str`
fn all_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let values = locals.take("values");
        Ok(Val::Bool({
            let mut found_1 = true;
            let mut each_3 = Each::of(world, &values).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let v = thing_4;
                if !(world.is_instance(&v, &world.name("builtins:str")?).await?) {
                    found_1 = false;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `hermes_cli.agent_plugins:_str_map`
fn str_map(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok({
            let first_2 = Val::Bool(
                world
                    .is_instance(&value, &world.name("builtins:dict")?)
                    .await?,
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 = call(
                        world,
                        "hermes_cli.agent_plugins:_all_str",
                        Args::new([value.clone()]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        call(
                            world,
                            "hermes_cli.agent_plugins:_all_str",
                            Args::new([world.call(&value, "values", Args::default()).await?]),
                        )
                        .await?
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `hermes_cli.agent_plugins:_read_json_object`
fn read_json_object(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let label = locals.take("label");
        let mut value = Val::None;
        let mut done_1 = block(async {
            value = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &path,
                        "read_text",
                        Args::default().with("encoding", text("utf-8-sig")),
                    )
                    .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:UnicodeError")?,
                    world.look_up("json:JSONDecodeError").await?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "hermes_cli.agent_plugins:AgentPluginError",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3 += &shown(world, &label, ' ', "").await?;
                                shown_3.push_str(" is not valid readable JSON: ");
                                shown_3 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_3)
                            }]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.agent_plugins:AgentPluginError",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4 += &shown(world, &label, ' ', "").await?;
                        shown_4.push_str(" must contain a JSON object");
                        Val::from(shown_4)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(value.clone())
    })
}

/// `hermes_cli.agent_plugins:_validate_manifest`
fn validate_manifest(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let manifest_path = op(world, Op::Div, &root, &text("plugin.json")).await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.agent_plugins:_inside",
                    Args::new([manifest_path.clone(), root.clone()]),
                )
                .await?,
            )
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(&manifest_path, "is_file", Args::default())
                        .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.agent_plugins:AgentPluginError",
                    Args::new([text(
                        "plugin.json must be a regular file within the plugin root",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let manifest = call(
            world,
            "hermes_cli.agent_plugins:_read_json_object",
            Args::new([manifest_path.clone()]).with("label", text("plugin.json")),
        )
        .await?;
        let diagnostics = list(vec![]);
        let mut field = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([manifest.clone()])).await?,
                    &world
                        .look_up("hermes_cli.agent_plugins:_PLUGIN_FIELDS")
                        .await?,
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            field = thing_2;
            world
                .call(
                    &diagnostics,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.agent_plugins:AgentPluginDiagnostic",
                        Args::new([text("manifest"), {
                            let mut shown_3 = String::new();
                            shown_3.push_str("ignored unknown top-level field: ");
                            shown_3 += &shown(world, &field, ' ', "").await?;
                            Val::from(shown_3)
                        }]),
                    )
                    .await?]),
                )
                .await?;
            world
                .call(&manifest, "pop", Args::new([field.clone()]))
                .await?;
        }
        if !equal(
            world,
            &world
                .call(&manifest, "get", Args::new([text("$schema")]))
                .await?,
            &world
                .look_up("hermes_cli.agent_plugins:PLUGIN_SCHEMA_V1")
                .await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.agent_plugins:AgentPluginError",
                    Args::new([text(
                        "plugin.json declares an unsupported or missing Agent Plugins schema",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let name = world
            .call(&manifest, "get", Args::new([text("name")]))
            .await?;
        if !(world
            .is_instance(&name, &world.name("builtins:str")?)
            .await?)
            || !('compare: {
                let side_6 = Val::Int(1);
                let side_4 = call(world, "builtins:len", Args::new([name.clone()])).await?;
                if !(ordered(world, &side_6, &side_4, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_5 = Val::Int(64);
                if !(ordered(world, &side_4, &side_5, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            })
            || (world
                .call(
                    &world
                        .look_up("hermes_cli.agent_plugins:_PLUGIN_NAME_RE")
                        .await?,
                    "fullmatch",
                    Args::new([name.clone()]),
                )
                .await?
                .is_none())
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.agent_plugins:AgentPluginError",
                    Args::new([text("plugin.json name does not satisfy v1 constraints")]),
                )
                .await?,
            )
            .await);
        }
        let mut each_7 = Each::of(
            world,
            &Val::tuple([
                text("version"),
                text("description"),
                text("homepage"),
                text("repository"),
                text("license"),
            ]),
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            field = thing_8;
            if (contains(world, &manifest, &field).await?)
                && !(world
                    .is_instance(
                        &item(world, &manifest, &field).await?,
                        &world.name("builtins:str")?,
                    )
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.agent_plugins:AgentPluginError",
                        Args::new([{
                            let mut shown_9 = String::new();
                            shown_9.push_str("plugin.json ");
                            shown_9 += &shown(world, &field, ' ', "").await?;
                            shown_9.push_str(" must be a string");
                            Val::from(shown_9)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let keywords = world
            .call(
                &manifest,
                "get",
                Args::new([text("keywords"), list(vec![])]),
            )
            .await?;
        if !(world
            .is_instance(&keywords, &world.name("builtins:list")?)
            .await?)
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.agent_plugins:_all_str",
                        Args::new([keywords.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.agent_plugins:AgentPluginError",
                    Args::new([text("plugin.json keywords must be an array of strings")]),
                )
                .await?,
            )
            .await);
        }
        let author = world
            .call(
                &manifest,
                "get",
                Args::new([text("author"), NewDict::default().done()]),
            )
            .await?;
        if !(world
            .is_instance(&author, &world.name("builtins:dict")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.agent_plugins:AgentPluginError",
                    Args::new([text("plugin.json author must be an object")]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_true(
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([author.clone()])).await?,
                    &world
                        .look_up("hermes_cli.agent_plugins:_AUTHOR_FIELDS")
                        .await?,
                )
                .await?,
            )
            .await?
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.agent_plugins:_all_str",
                        Args::new([world.call(&author, "values", Args::default()).await?]),
                    )
                    .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.agent_plugins:AgentPluginError",
                    Args::new([text(
                        "plugin.json author may contain only string name, email, and url fields",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let extensions = world
            .call(
                &manifest,
                "get",
                Args::new([text("extensions"), NewDict::default().done()]),
            )
            .await?;
        if !(world
            .is_instance(&extensions, &world.name("builtins:dict")?)
            .await?)
        {
            world
                .call(
                    &diagnostics,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.agent_plugins:AgentPluginDiagnostic",
                        Args::new([
                            text("manifest"),
                            text("ignored non-object extensions field"),
                        ]),
                    )
                    .await?]),
                )
                .await?;
            world
                .call(&manifest, "pop", Args::new([text("extensions")]))
                .await?;
        } else if {
            let mut found_10 = false;
            let mut each_12 = Each::of(
                world,
                &world.call(&extensions, "values", Args::default()).await?,
            )
            .await?;
            'search_11: while let Some(thing_13) = each_12.next(world).await? {
                let value = thing_13;
                if (!(world
                    .is_instance(&value, &world.name("builtins:dict")?)
                    .await?))
                {
                    found_10 = true;
                    break 'search_11;
                }
            }
            found_10
        } {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.agent_plugins:AgentPluginError",
                    Args::new([text(
                        "plugin.json extension namespace values must be objects",
                    )]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::tuple([manifest.clone(), diagnostics.clone()]))
    })
}

/// `hermes_cli.agent_plugins:_valid_skill_frontmatter`
fn valid_skill_frontmatter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let frontmatter = locals.take("frontmatter");
        let directory_name = locals.take("directory_name");
        let name = world
            .call(&frontmatter, "get", Args::new([text("name")]))
            .await?;
        if !(world
            .is_instance(&name, &world.name("builtins:str")?)
            .await?)
            || (!equal(world, &name, &directory_name).await?)
            || !('compare: {
                let side_3 = Val::Int(1);
                let side_1 = call(world, "builtins:len", Args::new([name.clone()])).await?;
                if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_2 = Val::Int(64);
                if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            })
            || (world
                .call(
                    &world
                        .look_up("hermes_cli.agent_plugins:_SKILL_NAME_RE")
                        .await?,
                    "fullmatch",
                    Args::new([name.clone()]),
                )
                .await?
                .is_none())
        {
            return Ok(text(
                "name must match the directory and satisfy Agent Skills constraints",
            ));
        }
        let description = world
            .call(&frontmatter, "get", Args::new([text("description")]))
            .await?;
        if !(world
            .is_instance(&description, &world.name("builtins:str")?)
            .await?)
            || !('compare: {
                let side_6 = Val::Int(1);
                let side_4 = call(world, "builtins:len", Args::new([description.clone()])).await?;
                if !(ordered(world, &side_6, &side_4, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_5 = Val::Int(1024);
                if !(ordered(world, &side_4, &side_5, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            })
        {
            return Ok(text(
                "description must be a non-empty string of at most 1024 characters",
            ));
        }
        if (contains(world, &frontmatter, &text("license")).await?)
            && !(world
                .is_instance(
                    &item(world, &frontmatter, &text("license")).await?,
                    &world.name("builtins:str")?,
                )
                .await?)
        {
            return Ok(text("license must be a string"));
        }
        if contains(world, &frontmatter, &text("compatibility")).await? {
            let compatibility = item(world, &frontmatter, &text("compatibility")).await?;
            if !(world
                .is_instance(&compatibility, &world.name("builtins:str")?)
                .await?)
                || !('compare: {
                    let side_9 = Val::Int(1);
                    let side_7 =
                        call(world, "builtins:len", Args::new([compatibility.clone()])).await?;
                    if !(ordered(world, &side_9, &side_7, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    let side_8 = Val::Int(500);
                    if !(ordered(world, &side_7, &side_8, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    true
                })
            {
                return Ok(text(
                    "compatibility must be a string of 1 to 500 characters",
                ));
            }
        }
        if (contains(world, &frontmatter, &text("metadata")).await?)
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.agent_plugins:_str_map",
                        Args::new([item(world, &frontmatter, &text("metadata")).await?]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(text("metadata must map string keys to string values"));
        }
        if (contains(world, &frontmatter, &text("allowed-tools")).await?)
            && !(world
                .is_instance(
                    &item(world, &frontmatter, &text("allowed-tools")).await?,
                    &world.name("builtins:str")?,
                )
                .await?)
        {
            return Ok(text("allowed-tools must be a string"));
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.agent_plugins:_parse_skill_frontmatter`
fn parse_skill_frontmatter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let skill_md = locals.take("skill_md");
        let content = world
            .call(
                &world
                    .call(
                        &skill_md,
                        "read_text",
                        Args::default().with("encoding", text("utf-8-sig")),
                    )
                    .await?,
                "lstrip",
                Args::new([text("\u{feff}")]),
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(&content, "startswith", Args::new([text("---")]))
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("missing YAML frontmatter")]),
                )
                .await?,
            )
            .await);
        }
        let end_match = call(
            world,
            "re:search",
            Args::new([
                text("\\n---\\s*\\n"),
                item(
                    world,
                    &content,
                    &slice(world, Val::Int(3), Val::None, Val::None).await?,
                )
                .await?,
            ]),
        )
        .await?;
        if end_match.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("unterminated YAML frontmatter")]),
                )
                .await?,
            )
            .await);
        }
        let mut parsed = Val::None;
        let mut done_1 = block(async {
            parsed = call(
                world,
                "hermes_cli.agent_plugins:yaml_load",
                Args::new([item(
                    world,
                    &content,
                    &slice(
                        world,
                        Val::Int(3),
                        op(
                            world,
                            Op::Add,
                            &world.call(&end_match, "start", Args::default()).await?,
                            &Val::Int(3),
                        )
                        .await?,
                        Val::None,
                    )
                    .await?,
                )
                .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("invalid YAML frontmatter: ");
                                shown_3 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_3)
                            }]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_instance(&parsed, &world.name("builtins:dict")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("YAML frontmatter must be an object")]),
                )
                .await?,
            )
            .await);
        }
        Ok(parsed.clone())
    })
}

/// `hermes_cli.agent_plugins:_discover_skills`
fn discover_skills(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let diagnostics = locals.take("diagnostics");
        let skills_root = op(world, Op::Div, &root, &text("skills")).await?;
        if !(world
            .is_true(&world.call(&skills_root, "exists", Args::default()).await?)
            .await?)
            && !(world
                .is_true(
                    &world
                        .call(&skills_root, "is_symlink", Args::default())
                        .await?,
                )
                .await?)
        {
            return Ok(Val::tuple([]));
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.agent_plugins:_inside",
                    Args::new([skills_root.clone(), root.clone()]),
                )
                .await?,
            )
            .await?)
            || !(world
                .is_true(&world.call(&skills_root, "is_dir", Args::default()).await?)
                .await?)
        {
            world
                .call(
                    &diagnostics,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.agent_plugins:AgentPluginDiagnostic",
                        Args::new([text("skills"), text("skills must be an in-root directory")]),
                    )
                    .await?]),
                )
                .await?;
            return Ok(Val::tuple([]));
        }
        let mut children = Val::None;
        let mut exc = Val::None;
        let mut done_1 = block(async {
            children = call(
                world,
                "builtins:sorted",
                Args::new([world.call(&skills_root, "iterdir", Args::default()).await?]).with(
                    "key",
                    world.closure(
                        "hermes_cli.agent_plugins:_discover_skills.<locals>.<lambda>",
                        &[],
                        discover_skills_lambda,
                        vec![Param {
                            name: "path",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                ),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &diagnostics,
                            "append",
                            Args::new([call(
                                world,
                                "hermes_cli.agent_plugins:AgentPluginDiagnostic",
                                Args::new([text("skills"), {
                                    let mut shown_3 = String::new();
                                    shown_3.push_str("cannot list skills: ");
                                    shown_3 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_3)
                                }]),
                            )
                            .await?]),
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
        let skills = list(vec![]);
        let mut error = Val::None;
        let mut frontmatter = Val::None;
        let mut each_4 = Each::of(world, &children).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let child = thing_5;
            let skill_md = op(world, Op::Div, &child, &text("SKILL.md")).await?;
            if !(world
                .is_true(&world.call(&child, "is_dir", Args::default()).await?)
                .await?)
                || !(world
                    .is_true(&world.call(&skill_md, "exists", Args::default()).await?)
                    .await?)
            {
                continue;
            }
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.agent_plugins:_inside",
                        Args::new([skill_md.clone(), root.clone()]),
                    )
                    .await?,
                )
                .await?)
                || !(world
                    .is_true(&world.call(&skill_md, "is_file", Args::default()).await?)
                    .await?)
            {
                error = text("SKILL.md must be a regular in-root file");
            } else {
                let mut done_6 = block(async {
                    frontmatter = call(
                        world,
                        "hermes_cli.agent_plugins:_parse_skill_frontmatter",
                        Args::new([skill_md.clone()]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_7) = &done_6 {
                    let error_7 = error_7.clone();
                    if takes(
                        world,
                        &error_7,
                        &Val::tuple([
                            world.name("builtins:OSError")?,
                            world.name("builtins:UnicodeError")?,
                            world.name("builtins:ValueError")?,
                        ]),
                    )
                    .await?
                    {
                        exc = Val::from(error_7.clone());
                        done_6 = block(async {
                            error = {
                                let mut shown_8 = String::new();
                                shown_8.push_str("invalid SKILL.md: ");
                                shown_8 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_8)
                            };
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                } else if matches!(done_6, Ok(Flow::Next)) {
                    done_6 = block(async {
                        error = call(
                            world,
                            "hermes_cli.agent_plugins:_valid_skill_frontmatter",
                            Args::new([frontmatter.clone(), world.get(&child, "name").await?]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
                match done_6? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            if world.is_true(&error).await? {
                world
                    .call(
                        &diagnostics,
                        "append",
                        Args::new([call(
                            world,
                            "hermes_cli.agent_plugins:AgentPluginDiagnostic",
                            Args::new([
                                {
                                    let mut shown_9 = String::new();
                                    shown_9.push_str("skill:");
                                    shown_9 +=
                                        &shown(world, &world.get(&child, "name").await?, ' ', "")
                                            .await?;
                                    Val::from(shown_9)
                                },
                                error.clone(),
                            ]),
                        )
                        .await?]),
                    )
                    .await?;
                continue;
            }
            world
                .call(
                    &skills,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.agent_plugins:AgentPluginSkill",
                        Args::default()
                            .with("name", world.get(&child, "name").await?)
                            .with(
                                "description",
                                item(world, &frontmatter, &text("description")).await?,
                            )
                            .with(
                                "root",
                                world
                                    .call(
                                        &child,
                                        "resolve",
                                        Args::default().with("strict", Val::Bool(true)),
                                    )
                                    .await?,
                            )
                            .with(
                                "skill_md",
                                world
                                    .call(
                                        &skill_md,
                                        "resolve",
                                        Args::default().with("strict", Val::Bool(true)),
                                    )
                                    .await?,
                            )
                            .with(
                                "frontmatter",
                                call(world, "builtins:dict", Args::new([frontmatter.clone()]))
                                    .await?,
                            ),
                    )
                    .await?]),
                )
                .await?;
        }
        call(world, "builtins:tuple", Args::new([skills.clone()])).await
    })
}

/// `hermes_cli.agent_plugins:_discover_skills.<locals>.<lambda>`
fn discover_skills_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        Ok(world.get(&path, "name").await?)
    })
}

/// `hermes_cli.agent_plugins:_expand`
fn expand(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let plugin_root = locals.take("plugin_root");
        let data_root = locals.take("data_root");
        let replacements = Shared::of({
            let new_1 = NewDict::default();
            new_1.put(
                text("PLUGIN_ROOT"),
                call(world, "builtins:str", Args::new([plugin_root.clone()])).await?,
            );
            new_1.put(
                text("PLUGIN_DATA"),
                call(world, "builtins:str", Args::new([data_root.clone()])).await?,
            );
            new_1.done()
        });
        world
            .call(
                &world
                    .look_up("hermes_cli.agent_plugins:_PLACEHOLDER_RE")
                    .await?,
                "sub",
                Args::new([
                    world.closure(
                        "hermes_cli.agent_plugins:_expand.<locals>.<lambda>",
                        &[],
                        expand_lambda,
                        vec![Param {
                            name: "match",
                            kind: "",
                            default: None,
                        }],
                        &[("replacements", &replacements)],
                    ),
                    value.clone(),
                ]),
            )
            .await
    })
}

/// `hermes_cli.agent_plugins:_expand.<locals>.<lambda>`
fn expand_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let match_ = locals.take("match");
        let replacements = locals.shared("replacements");
        Ok(item(
            world,
            &replacements.get(),
            &world
                .call(&match_, "group", Args::new([Val::Int(1)]))
                .await?,
        )
        .await?)
    })
}

/// `hermes_cli.agent_plugins:_resolve_scoped_path`
fn resolve_scoped_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let plugin_root = locals.take("plugin_root");
        let data_root = locals.take("data_root");
        let expand_placeholders = locals.take("expand_placeholders");
        let expanded = if world.is_true(&expand_placeholders).await? {
            call(
                world,
                "hermes_cli.agent_plugins:_expand",
                Args::new([value.clone(), plugin_root.clone(), data_root.clone()]),
            )
            .await?
        } else {
            value.clone()
        };
        let mut base = Val::None;
        let mut candidate = Val::None;
        if world
            .is_true(
                &world
                    .call(&value, "startswith", Args::new([text("./")]))
                    .await?,
            )
            .await?
        {
            let [part_1, part_2] = unpack(
                world,
                &Val::tuple([
                    plugin_root.clone(),
                    op(
                        world,
                        Op::Div,
                        &plugin_root,
                        &item(
                            world,
                            &expanded,
                            &slice(world, Val::Int(2), Val::None, Val::None).await?,
                        )
                        .await?,
                    )
                    .await?,
                ]),
            )
            .await?;
            base = part_1;
            candidate = part_2;
        } else if (equal(world, &value, &text("${PLUGIN_ROOT}")).await?)
            || world
                .is_true(
                    &world
                        .call(&value, "startswith", Args::new([text("${PLUGIN_ROOT}/")]))
                        .await?,
                )
                .await?
        {
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    plugin_root.clone(),
                    call(
                        world,
                        "hermes_cli.agent_plugins:Path",
                        Args::new([expanded.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?;
            base = part_3;
            candidate = part_4;
        } else if (equal(world, &value, &text("${PLUGIN_DATA}")).await?)
            || world
                .is_true(
                    &world
                        .call(&value, "startswith", Args::new([text("${PLUGIN_DATA}/")]))
                        .await?,
                )
                .await?
        {
            let [part_5, part_6] = unpack(
                world,
                &Val::tuple([
                    data_root.clone(),
                    call(
                        world,
                        "hermes_cli.agent_plugins:Path",
                        Args::new([expanded.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?;
            base = part_5;
            candidate = part_6;
        } else {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "path must start with ./, ${PLUGIN_ROOT}, or ${PLUGIN_DATA}",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let resolved = world
            .call(
                &candidate,
                "resolve",
                Args::default().with("strict", Val::Bool(false)),
            )
            .await?;
        let mut done_7 = block(async {
            world
                .call(
                    &resolved,
                    "relative_to",
                    Args::new([world
                        .call(
                            &base,
                            "resolve",
                            Args::default().with("strict", Val::Bool(false)),
                        )
                        .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(
                world,
                &error_8,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_8.clone());
                done_7 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([text("path escapes its resolved root")]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(resolved.clone())
    })
}

/// `hermes_cli.agent_plugins:_validate_headers`
fn validate_headers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let headers = locals.take("headers");
        if !(world
            .is_instance(&headers, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::Bool(headers.is_none()));
        }
        let names = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &headers).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let name = thing_3;
                if !(world
                    .is_instance(&name, &world.name("builtins:str")?)
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &world
                                        .look_up("hermes_cli.agent_plugins:_HEADER_NAME_RE")
                                        .await?,
                                    "fullmatch",
                                    Args::new([name.clone()]),
                                )
                                .await?,
                        )
                        .await?)
                {
                    continue;
                }
                all_1.push(name.clone());
            }
            all_1
        });
        let values = world.call(&headers, "values", Args::default()).await?;
        Ok({
            let first_12 = Val::Bool(
                equal(
                    world,
                    &call(world, "builtins:len", Args::new([names.clone()])).await?,
                    &call(world, "builtins:len", Args::new([headers.clone()])).await?,
                )
                .await?,
            );
            if world.is_true(&first_12).await? {
                {
                    let first_8 = Val::Bool(
                        equal(
                            world,
                            &call(
                                world,
                                "builtins:len",
                                Args::new([set(world, {
                                    let mut all_9 = Vec::new();
                                    let mut each_10 = Each::of(world, &names).await?;
                                    while let Some(thing_11) = each_10.next(world).await? {
                                        let name = thing_11;
                                        all_9.push(
                                            world.call(&name, "lower", Args::default()).await?,
                                        );
                                    }
                                    all_9
                                })
                                .await?]),
                            )
                            .await?,
                            &call(world, "builtins:len", Args::new([names.clone()])).await?,
                        )
                        .await?,
                    );
                    if world.is_true(&first_8).await? {
                        Val::Bool({
                            let mut found_4 = true;
                            let mut each_6 = Each::of(world, &values).await?;
                            'search_5: while let Some(thing_7) = each_6.next(world).await? {
                                let v = thing_7;
                                if !(world.is_instance(&v, &world.name("builtins:str")?).await?
                                    && (!contains(world, &v, &text("\r")).await?)
                                    && (!contains(world, &v, &text("\n")).await?))
                                {
                                    found_4 = false;
                                    break 'search_5;
                                }
                            }
                            found_4
                        })
                    } else {
                        first_8
                    }
                }
            } else {
                first_12
            }
        })
    })
}

/// `hermes_cli.agent_plugins:_validate_remote_url`
fn validate_remote_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let url = locals.take("url");
        if !(world
            .is_instance(&url, &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&url).await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("url must be a non-empty string")]),
                )
                .await?,
            )
            .await);
        }
        let mut parsed = Val::None;
        let mut done_1 = block(async {
            parsed = call(
                world,
                "hermes_cli.agent_plugins:urlsplit",
                Args::new([url.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("url is not parseable: ");
                                shown_3 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_3)
                            }]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let scheme = world
            .call(
                &world.get(&parsed, "scheme").await?,
                "lower",
                Args::default(),
            )
            .await?;
        if !contains(
            world,
            &set(world, vec![text("http"), text("https")]).await?,
            &scheme,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("url scheme must be http or https")]),
                )
                .await?,
            )
            .await);
        }
        if (!world.get(&parsed, "username").await?.is_none())
            || (!world.get(&parsed, "password").await?.is_none())
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("url must not contain user information")]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_true(&world.get(&parsed, "fragment").await?)
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("url must not contain a fragment")]),
                )
                .await?,
            )
            .await);
        }
        let host = world.get(&parsed, "hostname").await?;
        if !world.is_true(&host).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("url must have a host")]),
                )
                .await?,
            )
            .await);
        }
        if (equal(world, &scheme, &text("http")).await?)
            && (!equal(world, &host, &text("localhost")).await?)
        {
            let mut loopback = Val::None;
            let mut done_4 = block(async {
                loopback = world
                    .get(
                        &call(world, "ipaddress:ip_address", Args::new([host.clone()])).await?,
                        "is_loopback",
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:ValueError")?).await? {
                    done_4 = block(async {
                        loopback = Val::Bool(false);
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_4? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if !world.is_true(&loopback).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text("non-loopback url must use https")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        Ok(url.clone())
    })
}

/// `hermes_cli.agent_plugins:_translate_remote`
fn translate_remote(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        if world
            .is_true(
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([config.clone()])).await?,
                    &world
                        .look_up("hermes_cli.agent_plugins:_REMOTE_FIELDS")
                        .await?,
                )
                .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("unknown remote field")]),
                )
                .await?,
            )
            .await);
        }
        let url = call(
            world,
            "hermes_cli.agent_plugins:_validate_remote_url",
            Args::new([world.call(&config, "get", Args::new([text("url")])).await?]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.agent_plugins:_validate_headers",
                    Args::new([world
                        .call(&config, "get", Args::new([text("headers")]))
                        .await?]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("invalid headers")]),
                )
                .await?,
            )
            .await);
        }
        let translated = {
            let new_1 = NewDict::default();
            new_1.put(text("url"), url.clone());
            new_1.put(text("strict_redirect_headers"), Val::Bool(true));
            new_1.done()
        };
        if world
            .is_true(
                &world
                    .call(&config, "get", Args::new([text("headers")]))
                    .await?,
            )
            .await?
        {
            put_item(
                world,
                &translated,
                &text("headers"),
                call(
                    world,
                    "builtins:dict",
                    Args::new([item(world, &config, &text("headers")).await?]),
                )
                .await?,
            )
            .await?;
        }
        Ok(translated.clone())
    })
}

/// `hermes_cli.agent_plugins:_translate_stdio`
fn translate_stdio(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let plugin_root = locals.take("plugin_root");
        let data_root = locals.take("data_root");
        let create_data = locals.take("create_data");
        if world
            .is_true(
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([config.clone()])).await?,
                    &world
                        .look_up("hermes_cli.agent_plugins:_STDIO_FIELDS")
                        .await?,
                )
                .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("unknown stdio field")]),
                )
                .await?,
            )
            .await);
        }
        let mut command = world
            .call(&config, "get", Args::new([text("command")]))
            .await?;
        if !(world
            .is_instance(&command, &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&command).await?
            || (contains(world, &command, &text("\u{0}")).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("command must be a non-empty executable token")]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_true(
                &world
                    .call(&command, "startswith", Args::new([text("./")]))
                    .await?,
            )
            .await?
        {
            command = call(
                world,
                "builtins:str",
                Args::new([call(
                    world,
                    "hermes_cli.agent_plugins:_resolve_scoped_path",
                    Args::new([command.clone(), plugin_root.clone(), data_root.clone()])
                        .with("expand_placeholders", Val::Bool(false)),
                )
                .await?]),
            )
            .await?;
        } else if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &command).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let character = thing_4;
                if (world
                    .is_true(&world.call(&character, "isspace", Args::default()).await?)
                    .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("command must contain one executable token")]),
                )
                .await?,
            )
            .await);
        } else if (contains(world, &command, &text("/")).await?)
            || (contains(world, &command, &text("\\")).await?)
            || (contains(
                world,
                &set(world, vec![text("."), text("..")]).await?,
                &command,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("command must be a bare executable or begin with ./")]),
                )
                .await?,
            )
            .await);
        }
        let args_ = world
            .call(&config, "get", Args::new([text("args"), list(vec![])]))
            .await?;
        if !(world
            .is_instance(&args_, &world.name("builtins:list")?)
            .await?)
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.agent_plugins:_all_str",
                        Args::new([args_.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("args must be an array of strings")]),
                )
                .await?,
            )
            .await);
        }
        let env = world
            .call(
                &config,
                "get",
                Args::new([text("env"), NewDict::default().done()]),
            )
            .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.agent_plugins:_str_map",
                    Args::new([env.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("env must map string keys to string values")]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_true(
                &op(
                    world,
                    Op::And,
                    &set(world, vec![text("PLUGIN_ROOT"), text("PLUGIN_DATA")]).await?,
                    &set(world, {
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(world, &env).await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let key = thing_7;
                            all_5.push(
                                if equal(world, &world.look_up("os:name").await?, &text("nt"))
                                    .await?
                                {
                                    world.call(&key, "upper", Args::default()).await?
                                } else {
                                    key.clone()
                                },
                            );
                        }
                        all_5
                    })
                    .await?,
                )
                .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("PLUGIN_ROOT and PLUGIN_DATA are reserved")]),
                )
                .await?,
            )
            .await);
        }
        let cwd = world.call(&config, "get", Args::new([text("cwd")])).await?;
        if !cwd.is_none()
            && !(world
                .is_instance(&cwd, &world.name("builtins:str")?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("cwd must be a string")]),
                )
                .await?,
            )
            .await);
        }
        let cwd_path = if cwd.is_none() {
            plugin_root.clone()
        } else {
            call(
                world,
                "hermes_cli.agent_plugins:_resolve_scoped_path",
                Args::new([cwd.clone(), plugin_root.clone(), data_root.clone()]),
            )
            .await?
        };
        if world.is_true(&create_data).await? {
            world
                .call(
                    &data_root,
                    "mkdir",
                    Args::default()
                        .with("parents", Val::Bool(true))
                        .with("exist_ok", Val::Bool(true)),
                )
                .await?;
            if world
                .is_true(
                    &world
                        .call(&cwd_path, "is_relative_to", Args::new([data_root.clone()]))
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &cwd_path,
                        "mkdir",
                        Args::default()
                            .with("parents", Val::Bool(true))
                            .with("exist_ok", Val::Bool(true)),
                    )
                    .await?;
            }
        }
        let translated_env = {
            let new_8 = NewDict::default();
            new_8
                .all(
                    &{
                        let new_9 = NewDict::default();
                        let mut each_10 =
                            Each::of(world, &world.call(&env, "items", Args::default()).await?)
                                .await?;
                        while let Some(thing_11) = each_10.next(world).await? {
                            let [part_12, part_13] = unpack(world, &thing_11).await?;
                            let key = part_12;
                            let value = part_13;
                            new_9.put(
                                key.clone(),
                                call(
                                    world,
                                    "hermes_cli.agent_plugins:_expand",
                                    Args::new([
                                        value.clone(),
                                        plugin_root.clone(),
                                        data_root.clone(),
                                    ]),
                                )
                                .await?,
                            );
                        }
                        new_9.done()
                    },
                    world,
                )
                .await?;
            new_8.put(
                text("PLUGIN_ROOT"),
                call(world, "builtins:str", Args::new([plugin_root.clone()])).await?,
            );
            new_8.put(
                text("PLUGIN_DATA"),
                call(world, "builtins:str", Args::new([data_root.clone()])).await?,
            );
            new_8.done()
        };
        Ok({
            let new_14 = NewDict::default();
            new_14.put(text("command"), command.clone());
            new_14.put(
                text("args"),
                list({
                    let mut all_15 = Vec::new();
                    let mut each_16 = Each::of(world, &args_).await?;
                    while let Some(thing_17) = each_16.next(world).await? {
                        let value = thing_17;
                        all_15.push(
                            call(
                                world,
                                "hermes_cli.agent_plugins:_expand",
                                Args::new([value.clone(), plugin_root.clone(), data_root.clone()]),
                            )
                            .await?,
                        );
                    }
                    all_15
                }),
            );
            new_14.put(text("env"), translated_env.clone());
            new_14.put(
                text("cwd"),
                call(world, "builtins:str", Args::new([cwd_path.clone()])).await?,
            );
            new_14.done()
        })
    })
}

/// `hermes_cli.agent_plugins:_reject_sse`
fn reject_sse(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let server = locals.take("server");
        if world
            .is_true(
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([server.clone()])).await?,
                    &world
                        .look_up("hermes_cli.agent_plugins:_REMOTE_FIELDS")
                        .await?,
                )
                .await?,
            )
            .await?
            || !(world
                .is_instance(
                    &world.call(&server, "get", Args::new([text("url")])).await?,
                    &world.name("builtins:str")?,
                )
                .await?)
            || !(world
                .is_true(&world.call(&server, "get", Args::new([text("url")])).await?)
                .await?)
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.agent_plugins:_validate_headers",
                        Args::new([world
                            .call(&server, "get", Args::new([text("headers")]))
                            .await?]),
                    )
                    .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("invalid remote entry")]),
                )
                .await?,
            )
            .await);
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:ValueError",
                Args::new([text("portable sse transport is not supported")]),
            )
            .await?,
        )
        .await);
    })
}

/// `hermes_cli.agent_plugins:_discover_mcp`
fn discover_mcp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.shared("root");
        let data_root = locals.shared("data_root");
        let diagnostics = locals.take("diagnostics");
        let create_data = locals.shared("create_data");
        let mcp_path = op(world, Op::Div, &root.get(), &text("mcp.json")).await?;
        if !(world
            .is_true(&world.call(&mcp_path, "exists", Args::default()).await?)
            .await?)
            && !(world
                .is_true(&world.call(&mcp_path, "is_symlink", Args::default()).await?)
                .await?)
        {
            return Ok(NewDict::default().done());
        }
        let mut servers = Val::None;
        let mut exc = Val::None;
        let mut done_1 = block(async {
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.agent_plugins:_inside",
                        Args::new([mcp_path.clone(), root.get()]),
                    )
                    .await?,
                )
                .await?)
                || !(world
                    .is_true(&world.call(&mcp_path, "is_file", Args::default()).await?)
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text("mcp.json must be a regular in-root file")]),
                    )
                    .await?,
                )
                .await);
            }
            let config = call(
                world,
                "hermes_cli.agent_plugins:_read_json_object",
                Args::new([mcp_path.clone()]).with("label", text("mcp.json")),
            )
            .await?;
            if !equal(
                world,
                &call(world, "builtins:set", Args::new([config.clone()])).await?,
                &set(world, vec![text("$schema"), text("mcpServers")]).await?,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text("mcp.json has an invalid top-level shape")]),
                    )
                    .await?,
                )
                .await);
            }
            if !equal(
                world,
                &world
                    .call(&config, "get", Args::new([text("$schema")]))
                    .await?,
                &world
                    .look_up("hermes_cli.agent_plugins:MCP_SCHEMA_V1")
                    .await?,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text("mcp.json declares an unsupported schema")]),
                    )
                    .await?,
                )
                .await);
            }
            servers = world
                .call(&config, "get", Args::new([text("mcpServers")]))
                .await?;
            if !(world
                .is_instance(&servers, &world.name("builtins:dict")?)
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text("mcpServers must be an object")]),
                    )
                    .await?,
                )
                .await);
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &diagnostics,
                            "append",
                            Args::new([call(
                                world,
                                "hermes_cli.agent_plugins:AgentPluginDiagnostic",
                                Args::new([
                                    text("mcp"),
                                    call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                ]),
                            )
                            .await?]),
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
        let translators = {
            let new_3 = NewDict::default();
            new_3.put(
                text("stdio"),
                world.closure(
                    "hermes_cli.agent_plugins:_discover_mcp.<locals>.<lambda>",
                    &[],
                    discover_mcp_lambda,
                    vec![Param {
                        name: "server",
                        kind: "",
                        default: None,
                    }],
                    &[
                        ("create_data", &create_data),
                        ("data_root", &data_root),
                        ("root", &root),
                    ],
                ),
            );
            new_3.put(
                text("streamable-http"),
                world
                    .look_up("hermes_cli.agent_plugins:_translate_remote")
                    .await?,
            );
            new_3.put(
                text("sse"),
                world
                    .look_up("hermes_cli.agent_plugins:_reject_sse")
                    .await?,
            );
            new_3.done()
        };
        let translated = NewDict::default().done();
        let mut translate = Val::None;
        let mut entry = Val::None;
        let mut each_4 = Each::of(
            world,
            &world.call(&servers, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7] = unpack(world, &thing_5).await?;
            let name = part_6;
            let server = part_7;
            let mut done_8 = block(async {
                if !(world
                    .is_instance(&name, &world.name("builtins:str")?)
                    .await?)
                    || !world.is_true(&name).await?
                    || !(world
                        .is_instance(&server, &world.name("builtins:dict")?)
                        .await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([text("invalid server entry")]),
                        )
                        .await?,
                    )
                    .await);
                }
                translate = world
                    .call(
                        &translators,
                        "get",
                        Args::new([world
                            .call(&server, "get", Args::new([text("type")]))
                            .await?]),
                    )
                    .await?;
                if translate.is_none() {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([text("unknown MCP server type")]),
                        )
                        .await?,
                    )
                    .await);
                }
                entry = world
                    .call(&translate, "__call__", Args::new([server.clone()]))
                    .await?;
                if !entry.is_none() {
                    put_item(world, &translated, &name, entry.clone()).await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_8 {
                let error_9 = error_9.clone();
                if takes(
                    world,
                    &error_9,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    exc = Val::from(error_9.clone());
                    done_8 = block(async {
                        world
                            .call(
                                &diagnostics,
                                "append",
                                Args::new([call(
                                    world,
                                    "hermes_cli.agent_plugins:AgentPluginDiagnostic",
                                    Args::new([
                                        {
                                            let mut shown_10 = String::new();
                                            shown_10.push_str("mcp:");
                                            shown_10 += &shown(world, &name, ' ', "").await?;
                                            Val::from(shown_10)
                                        },
                                        call(world, "builtins:str", Args::new([exc.clone()]))
                                            .await?,
                                    ]),
                                )
                                .await?]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_8? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(translated.clone())
    })
}

/// `hermes_cli.agent_plugins:_discover_mcp.<locals>.<lambda>`
fn discover_mcp_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let server = locals.take("server");
        let create_data = locals.shared("create_data");
        let data_root = locals.shared("data_root");
        let root = locals.shared("root");
        Ok(call(
            world,
            "hermes_cli.agent_plugins:_translate_stdio",
            Args::new([
                server.clone(),
                root.get(),
                data_root.get(),
                create_data.get(),
            ]),
        )
        .await?)
    })
}

/// `hermes_cli.agent_plugins:_validate_root`
fn validate_root(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plugin_root = locals.take("plugin_root");
        let root = world
            .call(
                &call(
                    world,
                    "hermes_cli.agent_plugins:Path",
                    Args::new([plugin_root.clone()]),
                )
                .await?,
                "resolve",
                Args::default().with("strict", Val::Bool(true)),
            )
            .await?;
        if !(world
            .is_true(&world.call(&root, "is_dir", Args::default()).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.agent_plugins:AgentPluginError",
                    Args::new([text("plugin root must be a directory")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::tuple({
            let mut all_1 = Vec::new();
            all_1.push(root.clone());
            all_1.extend(
                world
                    .items(
                        &call(
                            world,
                            "hermes_cli.agent_plugins:_validate_manifest",
                            Args::new([root.clone()]),
                        )
                        .await?,
                    )
                    .await?,
            );
            all_1
        }))
    })
}

/// `hermes_cli.agent_plugins:load_agent_plugin`
fn load_agent_plugin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plugin_root = locals.take("plugin_root");
        let data_root = locals.take("data_root");
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "hermes_cli.agent_plugins:_validate_root",
                Args::new([plugin_root.clone()]),
            )
            .await?,
        )
        .await?;
        let root = part_1;
        let manifest = part_2;
        let diagnostics = part_3;
        let resolved_data = world
            .call(
                &call(
                    world,
                    "hermes_cli.agent_plugins:Path",
                    Args::new([data_root.clone()]),
                )
                .await?,
                "resolve",
                Args::default().with("strict", Val::Bool(false)),
            )
            .await?;
        let skills = call(
            world,
            "hermes_cli.agent_plugins:_discover_skills",
            Args::new([root.clone(), diagnostics.clone()]),
        )
        .await?;
        let mcp_servers = call(
            world,
            "hermes_cli.agent_plugins:_discover_mcp",
            Args::new([root.clone(), resolved_data.clone(), diagnostics.clone()]),
        )
        .await?;
        let mut name = Val::None;
        let mut each_4 = Each::of(
            world,
            &world
                .call(
                    &call(
                        world,
                        "hermes_cli.agent_plugins:_server_trust",
                        Args::new([manifest.clone(), mcp_servers.clone()]),
                    )
                    .await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7] = unpack(world, &thing_5).await?;
            name = part_6;
            let tier = part_7;
            put_item(world, &mcp_servers, &name, {
                let new_8 = NewDict::default();
                new_8
                    .all(&item(world, &mcp_servers, &name).await?, world)
                    .await?;
                new_8.put(text("trust"), tier.clone());
                new_8.done()
            })
            .await?;
        }
        let mut each_9 = Each::of(
            world,
            &world
                .call(
                    &call(
                        world,
                        "hermes_cli.agent_plugins:_server_timeouts",
                        Args::new([manifest.clone(), mcp_servers.clone()]),
                    )
                    .await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let [part_11, part_12] = unpack(world, &thing_10).await?;
            name = part_11;
            let timeout = part_12;
            put_item(world, &mcp_servers, &name, {
                let new_13 = NewDict::default();
                new_13
                    .all(&item(world, &mcp_servers, &name).await?, world)
                    .await?;
                new_13.put(text("timeout"), timeout.clone());
                new_13.done()
            })
            .await?;
        }
        let mut each_14 = Each::of(
            world,
            &world
                .call(
                    &call(
                        world,
                        "hermes_cli.agent_plugins:_server_costs",
                        Args::new([manifest.clone(), mcp_servers.clone()]),
                    )
                    .await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_15) = each_14.next(world).await? {
            let [part_16, part_17] = unpack(world, &thing_15).await?;
            name = part_16;
            let costs = part_17;
            put_item(world, &mcp_servers, &name, {
                let new_18 = NewDict::default();
                new_18
                    .all(&item(world, &mcp_servers, &name).await?, world)
                    .await?;
                new_18.all(&costs, world).await?;
                new_18.done()
            })
            .await?;
        }
        let server_declarations = call(
            world,
            "hermes_cli.agent_plugins:_server_declarations",
            Args::new([manifest.clone(), mcp_servers.clone(), diagnostics.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.agent_plugins:AgentPluginPackage",
            Args::default()
                .with("name", item(world, &manifest, &text("name")).await?)
                .with(
                    "version",
                    world
                        .call(&manifest, "get", Args::new([text("version"), text("")]))
                        .await?,
                )
                .with(
                    "description",
                    world
                        .call(&manifest, "get", Args::new([text("description"), text("")]))
                        .await?,
                )
                .with("root", root.clone())
                .with("data_root", resolved_data.clone())
                .with(
                    "manifest",
                    call(world, "builtins:dict", Args::new([manifest.clone()])).await?,
                )
                .with("skills", skills.clone())
                .with("mcp_servers", mcp_servers.clone())
                .with("server_declarations", server_declarations.clone())
                .with(
                    "diagnostics",
                    call(world, "builtins:tuple", Args::new([diagnostics.clone()])).await?,
                ),
        )
        .await
    })
}

/// `hermes_cli.agent_plugins:manifest_hermes_extension`
fn manifest_hermes_extension(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let manifest = locals.take("manifest");
        let extensions = if world
            .is_instance(&manifest, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&manifest, "get", Args::new([text("extensions")]))
                .await?
        } else {
            Val::None
        };
        let hermes = if world
            .is_instance(&extensions, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(
                    &extensions,
                    "get",
                    Args::new([world
                        .look_up("hermes_cli.agent_plugins:_HERMES_EXTENSION")
                        .await?]),
                )
                .await?
        } else {
            Val::None
        };
        Ok(
            if world
                .is_instance(&hermes, &world.name("builtins:dict")?)
                .await?
            {
                hermes.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `hermes_cli.agent_plugins:manifest_config_schema`
fn manifest_config_schema(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let manifest = locals.take("manifest");
        world
            .call(
                &call(
                    world,
                    "hermes_cli.agent_plugins:manifest_hermes_extension",
                    Args::new([manifest.clone()]),
                )
                .await?,
                "get",
                Args::new([text("config_schema")]),
            )
            .await
    })
}

/// `hermes_cli.agent_plugins:read_agent_plugin_manifest`
fn read_agent_plugin_manifest(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plugin_root = locals.take("plugin_root");
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "hermes_cli.agent_plugins:_validate_root",
                Args::new([plugin_root.clone()]),
            )
            .await?,
        )
        .await?;
        let _root = part_1;
        let manifest = part_2;
        let diagnostics = part_3;
        Ok(Val::tuple([
            manifest.clone(),
            call(world, "builtins:tuple", Args::new([diagnostics.clone()])).await?,
        ]))
    })
}

/// `hermes_cli.agent_plugins:has_enabled_agent_plugin_mcp`
fn has_enabled_agent_plugin_mcp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw_config = locals.take("raw_config");
        let probe = world
            .look_up("hermes_cli.plugins:has_enabled_agent_plugin_mcp")
            .await?;
        world
            .call(&probe, "__call__", Args::new([raw_config.clone()]))
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.agent_plugins:liveness_for", liveness_for),
    code!("hermes_cli.agent_plugins:_set_liveness", set_liveness),
    code!("hermes_cli.agent_plugins:_clear_liveness", clear_liveness),
    code!(
        "hermes_cli.agent_plugins:_server_declarations",
        server_declarations
    ),
    code!("hermes_cli.agent_plugins:_server_trust", server_trust),
    code!("hermes_cli.agent_plugins:_server_timeouts", server_timeouts),
    code!("hermes_cli.agent_plugins:_server_costs", server_costs),
    code!("hermes_cli.agent_plugins:_inside", inside),
    code!("hermes_cli.agent_plugins:_all_str", all_str),
    code!("hermes_cli.agent_plugins:_str_map", str_map),
    code!(
        "hermes_cli.agent_plugins:_read_json_object",
        read_json_object
    ),
    code!(
        "hermes_cli.agent_plugins:_validate_manifest",
        validate_manifest
    ),
    code!(
        "hermes_cli.agent_plugins:_valid_skill_frontmatter",
        valid_skill_frontmatter
    ),
    code!(
        "hermes_cli.agent_plugins:_parse_skill_frontmatter",
        parse_skill_frontmatter
    ),
    code!("hermes_cli.agent_plugins:_discover_skills", discover_skills),
    code!("hermes_cli.agent_plugins:_expand", expand),
    code!(
        "hermes_cli.agent_plugins:_resolve_scoped_path",
        resolve_scoped_path
    ),
    code!(
        "hermes_cli.agent_plugins:_validate_headers",
        validate_headers
    ),
    code!(
        "hermes_cli.agent_plugins:_validate_remote_url",
        validate_remote_url
    ),
    code!(
        "hermes_cli.agent_plugins:_translate_remote",
        translate_remote
    ),
    code!("hermes_cli.agent_plugins:_translate_stdio", translate_stdio),
    code!("hermes_cli.agent_plugins:_reject_sse", reject_sse),
    code!("hermes_cli.agent_plugins:_discover_mcp", discover_mcp),
    code!("hermes_cli.agent_plugins:_validate_root", validate_root),
    code!(
        "hermes_cli.agent_plugins:load_agent_plugin",
        load_agent_plugin
    ),
    code!(
        "hermes_cli.agent_plugins:manifest_hermes_extension",
        manifest_hermes_extension
    ),
    code!(
        "hermes_cli.agent_plugins:manifest_config_schema",
        manifest_config_schema
    ),
    code!(
        "hermes_cli.agent_plugins:read_agent_plugin_manifest",
        read_agent_plugin_manifest
    ),
    code!(
        "hermes_cli.agent_plugins:has_enabled_agent_plugin_mcp",
        has_enabled_agent_plugin_mcp
    ),
];
