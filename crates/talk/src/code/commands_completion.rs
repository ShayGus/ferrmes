//! `hermes_cli.commands_completion` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.commands_completion:_personalities_from_cli_config`
fn personalities_from_cli_config(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let load_cli_config = world.look_up("cli:load_cli_config").await?;
        let available_personalities = world
            .look_up("hermes_cli.personality:available_personalities")
            .await?;
        let mut sig = Val::None;
        let mut done_1 = block(async {
            let get_config_path = world.look_up("hermes_cli.config:get_config_path").await?;
            let config_cache_version = world
                .look_up("hermes_cli.config_backend:config_cache_version")
                .await?;
            let cfg_path = world
                .call(&get_config_path, "__call__", Args::default())
                .await?;
            sig = Val::tuple({
                let mut all_2 = Vec::new();
                all_2.push(call(world, "builtins:str", Args::new([cfg_path.clone()])).await?);
                all_2.extend(
                    world
                        .items(
                            &world
                                .call(
                                    &config_cache_version,
                                    "__call__",
                                    Args::new([cfg_path.clone()]),
                                )
                                .await?,
                        )
                        .await?,
                );
                all_2
            });
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    sig = Val::tuple([Val::None, Val::None, Val::None, Val::None, Val::None]);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let mut memo = world
            .look_up("hermes_cli.commands_completion:_personalities_memo")
            .await?;
        if memo.is_none() || (!equal(world, &item(world, &memo, &Val::Int(0)).await?, &sig).await?)
        {
            memo = Val::tuple([
                sig.clone(),
                world
                    .call(
                        &available_personalities,
                        "__call__",
                        Args::new([world
                            .call(&load_cli_config, "__call__", Args::default())
                            .await?]),
                    )
                    .await?,
            ]);
            put_global(
                world,
                "hermes_cli.commands_completion",
                "_personalities_memo",
                memo.clone(),
            )
            .await?;
        }
        item(world, &memo, &Val::Int(1)).await
    })
}

/// `hermes_cli.commands_completion:_file_size_label`
fn file_size_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut size = Val::None;
        let mut done_1 = block(async {
            size = call(world, "posixpath:getsize", Args::new([path.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("")));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if ordered(world, &size, &Val::Int(1024), std::cmp::Ordering::is_lt).await? {
            return Ok({
                let mut shown_3 = String::new();
                shown_3 += &shown(world, &size, ' ', "").await?;
                shown_3.push_str("B");
                Val::from(shown_3)
            });
        }
        if ordered(
            world,
            &size,
            &op(world, Op::Pow, &Val::Int(1024), &Val::Int(2)).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Ok({
                let mut shown_4 = String::new();
                shown_4 += &shown(
                    world,
                    &op(world, Op::Div, &size, &Val::Int(1024)).await?,
                    ' ',
                    ".0f",
                )
                .await?;
                shown_4.push_str("K");
                Val::from(shown_4)
            });
        }
        Ok(
            if ordered(
                world,
                &size,
                &op(world, Op::Pow, &Val::Int(1024), &Val::Int(3)).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                {
                    let mut shown_5 = String::new();
                    shown_5 += &shown(
                        world,
                        &op(
                            world,
                            Op::Div,
                            &size,
                            &op(world, Op::Pow, &Val::Int(1024), &Val::Int(2)).await?,
                        )
                        .await?,
                        ' ',
                        ".1f",
                    )
                    .await?;
                    shown_5.push_str("M");
                    Val::from(shown_5)
                }
            } else {
                {
                    let mut shown_6 = String::new();
                    shown_6 += &shown(
                        world,
                        &op(
                            world,
                            Op::Div,
                            &size,
                            &op(world, Op::Pow, &Val::Int(1024), &Val::Int(3)).await?,
                        )
                        .await?,
                        ' ',
                        ".1f",
                    )
                    .await?;
                    shown_6.push_str("G");
                    Val::from(shown_6)
                }
            },
        )
    })
}

/// `hermes_cli.commands_completion:_completion`
fn completion(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let word = locals.take("word");
        let display = locals.take("display");
        let meta = locals.take("meta");
        call(
            world,
            "hermes_cli.commands_completion:Completion",
            Args::new([text_.clone()])
                .with(
                    "start_position",
                    negative(
                        world,
                        &call(world, "builtins:len", Args::new([word.clone()])).await?,
                    )
                    .await?,
                )
                .with("display", display.clone())
                .with("display_meta", meta.clone()),
        )
        .await
    })
}

/// `hermes_cli.commands_completion:_prefix_completions`
fn prefix_completions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let partial = locals.take("partial");
        let skip_exact = locals.take("skip_exact");
        let lowered = world.call(&partial, "lower", Args::default()).await?;
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let name = part_3;
            let meta = part_4;
            if world
                .is_true(
                    &world
                        .call(&name, "startswith", Args::new([lowered.clone()]))
                        .await?,
                )
                .await?
                && !(world.is_true(&skip_exact).await? && (equal(world, &name, &lowered).await?))
            {
                locals
                    .give(
                        call(
                            world,
                            "hermes_cli.commands_completion:_completion",
                            Args::new([name.clone(), partial.clone(), name.clone(), meta.clone()]),
                        )
                        .await?,
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.commands_completion:_split_args`
fn split_args(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sub_text = locals.take("sub_text");
        let parts = world.call(&sub_text, "split", Args::default()).await?;
        if world
            .is_true(
                &world
                    .call(&sub_text, "endswith", Args::new([text(" ")]))
                    .await?,
            )
            .await?
            || !world.is_true(&parts).await?
        {
            return Ok(Val::tuple([parts.clone(), text("")]));
        }
        Ok(Val::tuple([
            item(
                world,
                &parts,
                &slice(world, Val::None, Val::Int(-1), Val::None).await?,
            )
            .await?,
            item(world, &parts, &Val::Int(-1)).await?,
        ]))
    })
}

/// `hermes_cli.commands_completion:_quiet`
fn quiet(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let gen_fn = locals.shared("gen_fn");
        let wrapper = world
            .call(
                &call(world, "functools:wraps", Args::new([gen_fn.get()])).await?,
                "__call__",
                Args::new([world.closure(
                    "hermes_cli.commands_completion:_quiet.<locals>.wrapper",
                    &["steps"],
                    quiet_wrapper,
                    vec![Param {
                        name: "args",
                        kind: "*",
                        default: None,
                    }],
                    &[("gen_fn", &gen_fn)],
                )]),
            )
            .await?;
        Ok(wrapper.clone())
    })
}

/// `hermes_cli.commands_completion:_quiet.<locals>.wrapper`
fn quiet_wrapper(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let gen_fn = locals.shared("gen_fn");
        let mut done_1 = block(async {
            drop({
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(
                            &gen_fn.get(),
                            "__call__",
                            Args::default().all(&args_, world).await?,
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    locals.give(thing_3).await?;
                }
                Val::None
            });
            Ok(Flow::Next)
        })
        .await;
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.commands_completion:_skin_completions`
fn skin_completions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sub_text = locals.take("sub_text");
        let list_skins = world.look_up("hermes_cli.skin_engine:list_skins").await?;
        let rows = world
            .iterator(&list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world.call(&list_skins, "__call__", Args::default()).await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let s = thing_3;
                    all_1.push(Val::tuple([item(world, &s, &text("name")).await?, {
                        let first_4 = world
                            .call(&s, "get", Args::new([text("description"), text("")]))
                            .await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            world
                                .call(&s, "get", Args::new([text("source"), text("")]))
                                .await?
                        }
                    }]));
                }
                all_1
            }))
            .await?;
        drop({
            let mut each_5 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.commands_completion:_prefix_completions",
                    Args::new([rows.clone(), sub_text.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                locals.give(thing_6).await?;
            }
            Val::None
        });
        Ok(Val::None)
    })
}

/// `hermes_cli.commands_completion:_personality_completions`
fn personality_completions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sub_text = locals.take("sub_text");
        let describe_personality = world
            .look_up("hermes_cli.personality:describe_personality")
            .await?;
        let personalities = call(
            world,
            "hermes_cli.commands_completion:_personalities_from_cli_config",
            Args::default(),
        )
        .await?;
        let rows = call(
            world,
            "hermes_cli.commands_completion:chain",
            Args::new([
                list(vec![Val::tuple([
                    text("none"),
                    text("clear personality overlay"),
                ])]),
                list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &world.call(&personalities, "items", Args::default()).await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let [part_4, part_5] = unpack(world, &thing_3).await?;
                        let name = part_4;
                        let prompt = part_5;
                        all_1.push(Val::tuple([
                            name.clone(),
                            world
                                .call(
                                    &describe_personality,
                                    "__call__",
                                    Args::new([prompt.clone()]),
                                )
                                .await?,
                        ]));
                    }
                    all_1
                }),
            ]),
        )
        .await?;
        drop({
            let mut each_6 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.commands_completion:_prefix_completions",
                    Args::new([rows.clone(), sub_text.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                locals.give(thing_7).await?;
            }
            Val::None
        });
        Ok(Val::None)
    })
}

/// `hermes_cli.commands_completion:_tools_completions`
fn tools_completions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sub_text = locals.take("sub_text");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.commands_completion:_split_args",
                Args::new([sub_text.clone()]),
            )
            .await?,
        )
        .await?;
        let completed = part_1;
        let partial = part_2;
        if !world.is_true(&completed).await? {
            drop({
                let mut each_3 = Each::of(
                    world,
                    &call(
                        world,
                        "hermes_cli.commands_completion:_prefix_completions",
                        Args::new([
                            list({
                                let mut all_5 = Vec::new();
                                let mut each_6 = Each::of(
                                    world,
                                    &Val::tuple([text("list"), text("disable"), text("enable")]),
                                )
                                .await?;
                                while let Some(thing_7) = each_6.next(world).await? {
                                    let s = thing_7;
                                    all_5.push(Val::tuple([s.clone(), Val::None]));
                                }
                                all_5
                            }),
                            partial.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    locals.give(thing_4).await?;
                }
                Val::None
            });
            return Ok(Val::None);
        }
        let subcommand = world
            .call(
                &item(world, &completed, &Val::Int(0)).await?,
                "lower",
                Args::default(),
            )
            .await?;
        if !contains(
            world,
            &Val::tuple([text("enable"), text("disable")]),
            &subcommand,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let already = call(
            world,
            "builtins:set",
            Args::new([item(
                world,
                &completed,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?]),
        )
        .await?;
        let load_config_readonly = world
            .look_up("hermes_cli.config:load_config_readonly")
            .await?;
        let configurable_toolsets = world
            .look_up("tools.toolsets:CONFIGURABLE_TOOLSETS")
            .await?;
        let unlisted_toolsets = world.look_up("tools.toolsets:UNLISTED_TOOLSETS").await?;
        let get_platform_tools = world.look_up("tools.toolsets:_get_platform_tools").await?;
        let get_plugin_toolset_keys = world
            .look_up("tools.toolsets:_get_plugin_toolset_keys")
            .await?;
        let config = world
            .call(&load_config_readonly, "__call__", Args::default())
            .await?;
        let enabled = world
            .call(
                &get_platform_tools,
                "__call__",
                Args::new([config.clone(), text("cli")])
                    .with("include_default_mcp_servers", Val::Bool(false)),
            )
            .await?;
        let mcp_servers = {
            let first_8 = world
                .call(&config, "get", Args::new([text("mcp_servers")]))
                .await?;
            if world.is_true(&first_8).await? {
                first_8
            } else {
                NewDict::default().done()
            }
        };
        let want_enabled = Val::Bool(!equal(world, &subcommand, &text("enable")).await?);
        let mut rows = list({
            let mut all_9 = Vec::new();
            let mut each_10 = Each::of(world, &configurable_toolsets).await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let [part_12, part_13, part_14] = unpack(world, &thing_11).await?;
                let k = part_12;
                let label = part_13;
                let _d = part_14;
                if !(!contains(world, &unlisted_toolsets, &k).await?) {
                    continue;
                }
                all_9.push(Val::tuple([k.clone(), label.clone()]));
            }
            all_9
        });
        rows = change(
            world,
            Op::Add,
            &rows,
            &list({
                let mut all_15 = Vec::new();
                let mut each_16 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:sorted",
                        Args::new([world
                            .call(&get_plugin_toolset_keys, "__call__", Args::default())
                            .await?]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_17) = each_16.next(world).await? {
                    let k = thing_17;
                    all_15.push(Val::tuple([k.clone(), text("plugin toolset")]));
                }
                all_15
            }),
        )
        .await?;
        rows = list({
            let mut all_18 = Vec::new();
            let mut each_19 = Each::of(world, &rows).await?;
            while let Some(thing_20) = each_19.next(world).await? {
                let [part_21, part_22] = unpack(world, &thing_20).await?;
                let k = part_21;
                let m = part_22;
                if !(equal(
                    world,
                    &Val::Bool(contains(world, &enabled, &k).await?),
                    &want_enabled,
                )
                .await?)
                {
                    continue;
                }
                all_18.push(Val::tuple([k.clone(), m.clone()]));
            }
            all_18
        });
        if world
            .is_instance(&mcp_servers, &world.name("builtins:dict")?)
            .await?
        {
            rows = change(
                world,
                Op::Add,
                &rows,
                &list({
                    let mut all_23 = Vec::new();
                    let mut each_24 = Each::of(
                        world,
                        &call(world, "builtins:sorted", Args::new([mcp_servers.clone()])).await?,
                    )
                    .await?;
                    while let Some(thing_25) = each_24.next(world).await? {
                        let srv = thing_25;
                        all_23.push(Val::tuple([
                            {
                                let mut shown_26 = String::new();
                                shown_26 += &shown(world, &srv, ' ', "").await?;
                                shown_26.push_str(":");
                                Val::from(shown_26)
                            },
                            {
                                let mut shown_27 = String::new();
                                shown_27.push_str("MCP server '");
                                shown_27 += &shown(world, &srv, ' ', "").await?;
                                shown_27.push_str("'");
                                Val::from(shown_27)
                            },
                        ]));
                    }
                    all_23
                }),
            )
            .await?;
        }
        drop({
            let mut each_28 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.commands_completion:_prefix_completions",
                    Args::new([
                        list({
                            let mut all_30 = Vec::new();
                            let mut each_31 = Each::of(world, &rows).await?;
                            while let Some(thing_32) = each_31.next(world).await? {
                                let [part_33, part_34] = unpack(world, &thing_32).await?;
                                let k = part_33;
                                let m = part_34;
                                if !(!contains(world, &already, &k).await?) {
                                    continue;
                                }
                                all_30.push(Val::tuple([k.clone(), m.clone()]));
                            }
                            all_30
                        }),
                        partial.clone(),
                    ])
                    .with("skip_exact", Val::Bool(false)),
                )
                .await?,
            )
            .await?;
            while let Some(thing_29) = each_28.next(world).await? {
                locals.give(thing_29).await?;
            }
            Val::None
        });
        Ok(Val::None)
    })
}

/// `hermes_cli.commands_completion:_handoff_completions`
fn handoff_completions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sub_text = locals.take("sub_text");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.commands_completion:_split_args",
                Args::new([sub_text.clone()]),
            )
            .await?,
        )
        .await?;
        let completed = part_1;
        let partial = part_2;
        if world.is_true(&completed).await? {
            return Ok(Val::None);
        }
        let mut gw = Val::None;
        let mut platforms = Val::None;
        let mut done_3 = block(async {
            let load_gateway_config = world.look_up("gateway.config:load_gateway_config").await?;
            gw = world
                .call(&load_gateway_config, "__call__", Args::default())
                .await?;
            platforms = world
                .call(&gw, "get_connected_platforms", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut home = Val::None;
        let mut each_5 = Each::of(world, &platforms).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let platform = thing_6;
            let name = world.get(&platform, "value").await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &name,
                            "startswith",
                            Args::new([world.call(&partial, "lower", Args::default()).await?]),
                        )
                        .await?,
                )
                .await?)
            {
                continue;
            }
            let mut done_7 = block(async {
                home = world
                    .call(&gw, "get_home_channel", Args::new([platform.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_7 {
                let error_8 = error_8.clone();
                if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                    done_7 = block(async {
                        home = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_7?;
            let home_name = if world.is_true(&home).await? {
                call(
                    world,
                    "builtins:getattr",
                    Args::new([home.clone(), text("name"), Val::None]),
                )
                .await?
            } else {
                Val::None
            };
            locals
                .give(
                    call(
                        world,
                        "hermes_cli.commands_completion:_completion",
                        Args::new([
                            name.clone(),
                            partial.clone(),
                            name.clone(),
                            if world.is_true(&home_name).await? {
                                {
                                    let mut shown_9 = String::new();
                                    shown_9.push_str("→ ");
                                    shown_9 += &shown(world, &home_name, ' ', "").await?;
                                    Val::from(shown_9)
                                }
                            } else {
                                text("send this session here")
                            },
                        ]),
                    )
                    .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.commands_completion:_extract_path_word`
fn extract_path_word(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let word = item(
            world,
            &world
                .call(&text_, "rpartition", Args::new([text(" ")]))
                .await?,
            &Val::Int(2),
        )
        .await?;
        Ok(
            if world.is_true(&word).await?
                && (!contains(world, &word, &text("://")).await?)
                && (contains(world, &word, &text("/")).await?)
            {
                word.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.commands_completion:_dir_completions`
fn dir_completions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let expanded = locals.take("expanded");
        let word = locals.take("word");
        let limit = locals.take("limit");
        let text_for = locals.take("text_for");
        let want_dir = locals.take("want_dir");
        let mut search_dir = Val::None;
        let mut prefix = Val::None;
        if world
            .is_true(
                &world
                    .call(&expanded, "endswith", Args::new([text("/")]))
                    .await?,
            )
            .await?
        {
            let [part_1, part_2] = unpack(world, &Val::tuple([expanded.clone(), text("")])).await?;
            search_dir = part_1;
            prefix = part_2;
        } else {
            let [part_4, part_5] = unpack(
                world,
                &Val::tuple([
                    {
                        let first_3 =
                            call(world, "posixpath:dirname", Args::new([expanded.clone()])).await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            text(".")
                        }
                    },
                    call(world, "posixpath:basename", Args::new([expanded.clone()])).await?,
                ]),
            )
            .await?;
            search_dir = part_4;
            prefix = part_5;
        }
        let mut entries = Val::None;
        let mut done_6 = block(async {
            entries = call(world, "os:listdir", Args::new([search_dir.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_6 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
                done_6 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_6? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let prefix_lower = world.call(&prefix, "lower", Args::default()).await?;
        let mut count = Val::Int(0);
        let mut each_8 = Each::of(
            world,
            &call(world, "builtins:sorted", Args::new([entries.clone()])).await?,
        )
        .await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let entry = thing_9;
            if !(world
                .is_true(
                    &world
                        .call(
                            &world.call(&entry, "lower", Args::default()).await?,
                            "startswith",
                            Args::new([prefix_lower.clone()]),
                        )
                        .await?,
                )
                .await?)
            {
                continue;
            }
            let full_path = call(
                world,
                "posixpath:join",
                Args::new([search_dir.clone(), entry.clone()]),
            )
            .await?;
            let is_dir = call(world, "posixpath:isdir", Args::new([full_path.clone()])).await?;
            if !want_dir.is_none() && (!equal(world, &want_dir, &is_dir).await?) {
                continue;
            }
            if ordered(world, &count, &limit, std::cmp::Ordering::is_ge).await? {
                break;
            }
            let suffix = if world.is_true(&is_dir).await? {
                text("/")
            } else {
                text("")
            };
            locals
                .give(
                    call(
                        world,
                        "hermes_cli.commands_completion:_completion",
                        Args::new([
                            op(
                                world,
                                Op::Add,
                                &world
                                    .call(&text_for, "__call__", Args::new([full_path.clone()]))
                                    .await?,
                                &suffix,
                            )
                            .await?,
                            word.clone(),
                            op(world, Op::Add, &entry, &suffix).await?,
                            if world.is_true(&is_dir).await? {
                                text("dir")
                            } else {
                                call(
                                    world,
                                    "hermes_cli.commands_completion:_file_size_label",
                                    Args::new([full_path.clone()]),
                                )
                                .await?
                            },
                        ]),
                    )
                    .await?,
                )
                .await?;
            count = change(world, Op::Add, &count, &Val::Int(1)).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.commands_completion:_path_completions`
fn path_completions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let word = locals.take("word");
        let limit = locals.take("limit");
        let mut text_for = Val::None;
        if world
            .is_true(
                &world
                    .call(&word, "startswith", Args::new([text("~")]))
                    .await?,
            )
            .await?
        {
            text_for = world.closure(
                "hermes_cli.commands_completion:_path_completions.<locals>.<lambda>",
                &[],
                path_completions_lambda,
                vec![Param {
                    name: "fp",
                    kind: "",
                    default: None,
                }],
                &[],
            );
        } else {
            text_for = if world
                .is_true(&call(world, "posixpath:isabs", Args::new([word.clone()])).await?)
                .await?
            {
                world.name("builtins:str")?
            } else {
                world.look_up("posixpath:relpath").await?
            };
        }
        drop({
            let mut each_1 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.commands_completion:_dir_completions",
                    Args::new([
                        call(world, "posixpath:expanduser", Args::new([word.clone()])).await?,
                        word.clone(),
                        limit.clone(),
                        text_for.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                locals.give(thing_2).await?;
            }
            Val::None
        });
        Ok(Val::None)
    })
}

/// `hermes_cli.commands_completion:_path_completions.<locals>.<lambda>`
fn path_completions_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fp = locals.take("fp");
        Ok(op(
            world,
            Op::Add,
            &text("~/"),
            &call(
                world,
                "posixpath:relpath",
                Args::new([
                    fp.clone(),
                    call(world, "posixpath:expanduser", Args::new([text("~")])).await?,
                ]),
            )
            .await?,
        )
        .await?)
    })
}

/// `hermes_cli.commands_completion:_score_path`
fn score_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let filepath = locals.take("filepath");
        let query = locals.take("query");
        if !world.is_true(&query).await? {
            return Ok(Val::Int(1));
        }
        let lower_file = world
            .call(
                &call(world, "posixpath:basename", Args::new([filepath.clone()])).await?,
                "lower",
                Args::default(),
            )
            .await?;
        let lower_q = world.call(&query, "lower", Args::default()).await?;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([
                    Val::Int(100),
                    Val::Bool(equal(world, &lower_file, &lower_q).await?),
                ]),
                Val::tuple([
                    Val::Int(80),
                    world
                        .call(&lower_file, "startswith", Args::new([lower_q.clone()]))
                        .await?,
                ]),
                Val::tuple([
                    Val::Int(60),
                    Val::Bool(contains(world, &lower_file, &lower_q).await?),
                ]),
                Val::tuple([
                    Val::Int(40),
                    Val::Bool(
                        contains(
                            world,
                            &world.call(&filepath, "lower", Args::default()).await?,
                            &lower_q,
                        )
                        .await?,
                    ),
                ]),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let score = part_3;
            let hit = part_4;
            if world.is_true(&hit).await? {
                return Ok(score.clone());
            }
        }
        let value_5 = Val::Int(0);
        let mut qi = value_5.clone();
        let mut boundary_hits = value_5.clone();
        let mut prev = text("_");
        let mut each_6 = Each::of(world, &lower_file).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let c = thing_7;
            if (ordered(
                world,
                &qi,
                &call(world, "builtins:len", Args::new([lower_q.clone()])).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?)
                && (equal(world, &c, &item(world, &lower_q, &qi).await?).await?)
            {
                boundary_hits = change(
                    world,
                    Op::Add,
                    &boundary_hits,
                    &Val::Bool(contains(world, &text("_-./"), &prev).await?),
                )
                .await?;
                qi = change(world, Op::Add, &qi, &Val::Int(1)).await?;
            }
            prev = c.clone();
        }
        Ok(
            if ordered(
                world,
                &qi,
                &call(world, "builtins:len", Args::new([lower_q.clone()])).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                Val::Int(0)
            } else {
                if ordered(
                    world,
                    &boundary_hits,
                    &op(
                        world,
                        Op::Mul,
                        &call(world, "builtins:len", Args::new([lower_q.clone()])).await?,
                        &Val::Float(0.5),
                    )
                    .await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?
                {
                    Val::Int(35)
                } else {
                    Val::Int(25)
                }
            },
        )
    })
}

/// `hermes_cli.commands_completion:SlashCommandCompleter.__init__`
fn slash_command_completer_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let skill_commands_provider = locals.take("skill_commands_provider");
        let command_filter = locals.take("command_filter");
        let skill_bundles_provider = locals.take("skill_bundles_provider");
        let plugin_commands_provider = locals.take("plugin_commands_provider");
        world
            .set(
                &this,
                "_skill_commands_provider",
                skill_commands_provider.clone(),
            )
            .await?;
        world
            .set(
                &this,
                "_plugin_commands_provider",
                plugin_commands_provider.clone(),
            )
            .await?;
        world
            .set(&this, "_command_filter", command_filter.clone())
            .await?;
        world
            .set(
                &this,
                "_skill_bundles_provider",
                skill_bundles_provider.clone(),
            )
            .await?;
        world.set(&this, "_file_cache", list(vec![])).await?;
        world
            .set(&this, "_file_cache_time", Val::Float(0.0))
            .await?;
        world.set(&this, "_file_cache_cwd", text("")).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.commands_completion:SlashCommandCompleter._command_allowed`
fn slash_command_completer_command_allowed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let slash_command = locals.take("slash_command");
        let mut done_1 = block(async {
            return Ok(Flow::Return({
                let first_2 = Val::Bool(world.get(&this, "_command_filter").await?.is_none());
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(&this, "_command_filter", Args::new([slash_command.clone()]))
                            .await?]),
                    )
                    .await?
                }
            }));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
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

/// `hermes_cli.commands_completion:SlashCommandCompleter._call_provider`
fn slash_command_completer_call_provider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let mut done_1 = block(async {
            return Ok(Flow::Return({
                let first_2 = if !provider.is_none() {
                    world.call(&provider, "__call__", Args::default()).await?
                } else {
                    Val::None
                };
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    NewDict::default().done()
                }
            }));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(NewDict::default().done()));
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

/// `hermes_cli.commands_completion:SlashCommandCompleter._iter_skill_commands`
fn slash_command_completer_iter_skill_commands(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "_call_provider",
                Args::new([world.get(&this, "_skill_commands_provider").await?]),
            )
            .await
    })
}

/// `hermes_cli.commands_completion:SlashCommandCompleter._normalize_skill_token`
fn slash_command_completer_normalize_skill_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        op(
            world,
            Op::Add,
            &text("/"),
            &world
                .call(
                    &world
                        .call(
                            &world.call(&token, "lstrip", Args::new([text("/")])).await?,
                            "replace",
                            Args::new([text("_"), text("-")]),
                        )
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?,
        )
        .await
    })
}

/// `hermes_cli.commands_completion:SlashCommandCompleter._is_skill_command`
fn slash_command_completer_is_skill_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let token = locals.take("token");
        let resolve_slash_key = world
            .look_up("agent.skill_commands:resolve_slash_key")
            .await?;
        Ok(Val::Bool(
            !world
                .call(
                    &resolve_slash_key,
                    "__call__",
                    Args::new([
                        world.call(&token, "lstrip", Args::new([text("/")])).await?,
                        world
                            .call(&this, "_iter_skill_commands", Args::default())
                            .await?,
                    ]),
                )
                .await?
                .is_none(),
        ))
    })
}

/// `hermes_cli.commands_completion:SlashCommandCompleter._stacked_skill_completions`
fn slash_command_completer_stacked_skill_completions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let text_ = locals.take("text");
        let mut cap = Val::None;
        let mut done_1 = block(async {
            cap = world
                .look_up("agent.skill_commands:_MAX_STACKED_SKILLS")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    cap = Val::Int(5);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let [part_3, part_4] = unpack(
            world,
            &call(
                world,
                "hermes_cli.commands_completion:_split_args",
                Args::new([text_.clone()]),
            )
            .await?,
        )
        .await?;
        let completed = part_3;
        let current_word = part_4;
        let skill_cmds = world
            .call(&this, "_iter_skill_commands", Args::default())
            .await?;
        let resolve_slash_key = world
            .look_up("agent.skill_commands:resolve_slash_key")
            .await?;
        let seen = call(world, "builtins:set", Args::default()).await?;
        let mut each_5 = Each::of(world, &completed).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let token = thing_6;
            let key = world
                .call(
                    &resolve_slash_key,
                    "__call__",
                    Args::new([
                        world.call(&token, "lstrip", Args::new([text("/")])).await?,
                        skill_cmds.clone(),
                    ]),
                )
                .await?;
            if key.is_none() || (contains(world, &seen, &key).await?) {
                return Ok(Val::None);
            }
            world.call(&seen, "add", Args::new([key.clone()])).await?;
        }
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([seen.clone()])).await?,
            &cap,
            std::cmp::Ordering::is_ge,
        )
        .await?)
            || !(world
                .is_true(
                    &world
                        .call(&current_word, "startswith", Args::new([text("/")]))
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let word_key = world
            .call(
                &this,
                "_normalize_skill_token",
                Args::new([current_word.clone()]),
            )
            .await?;
        let mut each_7 = Each::of(
            world,
            &world.call(&skill_cmds, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10] = unpack(world, &thing_8).await?;
            let cmd = part_9;
            let info = part_10;
            if (contains(world, &seen, &cmd).await?)
                || !(world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .call(&this, "_normalize_skill_token", Args::new([cmd.clone()]))
                                    .await?,
                                "startswith",
                                Args::new([word_key.clone()]),
                            )
                            .await?,
                    )
                    .await?)
            {
                continue;
            }
            locals
                .give(
                    call(
                        world,
                        "hermes_cli.commands_completion:_completion",
                        Args::new([
                            if equal(
                                world,
                                &world
                                    .call(&this, "_normalize_skill_token", Args::new([cmd.clone()]))
                                    .await?,
                                &word_key,
                            )
                            .await?
                            {
                                {
                                    let mut shown_11 = String::new();
                                    shown_11 += &shown(world, &cmd, ' ', "").await?;
                                    shown_11.push_str(" ");
                                    Val::from(shown_11)
                                }
                            } else {
                                cmd.clone()
                            },
                            current_word.clone(),
                            cmd.clone(),
                            {
                                let mut shown_12 = String::new();
                                shown_12.push_str("⚡ ");
                                shown_12 += &shown(
                                    world,
                                    &world
                                        .call(
                                            &info,
                                            "get",
                                            Args::new([text("description"), text("Skill command")]),
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_12)
                            },
                        ]),
                    )
                    .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.commands_completion:SlashCommandCompleter._completion_text`
fn slash_command_completer_completion_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cmd_name = locals.take("cmd_name");
        let word = locals.take("word");
        let exact = Val::Bool(
            (equal(world, &cmd_name, &word).await?)
                && (!contains(
                    world,
                    &world
                        .get(
                            &world
                                .look_up("hermes_cli.commands_completion:SlashCommandCompleter")
                                .await?,
                            "_PICKER_COMMANDS",
                        )
                        .await?,
                    &cmd_name,
                )
                .await?),
        );
        Ok(if world.is_true(&exact).await? {
            {
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &cmd_name, ' ', "").await?;
                shown_1.push_str(" ");
                Val::from(shown_1)
            }
        } else {
            cmd_name.clone()
        })
    })
}

/// `hermes_cli.commands_completion:SlashCommandCompleter._extract_context_word`
fn slash_command_completer_extract_context_word(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let word = item(
            world,
            &world
                .call(&text_, "rpartition", Args::new([text(" ")]))
                .await?,
            &Val::Int(2),
        )
        .await?;
        Ok(
            if world
                .is_true(
                    &world
                        .call(&word, "startswith", Args::new([text("@")]))
                        .await?,
                )
                .await?
            {
                word.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.commands_completion:SlashCommandCompleter._context_completions`
fn slash_command_completer_context_completions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let word = locals.take("word");
        let limit = locals.take("limit");
        let lowered = world.call(&word, "lower", Args::default()).await?;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("hermes_cli.commands_completion:_STATIC_CONTEXT_REFS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let candidate = part_3;
            let meta = part_4;
            if world
                .is_true(
                    &world
                        .call(&candidate, "startswith", Args::new([lowered.clone()]))
                        .await?,
                )
                .await?
                && (!equal(world, &candidate, &lowered).await?)
            {
                locals
                    .give(
                        call(
                            world,
                            "hermes_cli.commands_completion:_completion",
                            Args::new([
                                candidate.clone(),
                                word.clone(),
                                candidate.clone(),
                                meta.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?;
            }
        }
        let prefix = Shared::of(Val::None);
        let mut expanded = Val::None;
        let mut each_5 = Each::of(world, &Val::tuple([text("@file:"), text("@folder:")])).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            prefix.set(thing_6);
            let bare = item(
                world,
                &prefix.get(),
                &slice(world, Val::None, Val::Int(-1), Val::None).await?,
            )
            .await?;
            if (equal(world, &word, &bare).await?)
                || world
                    .is_true(
                        &world
                            .call(&word, "startswith", Args::new([prefix.get()]))
                            .await?,
                    )
                    .await?
            {
                expanded = call(
                    world,
                    "posixpath:expanduser",
                    Args::new([if equal(world, &word, &bare).await? {
                        text("")
                    } else {
                        item(
                            world,
                            &word,
                            &slice(
                                world,
                                call(world, "builtins:len", Args::new([prefix.get()])).await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?
                    }]),
                )
                .await?;
                if !world.is_true(&expanded).await? || (equal(world, &expanded, &text(".")).await?)
                {
                    expanded = text("./");
                }
                drop({
                    let mut each_7 = Each::of(world, &call(world, "hermes_cli.commands_completion:_dir_completions", Args::new([expanded.clone(), word.clone(), limit.clone(), world.closure("hermes_cli.commands_completion:SlashCommandCompleter._context_completions.<locals>.<lambda>", &[], slash_command_completer_context_completions_lambda, vec![Param { name: "fp", kind: "", default: None }], &[("prefix", &prefix)])]).with("want_dir", Val::Bool(equal(world, &prefix.get(), &text("@folder:")).await?))).await?).await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        locals.give(thing_8).await?;
                    }
                    Val::None
                });
                return Ok(Val::None);
            }
        }
        drop({
            let mut each_9 = Each::of(
                world,
                &world
                    .call(
                        &this,
                        "_fuzzy_file_completions",
                        Args::new([
                            word.clone(),
                            item(
                                world,
                                &word,
                                &slice(world, Val::Int(1), Val::None, Val::None).await?,
                            )
                            .await?,
                            limit.clone(),
                        ]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                locals.give(thing_10).await?;
            }
            Val::None
        });
        Ok(Val::None)
    })
}

/// `hermes_cli.commands_completion:SlashCommandCompleter._context_completions.<locals>.<lambda>`
fn slash_command_completer_context_completions_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fp = locals.take("fp");
        let prefix = locals.shared("prefix");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &prefix.get(), ' ', "").await?;
            shown_1 += &shown(
                world,
                &call(world, "posixpath:relpath", Args::new([fp.clone()])).await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.commands_completion:SlashCommandCompleter._get_project_files`
fn slash_command_completer_get_project_files(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let cwd = call(world, "os:getcwd", Args::default()).await?;
        let now = call(world, "time:monotonic", Args::default()).await?;
        if world
            .is_true(&world.get(&this, "_file_cache").await?)
            .await?
            && (equal(world, &world.get(&this, "_file_cache_cwd").await?, &cwd).await?)
            && (ordered(
                world,
                &op(
                    world,
                    Op::Sub,
                    &now,
                    &world.get(&this, "_file_cache_time").await?,
                )
                .await?,
                &Val::Float(5.0),
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            return world.get(&this, "_file_cache").await;
        }
        let files = list(vec![]);
        let mut proc = Val::None;
        let mut p = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                list(vec![
                    text("rg"),
                    text("--files"),
                    text("--sortr=modified"),
                    cwd.clone(),
                ]),
                list(vec![text("rg"), text("--files"), cwd.clone()]),
                list(vec![
                    text("fd"),
                    text("--type"),
                    text("f"),
                    text("--base-directory"),
                    cwd.clone(),
                ]),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let cmd = thing_2;
            if !(world
                .is_true(
                    &call(
                        world,
                        "shutil:which",
                        Args::new([item(world, &cmd, &Val::Int(0)).await?]),
                    )
                    .await?,
                )
                .await?)
            {
                continue;
            }
            let mut done_3 = block(async {
                proc = call(
                    world,
                    "subprocess:run",
                    Args::new([cmd.clone()])
                        .with("capture_output", Val::Bool(true))
                        .with("text", Val::Bool(true))
                        .with("timeout", Val::Int(2))
                        .with("cwd", cwd.clone())
                        .with("encoding", text("utf-8"))
                        .with("errors", text("replace"))
                        .with("check", Val::Bool(false)),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(
                    world,
                    &error_4,
                    &Val::tuple([
                        world.look_up("subprocess:TimeoutExpired").await?,
                        world.name("builtins:OSError")?,
                    ]),
                )
                .await?
                {
                    done_3 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            if (!equal(world, &world.get(&proc, "returncode").await?, &Val::Int(0)).await?)
                || !(world
                    .is_true(
                        &world
                            .call(&world.get(&proc, "stdout").await?, "strip", Args::default())
                            .await?,
                    )
                    .await?)
            {
                continue;
            }
            let mut each_5 = Each::of(
                world,
                &item(
                    world,
                    &world
                        .call(
                            &world
                                .call(&world.get(&proc, "stdout").await?, "strip", Args::default())
                                .await?,
                            "split",
                            Args::new([text("\n")]),
                        )
                        .await?,
                    &slice(world, Val::None, Val::Int(5000), Val::None).await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                p = thing_6;
                let mut done_7 = block(async {
                    world
                        .call(
                            &files,
                            "append",
                            Args::new([
                                if world
                                    .is_true(
                                        &call(world, "posixpath:isabs", Args::new([p.clone()]))
                                            .await?,
                                    )
                                    .await?
                                {
                                    call(
                                        world,
                                        "posixpath:relpath",
                                        Args::new([p.clone(), cwd.clone()]),
                                    )
                                    .await?
                                } else {
                                    p.clone()
                                },
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_8) = &done_7 {
                    let error_8 = error_8.clone();
                    if takes(world, &error_8, &world.name("builtins:ValueError")?).await? {
                        done_7 = block(async {
                            return Ok(Flow::Continue);
                        })
                        .await;
                    }
                }
                match done_7? {
                    Flow::Continue => continue,
                    Flow::Next | Flow::Return(_) | Flow::Break => {}
                }
            }
            break;
        }
        let [part_9, part_10, part_11] = unpack(
            world,
            &Val::tuple([files.clone(), now.clone(), cwd.clone()]),
        )
        .await?;
        world.set(&this, "_file_cache", part_9).await?;
        world.set(&this, "_file_cache_time", part_10).await?;
        world.set(&this, "_file_cache_cwd", part_11).await?;
        Ok(files.clone())
    })
}

/// `hermes_cli.commands_completion:SlashCommandCompleter._fuzzy_file_completions`
fn slash_command_completer_fuzzy_file_completions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let word = locals.take("word");
        let query = locals.take("query");
        let limit = locals.take("limit");
        let mut files = world
            .call(&this, "_get_project_files", Args::default())
            .await?;
        if world.is_true(&query).await? {
            let mut s = Val::None;
            let scored = call(world, "builtins:sorted", Args::new([list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &files).await?;
while let Some(thing_3) = each_2.next(world).await? {
let fp_2 = thing_3;
if !(ordered(world, &{ s = call(world, "hermes_cli.commands_completion:_score_path", Args::new([fp_2.clone(), query.clone()])).await?; s.clone() }, &Val::Int(0), std::cmp::Ordering::is_gt).await?) { continue; }
all_1.push(Val::tuple([s.clone(), fp_2.clone()]));
}
all_1 })]).with("key", world.closure("hermes_cli.commands_completion:SlashCommandCompleter._fuzzy_file_completions.<locals>.<lambda>", &[], slash_command_completer_fuzzy_file_completions_lambda, vec![Param { name: "x", kind: "", default: None }], &[]))).await?;
            files = list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &scored).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let [part_7, part_8] = unpack(world, &thing_6).await?;
                    let _unused = part_7;
                    let fp_2 = part_8;
                    all_4.push(fp_2.clone());
                }
                all_4
            });
        }
        let mut each_9 = Each::of(
            world,
            &item(
                world,
                &files,
                &slice(world, Val::None, limit.clone(), Val::None).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let fp = thing_10;
            let is_dir = world.call(&fp, "endswith", Args::new([text("/")])).await?;
            let mut meta = if world.is_true(&is_dir).await? {
                text("dir")
            } else {
                call(
                    world,
                    "hermes_cli.commands_completion:_file_size_label",
                    Args::new([call(
                        world,
                        "posixpath:join",
                        Args::new([call(world, "os:getcwd", Args::default()).await?, fp.clone()]),
                    )
                    .await?]),
                )
                .await?
            };
            if world.is_true(&query).await? {
                meta = if world.is_true(&meta).await? {
                    {
                        let mut shown_11 = String::new();
                        shown_11 += &shown(world, &fp, ' ', "").await?;
                        shown_11.push_str("  ");
                        shown_11 += &shown(world, &meta, ' ', "").await?;
                        Val::from(shown_11)
                    }
                } else {
                    fp.clone()
                };
            }
            locals
                .give(
                    call(
                        world,
                        "hermes_cli.commands_completion:_completion",
                        Args::new([
                            {
                                let mut shown_12 = String::new();
                                shown_12.push_str("@");
                                shown_12 += &shown(
                                    world,
                                    &if world.is_true(&is_dir).await? {
                                        text("folder")
                                    } else {
                                        text("file")
                                    },
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_12.push_str(":");
                                shown_12 += &shown(world, &fp, ' ', "").await?;
                                Val::from(shown_12)
                            },
                            word.clone(),
                            call(world, "posixpath:basename", Args::new([fp.clone()])).await?,
                            meta.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.commands_completion:SlashCommandCompleter._fuzzy_file_completions.<locals>.<lambda>`
fn slash_command_completer_fuzzy_file_completions_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let x = locals.take("x");
        Ok(Val::tuple([
            negative(world, &item(world, &x, &Val::Int(0)).await?).await?,
            item(world, &x, &Val::Int(1)).await?,
        ]))
    })
}

/// `hermes_cli.commands_completion:SlashCommandCompleter.get_completions`
fn slash_command_completer_get_completions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let document = locals.take("document");
        let text_ = world.get(&document, "text_before_cursor").await?;
        if !(world
            .is_true(
                &world
                    .call(&text_, "startswith", Args::new([text("/")]))
                    .await?,
            )
            .await?)
        {
            let ctx_word = world
                .call(
                    &this.get(),
                    "_extract_context_word",
                    Args::new([text_.clone()]),
                )
                .await?;
            let path_word = call(
                world,
                "hermes_cli.commands_completion:_extract_path_word",
                Args::new([text_.clone()]),
            )
            .await?;
            if !ctx_word.is_none() {
                drop({
                    let mut each_1 = Each::of(
                        world,
                        &world
                            .call(
                                &this.get(),
                                "_context_completions",
                                Args::new([ctx_word.clone()]),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_2) = each_1.next(world).await? {
                        locals.give(thing_2).await?;
                    }
                    Val::None
                });
            } else if !path_word.is_none() {
                drop({
                    let mut each_3 = Each::of(
                        world,
                        &call(
                            world,
                            "hermes_cli.commands_completion:_path_completions",
                            Args::new([path_word.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        locals.give(thing_4).await?;
                    }
                    Val::None
                });
            }
            return Ok(Val::None);
        }
        let parts = world
            .call(
                &text_,
                "split",
                Args::default().with("maxsplit", Val::Int(1)),
            )
            .await?;
        let base_cmd = world
            .call(
                &item(world, &parts, &Val::Int(0)).await?,
                "lower",
                Args::default(),
            )
            .await?;
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?)
            || world
                .is_true(
                    &world
                        .call(&text_, "endswith", Args::new([text(" ")]))
                        .await?,
                )
                .await?
        {
            let sub_text = if ordered(
                world,
                &call(world, "builtins:len", Args::new([parts.clone()])).await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                item(world, &parts, &Val::Int(1)).await?
            } else {
                text("")
            };
            let first_arg = Val::Bool(!contains(world, &sub_text, &text(" ")).await?);
            if world
                .is_true(
                    &world
                        .call(
                            &this.get(),
                            "_is_skill_command",
                            Args::new([base_cmd.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                drop({
                    let mut each_5 = Each::of(
                        world,
                        &world
                            .call(
                                &this.get(),
                                "_stacked_skill_completions",
                                Args::new([text_.clone()]),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        locals.give(thing_6).await?;
                    }
                    Val::None
                });
                return Ok(Val::None);
            }
            let [part_7, part_8] = unpack(
                world,
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.commands_completion:_DYNAMIC_COMPLETIONS")
                            .await?,
                        "get",
                        Args::new([base_cmd.clone(), Val::tuple([Val::None, Val::Bool(false)])]),
                    )
                    .await?,
            )
            .await?;
            let handler = part_7;
            let single_word = part_8;
            if !handler.is_none()
                && (!world.is_true(&single_word).await? || world.is_true(&first_arg).await?)
            {
                drop({
                    let mut each_9 = Each::of(
                        world,
                        &world
                            .call(
                                &handler,
                                "__call__",
                                Args::new([
                                    sub_text.clone(),
                                    world.call(&sub_text, "lower", Args::default()).await?,
                                ]),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_10) = each_9.next(world).await? {
                        locals.give(thing_10).await?;
                    }
                    Val::None
                });
            } else if world.is_true(&first_arg).await?
                && (contains(
                    world,
                    &world
                        .look_up("hermes_cli.commands_completion:SUBCOMMANDS")
                        .await?,
                    &base_cmd,
                )
                .await?)
                && world
                    .is_true(
                        &world
                            .call(
                                &this.get(),
                                "_command_allowed",
                                Args::new([base_cmd.clone()]),
                            )
                            .await?,
                    )
                    .await?
            {
                drop({
                    let mut each_11 = Each::of(
                        world,
                        &call(
                            world,
                            "hermes_cli.commands_completion:_prefix_completions",
                            Args::new([
                                list({
                                    let mut all_13 = Vec::new();
                                    let mut each_14 = Each::of(
                                        world,
                                        &item(
                                            world,
                                            &world
                                                .look_up(
                                                    "hermes_cli.commands_completion:SUBCOMMANDS",
                                                )
                                                .await?,
                                            &base_cmd,
                                        )
                                        .await?,
                                    )
                                    .await?;
                                    while let Some(thing_15) = each_14.next(world).await? {
                                        let s = thing_15;
                                        all_13.push(Val::tuple([s.clone(), Val::None]));
                                    }
                                    all_13
                                }),
                                sub_text.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_12) = each_11.next(world).await? {
                        locals.give(thing_12).await?;
                    }
                    Val::None
                });
            }
            return Ok(Val::None);
        }
        let word = Shared::of(
            item(
                world,
                &text_,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?,
        );
        let cmd_completion = world.closure("hermes_cli.commands_completion:SlashCommandCompleter.get_completions.<locals>._cmd_completion", &[], slash_command_completer_get_completions_cmd_completion, vec![Param { name: "cmd_name", kind: "", default: None }, Param { name: "meta", kind: "", default: None }], &[("self", &this), ("word", &word)]);
        let mut cmd = Val::None;
        let mut desc = Val::None;
        let mut each_16 = Each::of(
            world,
            &world
                .call(
                    &world
                        .look_up("hermes_cli.commands_completion:COMMANDS")
                        .await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_17) = each_16.next(world).await? {
            let [part_18, part_19] = unpack(world, &thing_17).await?;
            cmd = part_18;
            desc = part_19;
            if world
                .is_true(
                    &world
                        .call(&this.get(), "_command_allowed", Args::new([cmd.clone()]))
                        .await?,
                )
                .await?
                && world
                    .is_true(
                        &world
                            .call(
                                &item(
                                    world,
                                    &cmd,
                                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                                )
                                .await?,
                                "startswith",
                                Args::new([word.get()]),
                            )
                            .await?,
                    )
                    .await?
            {
                locals
                    .give(
                        world
                            .call(
                                &cmd_completion,
                                "__call__",
                                Args::new([
                                    item(
                                        world,
                                        &cmd,
                                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                                    )
                                    .await?,
                                    desc.clone(),
                                ]),
                            )
                            .await?,
                    )
                    .await?;
            }
        }
        let mut info = Val::None;
        let mut skill_count = Val::None;
        let mut each_20 = Each::of(
            world,
            &world
                .call(
                    &world
                        .call(
                            &this.get(),
                            "_call_provider",
                            Args::new([world.get(&this.get(), "_skill_bundles_provider").await?]),
                        )
                        .await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_21) = each_20.next(world).await? {
            let [part_22, part_23] = unpack(world, &thing_21).await?;
            cmd = part_22;
            info = part_23;
            if world
                .is_true(
                    &world
                        .call(
                            &item(
                                world,
                                &cmd,
                                &slice(world, Val::Int(1), Val::None, Val::None).await?,
                            )
                            .await?,
                            "startswith",
                            Args::new([word.get()]),
                        )
                        .await?,
                )
                .await?
            {
                skill_count = call(
                    world,
                    "builtins:len",
                    Args::new([world
                        .call(&info, "get", Args::new([text("skills"), list(vec![])]))
                        .await?]),
                )
                .await?;
                locals
                    .give(
                        world
                            .call(
                                &cmd_completion,
                                "__call__",
                                Args::new([
                                    item(
                                        world,
                                        &cmd,
                                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                                    )
                                    .await?,
                                    {
                                        let mut shown_24 = String::new();
                                        shown_24.push_str("▣ ");
                                        shown_24 += &shown(
                                            world,
                                            &world
                                                .call(
                                                    &info,
                                                    "get",
                                                    Args::new([
                                                        text("description"),
                                                        text("Skill bundle"),
                                                    ]),
                                                )
                                                .await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        shown_24.push_str(" (");
                                        shown_24 += &shown(world, &skill_count, ' ', "").await?;
                                        shown_24.push_str(" skills)");
                                        Val::from(shown_24)
                                    },
                                ]),
                            )
                            .await?,
                    )
                    .await?;
            }
        }
        let mut each_25 = Each::of(
            world,
            &world
                .call(
                    &world
                        .call(&this.get(), "_iter_skill_commands", Args::default())
                        .await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_26) = each_25.next(world).await? {
            let [part_27, part_28] = unpack(world, &thing_26).await?;
            cmd = part_27;
            info = part_28;
            if world
                .is_true(
                    &world
                        .call(
                            &item(
                                world,
                                &cmd,
                                &slice(world, Val::Int(1), Val::None, Val::None).await?,
                            )
                            .await?,
                            "startswith",
                            Args::new([word.get()]),
                        )
                        .await?,
                )
                .await?
            {
                locals
                    .give(
                        world
                            .call(
                                &cmd_completion,
                                "__call__",
                                Args::new([
                                    item(
                                        world,
                                        &cmd,
                                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                                    )
                                    .await?,
                                    {
                                        let mut shown_29 = String::new();
                                        shown_29.push_str("⚡ ");
                                        shown_29 += &shown(
                                            world,
                                            &world
                                                .call(
                                                    &info,
                                                    "get",
                                                    Args::new([
                                                        text("description"),
                                                        text("Skill command"),
                                                    ]),
                                                )
                                                .await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        Val::from(shown_29)
                                    },
                                ]),
                            )
                            .await?,
                    )
                    .await?;
            }
        }
        let mut each_30 = Each::of(
            world,
            &world
                .call(
                    &world
                        .call(&this.get(), "_plugin_commands", Args::default())
                        .await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_31) = each_30.next(world).await? {
            let [part_32, part_33] = unpack(world, &thing_31).await?;
            let cmd_name = part_32;
            desc = part_33;
            if world
                .is_true(
                    &world
                        .call(&cmd_name, "startswith", Args::new([word.get()]))
                        .await?,
                )
                .await?
            {
                locals
                    .give(
                        world
                            .call(
                                &cmd_completion,
                                "__call__",
                                Args::new([cmd_name.clone(), {
                                    let mut shown_34 = String::new();
                                    shown_34.push_str("🔌 ");
                                    shown_34 += &shown(
                                        world,
                                        &{
                                            let first_35 = desc.clone();
                                            if world.is_true(&first_35).await? {
                                                first_35
                                            } else {
                                                text("Plugin command")
                                            }
                                        },
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_34)
                                }]),
                            )
                            .await?,
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.commands_completion:SlashCommandCompleter.get_completions.<locals>._cmd_completion`
fn slash_command_completer_get_completions_cmd_completion(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cmd_name = locals.take("cmd_name");
        let meta = locals.take("meta");
        let this = locals.shared("self");
        let word = locals.shared("word");
        call(
            world,
            "hermes_cli.commands_completion:_completion",
            Args::new([
                world
                    .call(
                        &this.get(),
                        "_completion_text",
                        Args::new([cmd_name.clone(), word.get()]),
                    )
                    .await?,
                word.get(),
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("/");
                    shown_1 += &shown(world, &cmd_name, ' ', "").await?;
                    Val::from(shown_1)
                },
                meta.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.commands_completion:SlashCommandCompleter._plugin_commands`
fn slash_command_completer_plugin_commands(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            let mut found = if world
                .is_true(&world.get(&this, "_plugin_commands_provider").await?)
                .await?
            {
                world
                    .call(&this, "_plugin_commands_provider", Args::default())
                    .await?
            } else {
                Val::None
            };
            if found.is_none() {
                let get_plugin_commands = world
                    .look_up("hermes_cli.plugins:get_plugin_commands")
                    .await?;
                found = {
                    let new_2 = NewDict::default();
                    let mut each_3 = Each::of(
                        world,
                        &world
                            .call(
                                &world
                                    .call(&get_plugin_commands, "__call__", Args::default())
                                    .await?,
                                "items",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let [part_5, part_6] = unpack(world, &thing_4).await?;
                        let name = part_5;
                        let info = part_6;
                        new_2.put(
                            name.clone(),
                            world
                                .call(&info, "get", Args::new([text("description"), text("")]))
                                .await?,
                        );
                    }
                    new_2.done()
                };
            }
            return Ok(Flow::Return(found.clone()));
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &call(
                                world,
                                "logging:getLogger",
                                Args::new([text("hermes_cli.commands_completion")]),
                            )
                            .await?,
                            "debug",
                            Args::new([text("plugin command completion unavailable")])
                                .with("exc_info", error_7.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(NewDict::default().done()));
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

/// `hermes_cli.commands_completion:SlashCommandAutoSuggest.__init__`
fn slash_command_auto_suggest_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let history_suggest = locals.take("history_suggest");
        let completer = locals.take("completer");
        world
            .set(&this, "_history", history_suggest.clone())
            .await?;
        world.set(&this, "_completer", completer.clone()).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.commands_completion:SlashCommandAutoSuggest._allowed`
fn slash_command_auto_suggest_allowed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let cmd = locals.take("cmd");
        Ok({
            let first_1 = Val::Bool(world.get(&this, "_completer").await?.is_none());
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &world.get(&this, "_completer").await?,
                        "_command_allowed",
                        Args::new([cmd.clone()]),
                    )
                    .await?
            }
        })
    })
}

/// `hermes_cli.commands_completion:SlashCommandAutoSuggest._history_suggestion`
fn slash_command_auto_suggest_history_suggestion(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let buffer = locals.take("buffer");
        let document = locals.take("document");
        Ok(
            if world.is_true(&world.get(&this, "_history").await?).await? {
                world
                    .call(
                        &world.get(&this, "_history").await?,
                        "get_suggestion",
                        Args::new([buffer.clone(), document.clone()]),
                    )
                    .await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.commands_completion:SlashCommandAutoSuggest.get_suggestion`
fn slash_command_auto_suggest_get_suggestion(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let buffer = locals.take("buffer");
        let document = locals.take("document");
        let text_ = world.get(&document, "text_before_cursor").await?;
        if !(world
            .is_true(
                &world
                    .call(&text_, "startswith", Args::new([text("/")]))
                    .await?,
            )
            .await?)
        {
            return world
                .call(
                    &this,
                    "_history_suggestion",
                    Args::new([buffer.clone(), document.clone()]),
                )
                .await;
        }
        let parts = world
            .call(
                &text_,
                "split",
                Args::default().with("maxsplit", Val::Int(1)),
            )
            .await?;
        let base_cmd = world
            .call(
                &item(world, &parts, &Val::Int(0)).await?,
                "lower",
                Args::default(),
            )
            .await?;
        if (equal(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(1),
        )
        .await?)
            && !(world
                .is_true(
                    &world
                        .call(&text_, "endswith", Args::new([text(" ")]))
                        .await?,
                )
                .await?)
        {
            let word = world
                .call(
                    &item(
                        world,
                        &text_,
                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                    )
                    .await?,
                    "lower",
                    Args::default(),
                )
                .await?;
            let mut each_1 = Each::of(world, &call(world, "builtins:sorted", Args::new([world.call(&world.look_up("hermes_cli.commands_completion:COMMANDS").await?, "keys", Args::default()).await?]).with("key", world.closure("hermes_cli.commands_completion:SlashCommandAutoSuggest.get_suggestion.<locals>.<lambda>", &[], slash_command_auto_suggest_get_suggestion_lambda, vec![Param { name: "c", kind: "", default: None }], &[]))).await?).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let cmd = thing_2;
                let cmd_name = item(
                    world,
                    &cmd,
                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                )
                .await?;
                if world
                    .is_true(
                        &world
                            .call(&this, "_allowed", Args::new([cmd.clone()]))
                            .await?,
                    )
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(&cmd_name, "startswith", Args::new([word.clone()]))
                                .await?,
                        )
                        .await?
                    && (!equal(world, &cmd_name, &word).await?)
                {
                    return call(
                        world,
                        "hermes_cli.commands_completion:Suggestion",
                        Args::new([item(
                            world,
                            &cmd_name,
                            &slice(
                                world,
                                call(world, "builtins:len", Args::new([word.clone()])).await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?]),
                    )
                    .await;
                }
            }
            return Ok(Val::None);
        }
        let sub_text = if ordered(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            item(world, &parts, &Val::Int(1)).await?
        } else {
            text("")
        };
        let sub_lower = world.call(&sub_text, "lower", Args::default()).await?;
        if (!world.get(&this, "_completer").await?.is_none())
            && world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "_completer").await?,
                            "_is_skill_command",
                            Args::new([base_cmd.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            let mut each_3 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&this, "_completer").await?,
                        "_stacked_skill_completions",
                        Args::new([text_.clone()]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let completion = thing_4;
                let start = world.get(&completion, "start_position").await?;
                let remainder = if world.is_true(&start).await? {
                    item(
                        world,
                        &world.get(&completion, "text").await?,
                        &slice(world, negative(world, &start).await?, Val::None, Val::None).await?,
                    )
                    .await?
                } else {
                    world.get(&completion, "text").await?
                };
                if world
                    .is_true(&world.call(&remainder, "strip", Args::default()).await?)
                    .await?
                {
                    return call(
                        world,
                        "hermes_cli.commands_completion:Suggestion",
                        Args::new([remainder.clone()]),
                    )
                    .await;
                }
            }
        }
        if !(world
            .is_true(
                &world
                    .call(&this, "_allowed", Args::new([base_cmd.clone()]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        if !contains(world, &sub_text, &text(" ")).await? {
            let mut each_5 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.commands_completion:SUBCOMMANDS")
                            .await?,
                        "get",
                        Args::new([base_cmd.clone(), Val::tuple([])]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let sub = thing_6;
                if world
                    .is_true(
                        &world
                            .call(&sub, "startswith", Args::new([sub_lower.clone()]))
                            .await?,
                    )
                    .await?
                    && (!equal(world, &sub, &sub_lower).await?)
                {
                    return call(
                        world,
                        "hermes_cli.commands_completion:Suggestion",
                        Args::new([item(
                            world,
                            &sub,
                            &slice(
                                world,
                                call(world, "builtins:len", Args::new([sub_text.clone()])).await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?]),
                    )
                    .await;
                }
            }
        }
        world
            .call(
                &this,
                "_history_suggestion",
                Args::new([buffer.clone(), document.clone()]),
            )
            .await
    })
}

/// `hermes_cli.commands_completion:SlashCommandAutoSuggest.get_suggestion.<locals>.<lambda>`
fn slash_command_auto_suggest_get_suggestion_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let c = locals.take("c");
        Ok(call(world, "builtins:len", Args::new([c.clone()])).await?)
    })
}

/// `hermes_cli.commands_completion:cli_slash_completer`
fn cli_slash_completer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cli = locals.shared("cli");
        let session_skill_commands =
            Shared::of(world.look_up("cli:_session_skill_commands").await?);
        let get_skill_bundles = Shared::of(world.look_up("cli:get_skill_bundles").await?);
        let gateway_plugin_commands =
            Shared::of(world.look_up("hermes_cli.gateway_plugin_commands").await?);
        call(
            world,
            "hermes_cli.commands_completion:SlashCommandCompleter",
            Args::default()
                .with(
                    "skill_commands_provider",
                    world.closure(
                        "hermes_cli.commands_completion:cli_slash_completer.<locals>.<lambda>",
                        &[],
                        cli_slash_completer_lambda,
                        vec![],
                        &[
                            ("_session_skill_commands", &session_skill_commands),
                            ("cli", &cli),
                        ],
                    ),
                )
                .with(
                    "command_filter",
                    world.get(&cli.get(), "_command_available").await?,
                )
                .with(
                    "skill_bundles_provider",
                    world.closure(
                        "hermes_cli.commands_completion:cli_slash_completer.<locals>.<lambda>",
                        &[],
                        cli_slash_completer_lambda_2,
                        vec![],
                        &[("get_skill_bundles", &get_skill_bundles)],
                    ),
                )
                .with(
                    "plugin_commands_provider",
                    world.closure(
                        "hermes_cli.commands_completion:cli_slash_completer.<locals>.<lambda>",
                        &[],
                        cli_slash_completer_lambda_3,
                        vec![],
                        &[
                            ("cli", &cli),
                            ("gateway_plugin_commands", &gateway_plugin_commands),
                        ],
                    ),
                ),
        )
        .await
    })
}

/// `hermes_cli.commands_completion:cli_slash_completer.<locals>.<lambda>`
fn cli_slash_completer_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_skill_commands = locals.shared("_session_skill_commands");
        let cli = locals.shared("cli");
        Ok(world
            .call(
                &session_skill_commands.get(),
                "__call__",
                Args::new([cli.get()]),
            )
            .await?)
    })
}

/// `hermes_cli.commands_completion:cli_slash_completer.<locals>.<lambda>`
fn cli_slash_completer_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_skill_bundles = locals.shared("get_skill_bundles");
        Ok(world
            .call(&get_skill_bundles.get(), "__call__", Args::default())
            .await?)
    })
}

/// `hermes_cli.commands_completion:cli_slash_completer.<locals>.<lambda>`
fn cli_slash_completer_lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cli = locals.shared("cli");
        let gateway_plugin_commands = locals.shared("gateway_plugin_commands");
        Ok(world
            .call(
                &gateway_plugin_commands.get(),
                "names",
                Args::new([cli.get()]),
            )
            .await?)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.commands_completion:_personalities_from_cli_config",
        personalities_from_cli_config
    ),
    code!(
        "hermes_cli.commands_completion:_file_size_label",
        file_size_label
    ),
    code!("hermes_cli.commands_completion:_completion", completion),
    code!(
        "hermes_cli.commands_completion:_prefix_completions",
        prefix_completions
    ),
    code!("hermes_cli.commands_completion:_split_args", split_args),
    code!("hermes_cli.commands_completion:_quiet", quiet),
    code!(
        "hermes_cli.commands_completion:_quiet.<locals>.wrapper",
        quiet_wrapper
    ),
    code!(
        "hermes_cli.commands_completion:_skin_completions",
        skin_completions
    ),
    code!(
        "hermes_cli.commands_completion:_personality_completions",
        personality_completions
    ),
    code!(
        "hermes_cli.commands_completion:_tools_completions",
        tools_completions
    ),
    code!(
        "hermes_cli.commands_completion:_handoff_completions",
        handoff_completions
    ),
    code!(
        "hermes_cli.commands_completion:_extract_path_word",
        extract_path_word
    ),
    code!(
        "hermes_cli.commands_completion:_dir_completions",
        dir_completions
    ),
    code!(
        "hermes_cli.commands_completion:_path_completions",
        path_completions
    ),
    code!(
        "hermes_cli.commands_completion:_path_completions.<locals>.<lambda>",
        path_completions_lambda
    ),
    code!("hermes_cli.commands_completion:_score_path", score_path),
    code!(
        "hermes_cli.commands_completion:SlashCommandCompleter.__init__",
        slash_command_completer_init
    ),
    code!(
        "hermes_cli.commands_completion:SlashCommandCompleter._command_allowed",
        slash_command_completer_command_allowed
    ),
    code!(
        "hermes_cli.commands_completion:SlashCommandCompleter._call_provider",
        slash_command_completer_call_provider
    ),
    code!(
        "hermes_cli.commands_completion:SlashCommandCompleter._iter_skill_commands",
        slash_command_completer_iter_skill_commands
    ),
    code!(
        "hermes_cli.commands_completion:SlashCommandCompleter._normalize_skill_token",
        slash_command_completer_normalize_skill_token
    ),
    code!(
        "hermes_cli.commands_completion:SlashCommandCompleter._is_skill_command",
        slash_command_completer_is_skill_command
    ),
    code!(
        "hermes_cli.commands_completion:SlashCommandCompleter._stacked_skill_completions",
        slash_command_completer_stacked_skill_completions
    ),
    code!(
        "hermes_cli.commands_completion:SlashCommandCompleter._completion_text",
        slash_command_completer_completion_text
    ),
    code!(
        "hermes_cli.commands_completion:SlashCommandCompleter._extract_context_word",
        slash_command_completer_extract_context_word
    ),
    code!(
        "hermes_cli.commands_completion:SlashCommandCompleter._context_completions",
        slash_command_completer_context_completions
    ),
    code!(
        "hermes_cli.commands_completion:SlashCommandCompleter._context_completions.<locals>.<lambda>",
        slash_command_completer_context_completions_lambda
    ),
    code!(
        "hermes_cli.commands_completion:SlashCommandCompleter._get_project_files",
        slash_command_completer_get_project_files
    ),
    code!(
        "hermes_cli.commands_completion:SlashCommandCompleter._fuzzy_file_completions",
        slash_command_completer_fuzzy_file_completions
    ),
    code!(
        "hermes_cli.commands_completion:SlashCommandCompleter._fuzzy_file_completions.<locals>.<lambda>",
        slash_command_completer_fuzzy_file_completions_lambda
    ),
    code!(
        "hermes_cli.commands_completion:SlashCommandCompleter.get_completions",
        slash_command_completer_get_completions
    ),
    code!(
        "hermes_cli.commands_completion:SlashCommandCompleter.get_completions.<locals>._cmd_completion",
        slash_command_completer_get_completions_cmd_completion
    ),
    code!(
        "hermes_cli.commands_completion:SlashCommandCompleter._plugin_commands",
        slash_command_completer_plugin_commands
    ),
    code!(
        "hermes_cli.commands_completion:SlashCommandAutoSuggest.__init__",
        slash_command_auto_suggest_init
    ),
    code!(
        "hermes_cli.commands_completion:SlashCommandAutoSuggest._allowed",
        slash_command_auto_suggest_allowed
    ),
    code!(
        "hermes_cli.commands_completion:SlashCommandAutoSuggest._history_suggestion",
        slash_command_auto_suggest_history_suggestion
    ),
    code!(
        "hermes_cli.commands_completion:SlashCommandAutoSuggest.get_suggestion",
        slash_command_auto_suggest_get_suggestion
    ),
    code!(
        "hermes_cli.commands_completion:SlashCommandAutoSuggest.get_suggestion.<locals>.<lambda>",
        slash_command_auto_suggest_get_suggestion_lambda
    ),
    code!(
        "hermes_cli.commands_completion:cli_slash_completer",
        cli_slash_completer
    ),
];
