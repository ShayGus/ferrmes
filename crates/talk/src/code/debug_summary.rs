//! `hermes_cli.debug_summary` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.debug_summary:_guarded`
fn guarded(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fn_ = locals.take("fn");
        let default = locals.take("default");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world.call(&fn_, "__call__", Args::default()).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.debug_summary:logger").await?,
                            "debug",
                            Args::new([text("debug summary field failed")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(default.clone()));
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

/// `hermes_cli.debug_summary:_hermes_version`
fn hermes_version(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_version_info = world
            .look_up("hermes_cli.version_info:get_version_info")
            .await?;
        world
            .get(
                &world
                    .call(&get_version_info, "__call__", Args::default())
                    .await?,
                "derived_version",
            )
            .await
    })
}

/// `hermes_cli.debug_summary:_install_kind`
fn install_kind(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let detect_install_method = world
            .look_up("hermes_cli.config:detect_install_method")
            .await?;
        world
            .call(&detect_install_method, "__call__", Args::default())
            .await
    })
}

/// `hermes_cli.debug_summary:_platform_names`
fn platform_names(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let load_gateway_config = world.look_up("gateway.config:load_gateway_config").await?;
        let core_ships_platform = world
            .look_up("gateway.platform_registry:core_ships_platform")
            .await?;
        let connected = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .call(&load_gateway_config, "__call__", Args::default())
                            .await?,
                        "get_connected_platforms",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                all_1.push(
                    call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&p, "value").await?]),
                    )
                    .await?,
                );
            }
            all_1
        });
        let names = call(
            world,
            "builtins:sorted",
            Args::new([list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &connected).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let name = thing_6;
                    if !(world
                        .is_true(
                            &world
                                .call(&core_ships_platform, "__call__", Args::new([name.clone()]))
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_4.push(name.clone());
                }
                all_4
            })]),
        )
        .await?;
        let custom = op(
            world,
            Op::Sub,
            &call(world, "builtins:len", Args::new([connected.clone()])).await?,
            &call(world, "builtins:len", Args::new([names.clone()])).await?,
        )
        .await?;
        Ok({
            let first_7 = world
                .call(
                    &text(", "),
                    "join",
                    Args::new([op(
                        world,
                        Op::Add,
                        &names,
                        &if world.is_true(&custom).await? {
                            list(vec![{
                                let mut shown_8 = String::new();
                                shown_8.push_str("+");
                                shown_8 += &shown(world, &custom, ' ', "").await?;
                                shown_8.push_str(" custom");
                                Val::from(shown_8)
                            }])
                        } else {
                            list(vec![])
                        },
                    )
                    .await?]),
                )
                .await?;
            if world.is_true(&first_7).await? {
                first_7
            } else {
                text("none")
            }
        })
    })
}

/// `hermes_cli.debug_summary:_toolset_names`
fn toolset_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw_config = locals.take("raw_config");
        let toolsets = world.look_up("tools.toolsets:TOOLSETS").await?;
        let configured = world
            .call(&raw_config, "get", Args::new([text("toolsets")]))
            .await?;
        if !(world
            .is_instance(&configured, &world.name("builtins:list")?)
            .await?)
        {
            return Ok(text("(default)"));
        }
        let known = call(
            world,
            "builtins:sorted",
            Args::new([set(world, {
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &configured).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let n = thing_3;
                    if !(world.is_instance(&n, &world.name("builtins:str")?).await?
                        && (contains(world, &toolsets, &n).await?))
                    {
                        continue;
                    }
                    all_1.push(call(world, "builtins:str", Args::new([n.clone()])).await?);
                }
                all_1
            })
            .await?]),
        )
        .await?;
        let custom = op(
            world,
            Op::Sub,
            &call(world, "builtins:len", Args::new([configured.clone()])).await?,
            &call(
                world,
                "builtins:sum",
                Args::new([list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(world, &configured).await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let n = thing_6;
                        if !(world.is_instance(&n, &world.name("builtins:str")?).await?
                            && (contains(world, &toolsets, &n).await?))
                        {
                            continue;
                        }
                        all_4.push(Val::Int(1));
                    }
                    all_4
                })]),
            )
            .await?,
        )
        .await?;
        let parts = op(
            world,
            Op::Add,
            &known,
            &if world.is_true(&custom).await? {
                list(vec![{
                    let mut shown_7 = String::new();
                    shown_7.push_str("+");
                    shown_7 += &shown(world, &custom, ' ', "").await?;
                    shown_7.push_str(" custom");
                    Val::from(shown_7)
                }])
            } else {
                list(vec![])
            },
        )
        .await?;
        Ok({
            let first_8 = world
                .call(&text(", "), "join", Args::new([parts.clone()]))
                .await?;
            if world.is_true(&first_8).await? {
                first_8
            } else {
                text("none")
            }
        })
    })
}

/// `hermes_cli.debug_summary:_config_shape`
fn config_shape(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let schema = locals.take("schema");
        let depth = locals.take("depth");
        let lines = list(vec![]);
        let indent = op(
            world,
            Op::Mul,
            &text("  "),
            &op(world, Op::Add, &depth, &Val::Int(1)).await?,
        )
        .await?;
        let mut unknown_ = Val::Int(0);
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(world, &raw).await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let k = thing_5;
                        if !(world.is_instance(&k, &world.name("builtins:str")?).await?) {
                            continue;
                        }
                        all_3.push(k.clone());
                    }
                    all_3
                })]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            if !contains(world, &schema, &key).await? {
                unknown_ = change(world, Op::Add, &unknown_, &Val::Int(1)).await?;
                continue;
            }
            let [part_6, part_7] = unpack(
                world,
                &Val::tuple([
                    item(world, &raw, &key).await?,
                    item(world, &schema, &key).await?,
                ]),
            )
            .await?;
            let value = part_6;
            let default = part_7;
            if world
                .is_instance(&value, &world.name("builtins:dict")?)
                .await?
                && world
                    .is_instance(&default, &world.name("builtins:dict")?)
                    .await?
                && world.is_true(&default).await?
                && (ordered(
                    world,
                    &depth,
                    &world
                        .look_up("hermes_cli.debug_summary:_MAX_SHAPE_DEPTH")
                        .await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([{
                            let mut shown_8 = String::new();
                            shown_8 += &shown(world, &indent, ' ', "").await?;
                            shown_8 += &shown(world, &key, ' ', "").await?;
                            shown_8.push_str(":");
                            Val::from(shown_8)
                        }]),
                    )
                    .await?;
                world
                    .call(
                        &lines,
                        "extend",
                        Args::new([call(
                            world,
                            "hermes_cli.debug_summary:_config_shape",
                            Args::new([
                                value.clone(),
                                default.clone(),
                                op(world, Op::Add, &depth, &Val::Int(1)).await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?;
            } else if world
                .is_instance(&value, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([{
                            let mut shown_9 = String::new();
                            shown_9 += &shown(world, &indent, ' ', "").await?;
                            shown_9 += &shown(world, &key, ' ', "").await?;
                            shown_9.push_str(": {");
                            shown_9 += &shown(
                                world,
                                &call(world, "builtins:len", Args::new([value.clone()])).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_9.push_str(" entries}");
                            Val::from(shown_9)
                        }]),
                    )
                    .await?;
            } else if world
                .is_instance(&value, &world.name("builtins:list")?)
                .await?
            {
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([{
                            let mut shown_10 = String::new();
                            shown_10 += &shown(world, &indent, ' ', "").await?;
                            shown_10 += &shown(world, &key, ' ', "").await?;
                            shown_10.push_str(": [");
                            shown_10 += &shown(
                                world,
                                &call(world, "builtins:len", Args::new([value.clone()])).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_10.push_str(" items]");
                            Val::from(shown_10)
                        }]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([{
                            let mut shown_11 = String::new();
                            shown_11 += &shown(world, &indent, ' ', "").await?;
                            shown_11 += &shown(world, &key, ' ', "").await?;
                            Val::from(shown_11)
                        }]),
                    )
                    .await?;
            }
        }
        unknown_ = change(
            world,
            Op::Add,
            &unknown_,
            &call(
                world,
                "builtins:sum",
                Args::new([list({
                    let mut all_12 = Vec::new();
                    let mut each_13 = Each::of(world, &raw).await?;
                    while let Some(thing_14) = each_13.next(world).await? {
                        let k = thing_14;
                        if !(!(world.is_instance(&k, &world.name("builtins:str")?).await?)) {
                            continue;
                        }
                        all_12.push(Val::Int(1));
                    }
                    all_12
                })]),
            )
            .await?,
        )
        .await?;
        if world.is_true(&unknown_).await? {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_15 = String::new();
                        shown_15 += &shown(world, &indent, ' ', "").await?;
                        shown_15.push_str("(+");
                        shown_15 += &shown(world, &unknown_, ' ', "").await?;
                        shown_15.push_str(" other keys)");
                        Val::from(shown_15)
                    }]),
                )
                .await?;
        }
        Ok(lines.clone())
    })
}

/// `hermes_cli.debug_summary:_resolve_module`
fn resolve_module(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let segments = Shared::of(world.call(&name, "split", Args::new([text(".")])).await?);
        if !contains(
            world,
            &world
                .look_up("hermes_cli.debug_summary:_KNOWN_LOGGER_ROOTS")
                .await?,
            &item(world, &segments.get(), &Val::Int(0)).await?,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let spec = call(
            world,
            "hermes_cli.debug_summary:_guarded",
            Args::new([
                world.closure(
                    "hermes_cli.debug_summary:_resolve_module.<locals>.<lambda>",
                    &[],
                    resolve_module_lambda,
                    vec![],
                    &[("segments", &segments)],
                ),
                Val::None,
            ]),
        )
        .await?;
        let mut dirs = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &{
                let first_4 = call(
                    world,
                    "builtins:getattr",
                    Args::new([spec.clone(), text("submodule_search_locations"), Val::None]),
                )
                .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    list(vec![])
                }
            })
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let d = thing_3;
                all_1.push(
                    call(
                        world,
                        "hermes_cli.debug_summary:Path",
                        Args::new([d.clone()]),
                    )
                    .await?,
                );
            }
            all_1
        });
        let origin = call(
            world,
            "builtins:getattr",
            Args::new([spec.clone(), text("origin"), Val::None]),
        )
        .await?;
        let mut source = if world.is_true(&origin).await?
            && world
                .is_true(
                    &world
                        .call(&origin, "endswith", Args::new([text(".py")]))
                        .await?,
                )
                .await?
        {
            call(
                world,
                "hermes_cli.debug_summary:Path",
                Args::new([origin.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        let roots = {
            let first_5 = call(
                world,
                "builtins:tuple",
                Args::new([list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(world, &dirs).await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let d = thing_8;
                        all_6.push(world.call(&d, "resolve", Args::default()).await?);
                    }
                    all_6
                })]),
            )
            .await?;
            if world.is_true(&first_5).await? {
                first_5
            } else {
                if world.is_true(&source).await? {
                    Val::tuple([world
                        .get(
                            &world.call(&source, "resolve", Args::default()).await?,
                            "parent",
                        )
                        .await?])
                } else {
                    Val::tuple([])
                }
            }
        };
        let kept = list(vec![item(world, &segments.get(), &Val::Int(0)).await?]);
        let mut each_9 = Each::of(
            world,
            &item(
                world,
                &segments.get(),
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let seg = thing_10;
            let hit = if world.is_true(&seg).await? {
                {
                    let mut found_11 = None;
                    let mut each_13 = Each::of(world, &dirs).await?;
                    'search_12: while let Some(thing_14) = each_13.next(world).await? {
                        let d = thing_14;
                        if !(world
                            .is_true(
                                &world
                                    .call(
                                        &op(world, Op::Div, &d, &seg).await?,
                                        "is_dir",
                                        Args::default(),
                                    )
                                    .await?,
                            )
                            .await?
                            || world
                                .is_true(
                                    &world
                                        .call(
                                            &op(world, Op::Div, &d, &{
                                                let mut shown_15 = String::new();
                                                shown_15 += &shown(world, &seg, ' ', "").await?;
                                                shown_15.push_str(".py");
                                                Val::from(shown_15)
                                            })
                                            .await?,
                                            "is_file",
                                            Args::default(),
                                        )
                                        .await?,
                                )
                                .await?)
                        {
                            continue;
                        }
                        found_11 = Some(op(world, Op::Div, &d, &seg).await?);
                        break 'search_12;
                    }
                    match found_11 {
                        Some(found_11) => found_11,
                        None => Val::None,
                    }
                }
            } else {
                Val::None
            };
            if !world.is_true(&hit).await? {
                return Ok(Val::tuple([
                    op(
                        world,
                        Op::Add,
                        &world
                            .call(&text("."), "join", Args::new([kept.clone()]))
                            .await?,
                        &text(".*"),
                    )
                    .await?,
                    Val::None,
                ]));
            }
            world
                .call(&kept, "append", Args::new([seg.clone()]))
                .await?;
            dirs = if world
                .is_true(&world.call(&hit, "is_dir", Args::default()).await?)
                .await?
            {
                list(vec![hit.clone()])
            } else {
                list(vec![])
            };
            source = if world
                .is_true(&world.call(&hit, "is_dir", Args::default()).await?)
                .await?
            {
                op(world, Op::Div, &hit, &text("__init__.py")).await?
            } else {
                world
                    .call(
                        &hit,
                        "with_name",
                        Args::new([{
                            let mut shown_16 = String::new();
                            shown_16 += &shown(world, &seg, ' ', "").await?;
                            shown_16.push_str(".py");
                            Val::from(shown_16)
                        }]),
                    )
                    .await?
            };
        }
        Ok(Val::tuple([
            world
                .call(&text("."), "join", Args::new([kept.clone()]))
                .await?,
            if world.is_true(&source).await?
                && world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.debug_summary:_contained",
                            Args::new([source.clone(), roots.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                source.clone()
            } else {
                Val::None
            },
        ]))
    })
}

/// `hermes_cli.debug_summary:_resolve_module.<locals>.<lambda>`
fn resolve_module_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let segments = locals.shared("segments");
        Ok(call(
            world,
            "importlib.util:find_spec",
            Args::new([item(world, &segments.get(), &Val::Int(0)).await?]),
        )
        .await?)
    })
}

/// `hermes_cli.debug_summary:_contained`
fn contained(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let roots = locals.take("roots");
        let real = world.call(&path, "resolve", Args::default()).await?;
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &roots).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let root = thing_4;
                if world
                    .is_true(
                        &world
                            .call(&real, "is_relative_to", Args::new([root.clone()]))
                            .await?,
                    )
                    .await?
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `hermes_cli.debug_summary:_module_path`
fn module_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let resolved = call(
            world,
            "hermes_cli.debug_summary:_resolve_module",
            Args::new([name.clone()]),
        )
        .await?;
        Ok(if world.is_true(&resolved).await? {
            item(world, &resolved, &Val::Int(0)).await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.debug_summary:_module_names`
fn module_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let text_ = call(
            world,
            "hermes_cli.debug_summary:_source_text",
            Args::new([source.clone()]),
        )
        .await?;
        let names = call(
            world,
            "builtins:set",
            Args::new([call(
                world,
                "re:findall",
                Args::new([text("[A-Za-z_]\\w*"), text_.clone()]),
            )
            .await?]),
        )
        .await?;
        let package = Val::tuple([world
            .get(
                &world.call(&source, "resolve", Args::default()).await?,
                "parent",
            )
            .await?]);
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "re:findall",
                Args::new([
                    text("^from \\.(\\w+) import \\*"),
                    text_.clone(),
                    world.look_up("re:MULTILINE").await?,
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let star = thing_2;
            let sibling = world
                .call(
                    &source,
                    "with_name",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3 += &shown(world, &star, ' ', "").await?;
                        shown_3.push_str(".py");
                        Val::from(shown_3)
                    }]),
                )
                .await?;
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.debug_summary:_contained",
                        Args::new([sibling.clone(), package.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &names,
                        "update",
                        Args::new([call(
                            world,
                            "re:findall",
                            Args::new([
                                text("[A-Za-z_]\\w*"),
                                call(
                                    world,
                                    "hermes_cli.debug_summary:_source_text",
                                    Args::new([sibling.clone()]),
                                )
                                .await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        call(world, "builtins:frozenset", Args::new([names.clone()])).await
    })
}

/// `hermes_cli.debug_summary:_source_text`
fn source_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.shared("path");
        call(
            world,
            "hermes_cli.debug_summary:_guarded",
            Args::new([
                world.closure(
                    "hermes_cli.debug_summary:_source_text.<locals>.<lambda>",
                    &[],
                    source_text_lambda,
                    vec![],
                    &[("path", &path)],
                ),
                text(""),
            ]),
        )
        .await
    })
}

/// `hermes_cli.debug_summary:_source_text.<locals>.<lambda>`
fn source_text_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.shared("path");
        Ok(world
            .call(
                &path.get(),
                "read_text",
                Args::default()
                    .with("encoding", text("utf-8-sig"))
                    .with("errors", text("replace")),
            )
            .await?)
    })
}

/// `hermes_cli.debug_summary:_logger_label`
fn logger_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.debug_summary:_module_path",
                Args::new([name.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("(other)")
            }
        })
    })
}

/// `hermes_cli.debug_summary:_exception_label`
fn exception_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        let [part_1, part_2, part_3] = unpack(
            world,
            &world
                .call(&token, "rpartition", Args::new([text(".")]))
                .await?,
        )
        .await?;
        let prefix = part_1;
        let _unused = part_2;
        let cls = part_3;
        let resolved = if world.is_true(&prefix).await? {
            call(
                world,
                "hermes_cli.debug_summary:_resolve_module",
                Args::new([prefix.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        if world.is_true(&resolved).await?
            && (!item(world, &resolved, &Val::Int(1)).await?.is_none())
            && (contains(
                world,
                &call(
                    world,
                    "hermes_cli.debug_summary:_module_names",
                    Args::new([item(world, &resolved, &Val::Int(1)).await?]),
                )
                .await?,
                &cls,
            )
            .await?)
        {
            return Ok(token.clone());
        }
        let builtin = call(
            world,
            "builtins:getattr",
            Args::new([world.look_up("builtins").await?, cls.clone(), Val::None]),
        )
        .await?;
        Ok(
            if world
                .is_instance(&builtin, &world.name("builtins:type")?)
                .await?
                && world
                    .is_true(
                        &call(
                            world,
                            "builtins:issubclass",
                            Args::new([builtin.clone(), world.name("builtins:BaseException")?]),
                        )
                        .await?,
                    )
                    .await?
            {
                cls.clone()
            } else {
                text("(other)")
            },
        )
    })
}

/// `hermes_cli.debug_summary:_log_counts`
fn log_counts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let by_logger = call(world, "hermes_cli.debug_summary:Counter", Args::default()).await?;
        let exceptions = call(world, "hermes_cli.debug_summary:Counter", Args::default()).await?;
        let statuses = call(world, "hermes_cli.debug_summary:Counter", Args::default()).await?;
        let lines = world.call(&text_, "splitlines", Args::default()).await?;
        let mut each_1 = Each::of(world, &lines).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            let m = world
                .call(
                    &world
                        .look_up("hermes_cli.debug_summary:_LOG_LINE_RE")
                        .await?,
                    "match",
                    Args::new([line.clone()]),
                )
                .await?;
            if world.is_true(&m).await? {
                let own_3 = by_logger.clone();
                let index_4 = Val::tuple([
                    world.call(&m, "group", Args::new([text("level")])).await?,
                    call(
                        world,
                        "hermes_cli.debug_summary:_logger_label",
                        Args::new([world.call(&m, "group", Args::new([text("logger")])).await?]),
                    )
                    .await?,
                ]);
                let new = change(
                    world,
                    Op::Add,
                    &item(world, &own_3, &index_4).await?,
                    &Val::Int(1),
                )
                .await?;
                put_item(world, &own_3, &index_4, new).await?;
            } else if !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.debug_summary:_TRACEBACK_TAIL_RE")
                                .await?,
                            "match",
                            Args::new([line.clone()]),
                        )
                        .await?,
                )
                .await?)
            {
                continue;
            }
            world
                .call(
                    &exceptions,
                    "update",
                    Args::new([set(world, {
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(
                            world,
                            &world
                                .call(
                                    &world
                                        .look_up("hermes_cli.debug_summary:_EXC_NAME_RE")
                                        .await?,
                                    "findall",
                                    Args::new([line.clone()]),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let t = thing_7;
                            all_5.push(
                                call(
                                    world,
                                    "hermes_cli.debug_summary:_exception_label",
                                    Args::new([t.clone()]),
                                )
                                .await?,
                            );
                        }
                        all_5
                    })
                    .await?]),
                )
                .await?;
            world
                .call(
                    &statuses,
                    "update",
                    Args::new([call(
                        world,
                        "builtins:set",
                        Args::new([world
                            .call(
                                &world
                                    .look_up("hermes_cli.debug_summary:_HTTP_STATUS_RE")
                                    .await?,
                                "findall",
                                Args::new([line.clone()]),
                            )
                            .await?]),
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(Val::tuple([
            by_logger.clone(),
            exceptions.clone(),
            statuses.clone(),
            call(world, "builtins:len", Args::new([lines.clone()])).await?,
        ]))
    })
}

/// `hermes_cli.debug_summary:_log_section`
fn log_section(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let log_lines = locals.take("log_lines");
        let report_logs = world.look_up("hermes_cli.debug:_REPORT_LOGS").await?;
        let capture_log_snapshot = world
            .look_up("hermes_cli.debug:_capture_log_snapshot")
            .await?;
        let log_files = world.look_up("hermes_cli.logs:LOG_FILES").await?;
        let mut out = list(vec![
            text(""),
            text("logs (counts from the recent tail; no line text):"),
        ]);
        let by_logger = call(world, "hermes_cli.debug_summary:Counter", Args::default()).await?;
        let exceptions = call(world, "hermes_cli.debug_summary:Counter", Args::default()).await?;
        let statuses = call(world, "hermes_cli.debug_summary:Counter", Args::default()).await?;
        let mut level = Val::None;
        let mut _logger = Val::None;
        let mut n = Val::None;
        let mut each_1 = Each::of(world, &report_logs).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            let snap = world
                .call(
                    &capture_log_snapshot,
                    "__call__",
                    Args::new([name.clone()]).with("tail_lines", log_lines.clone()),
                )
                .await?;
            let filename = world
                .call(
                    &log_files,
                    "get",
                    Args::new([name.clone(), {
                        let mut shown_3 = String::new();
                        shown_3 += &shown(world, &name, ' ', "").await?;
                        shown_3.push_str(".log");
                        Val::from(shown_3)
                    }]),
                )
                .await?;
            if world.get(&snap, "full_text").await?.is_none() {
                world
                    .call(
                        &out,
                        "append",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("  ");
                            shown_4 += &shown(world, &filename, ' ', "<28").await?;
                            shown_4.push_str(" absent or empty");
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
                continue;
            }
            let [part_5, part_6, part_7, part_8] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.debug_summary:_log_counts",
                    Args::new([world.get(&snap, "tail_text").await?]),
                )
                .await?,
            )
            .await?;
            let loggers = part_5;
            let excs = part_6;
            let codes = part_7;
            let scanned = part_8;
            let levels = call(world, "hermes_cli.debug_summary:Counter", Args::default()).await?;
            let mut each_9 = Each::of(
                world,
                &world.call(&loggers, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let [part_11, part_12] = unpack(world, &thing_10).await?;
                let [part_13, part_14] = unpack(world, &part_11).await?;
                level = part_13;
                _logger = part_14;
                n = part_12;
                let own_15 = levels.clone();
                let index_16 = level.clone();
                let new =
                    change(world, Op::Add, &item(world, &own_15, &index_16).await?, &n).await?;
                put_item(world, &own_15, &index_16, new).await?;
            }
            let summary = {
                let first_17 = world
                    .call(
                        &text(", "),
                        "join",
                        Args::new([list({
                            let mut all_18 = Vec::new();
                            let mut each_19 = Each::of(
                                world,
                                &Val::tuple([text("WARNING"), text("ERROR"), text("CRITICAL")]),
                            )
                            .await?;
                            while let Some(thing_20) = each_19.next(world).await? {
                                let lvl = thing_20;
                                if !(world.is_true(&item(world, &levels, &lvl).await?).await?) {
                                    continue;
                                }
                                all_18.push({
                                    let mut shown_21 = String::new();
                                    shown_21 += &shown(world, &lvl, ' ', "").await?;
                                    shown_21.push_str(" ");
                                    shown_21 +=
                                        &shown(world, &item(world, &levels, &lvl).await?, ' ', "")
                                            .await?;
                                    Val::from(shown_21)
                                });
                            }
                            all_18
                        })]),
                    )
                    .await?;
                if world.is_true(&first_17).await? {
                    first_17
                } else {
                    text("no warnings/errors")
                }
            };
            world
                .call(
                    &out,
                    "append",
                    Args::new([{
                        let mut shown_22 = String::new();
                        shown_22.push_str("  ");
                        shown_22 += &shown(world, &filename, ' ', "<28").await?;
                        shown_22.push_str(" ");
                        shown_22 += &shown(world, &scanned, ' ', "").await?;
                        shown_22.push_str(" lines scanned; ");
                        shown_22 += &shown(world, &summary, ' ', "").await?;
                        Val::from(shown_22)
                    }]),
                )
                .await?;
            world
                .call(&by_logger, "update", Args::new([loggers.clone()]))
                .await?;
            world
                .call(&exceptions, "update", Args::new([excs.clone()]))
                .await?;
            world
                .call(&statuses, "update", Args::new([codes.clone()]))
                .await?;
        }
        out = change(
            world,
            Op::Add,
            &out,
            &list(vec![text(""), text("warnings/errors by logger:")]),
        )
        .await?;
        out = change(world, Op::Add, &out, &{
            let first_23 = list({
                let mut all_24 = Vec::new();
                let mut each_25 = Each::of(
                    world,
                    &world
                        .call(
                            &by_logger,
                            "most_common",
                            Args::new([world.look_up("hermes_cli.debug_summary:_TOP_N").await?]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_26) = each_25.next(world).await? {
                    let [part_27, part_28] = unpack(world, &thing_26).await?;
                    let [part_29, part_30] = unpack(world, &part_27).await?;
                    let level_2 = part_29;
                    let logger = part_30;
                    let n_2 = part_28;
                    all_24.push({
                        let mut shown_31 = String::new();
                        shown_31.push_str("  ");
                        shown_31 += &shown(world, &level_2, ' ', "<8").await?;
                        shown_31.push_str(" ");
                        shown_31 += &shown(world, &logger, ' ', "<48").await?;
                        shown_31.push_str(" x");
                        shown_31 += &shown(world, &n_2, ' ', "").await?;
                        Val::from(shown_31)
                    });
                }
                all_24
            });
            if world.is_true(&first_23).await? {
                first_23
            } else {
                list(vec![text("  none")])
            }
        })
        .await?;
        out = change(
            world,
            Op::Add,
            &out,
            &list(vec![
                text(""),
                text("exception classes (lines mentioning):"),
            ]),
        )
        .await?;
        out = change(world, Op::Add, &out, &{
            let first_32 = list({
                let mut all_33 = Vec::new();
                let mut each_34 = Each::of(
                    world,
                    &world
                        .call(
                            &exceptions,
                            "most_common",
                            Args::new([world.look_up("hermes_cli.debug_summary:_TOP_N").await?]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_35) = each_34.next(world).await? {
                    let [part_36, part_37] = unpack(world, &thing_35).await?;
                    let name_2 = part_36;
                    let n_2 = part_37;
                    all_33.push({
                        let mut shown_38 = String::new();
                        shown_38.push_str("  ");
                        shown_38 += &shown(world, &name_2, ' ', "<56").await?;
                        shown_38.push_str(" x");
                        shown_38 += &shown(world, &n_2, ' ', "").await?;
                        Val::from(shown_38)
                    });
                }
                all_33
            });
            if world.is_true(&first_32).await? {
                first_32
            } else {
                list(vec![text("  none")])
            }
        })
        .await?;
        out = change(
            world,
            Op::Add,
            &out,
            &list(vec![
                text(""),
                text("http status codes (lines mentioning):"),
            ]),
        )
        .await?;
        out = change(world, Op::Add, &out, &{
            let first_39 = list({
                let mut all_40 = Vec::new();
                let mut each_41 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:sorted",
                        Args::new([world.call(&statuses, "items", Args::default()).await?]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_42) = each_41.next(world).await? {
                    let [part_43, part_44] = unpack(world, &thing_42).await?;
                    let code_ = part_43;
                    let n_2 = part_44;
                    all_40.push({
                        let mut shown_45 = String::new();
                        shown_45.push_str("  ");
                        shown_45 += &shown(world, &code_, ' ', "").await?;
                        shown_45.push_str("  x");
                        shown_45 += &shown(world, &n_2, ' ', "").await?;
                        Val::from(shown_45)
                    });
                }
                all_40
            });
            if world.is_true(&first_39).await? {
                first_39
            } else {
                list(vec![text("  none")])
            }
        })
        .await?;
        Ok(out.clone())
    })
}

/// `hermes_cli.debug_summary:collect_public_summary`
fn collect_public_summary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let log_lines = locals.take("log_lines");
        let read_raw_config = world.look_up("hermes_cli.config:read_raw_config").await?;
        let default_config = world
            .look_up("hermes_cli.config_defaults:DEFAULT_CONFIG")
            .await?;
        let raw_config = Shared::of(
            call(
                world,
                "hermes_cli.debug_summary:_guarded",
                Args::new([read_raw_config.clone(), NewDict::default().done()]),
            )
            .await?,
        );
        raw_config.set(
            if world
                .is_instance(&raw_config.get(), &world.name("builtins:dict")?)
                .await?
            {
                raw_config.get()
            } else {
                NewDict::default().done()
            },
        );
        let lines = list({
            let mut all_1 = Vec::new();
            all_1.push(text("--- hermes debug summary ---"));
            all_1.push({
                let mut shown_2 = String::new();
                shown_2.push_str("hermes:        ");
                shown_2 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.debug_summary:_guarded",
                        Args::new([world
                            .look_up("hermes_cli.debug_summary:_hermes_version")
                            .await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_2)
            });
            all_1.push({
                let mut shown_3 = String::new();
                shown_3.push_str("python:        ");
                shown_3 += &shown(
                    world,
                    &item(
                        world,
                        &call(world, "sys:version.split", Args::default()).await?,
                        &Val::Int(0),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_3)
            });
            all_1.push({
                let mut shown_4 = String::new();
                shown_4.push_str("os:            ");
                shown_4 += &shown(
                    world,
                    &call(world, "platform:system", Args::default()).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_4.push_str(" ");
                shown_4 += &shown(
                    world,
                    &call(world, "platform:release", Args::default()).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_4.push_str(" ");
                shown_4 += &shown(
                    world,
                    &call(world, "platform:machine", Args::default()).await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_4)
            });
            all_1.push({
                let mut shown_5 = String::new();
                shown_5.push_str("install_kind:  ");
                shown_5 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.debug_summary:_guarded",
                        Args::new([world
                            .look_up("hermes_cli.debug_summary:_install_kind")
                            .await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_5)
            });
            all_1.push({
                let mut shown_6 = String::new();
                shown_6.push_str("platforms:     ");
                shown_6 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.debug_summary:_guarded",
                        Args::new([world
                            .look_up("hermes_cli.debug_summary:_platform_names")
                            .await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_6)
            });
            all_1.push({
                let mut shown_7 = String::new();
                shown_7.push_str("toolsets:      ");
                shown_7 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.debug_summary:_guarded",
                        Args::new([world.closure(
                            "hermes_cli.debug_summary:collect_public_summary.<locals>.<lambda>",
                            &[],
                            collect_public_summary_lambda,
                            vec![],
                            &[("raw_config", &raw_config)],
                        )]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_7)
            });
            all_1.push(text(""));
            all_1.push(text("config.yaml keys (no values):"));
            all_1.extend(
                world
                    .items(&{
                        let first_8 = call(
                            world,
                            "hermes_cli.debug_summary:_config_shape",
                            Args::new([raw_config.get(), default_config.clone()]),
                        )
                        .await?;
                        if world.is_true(&first_8).await? {
                            first_8
                        } else {
                            list(vec![text("  (empty or missing)")])
                        }
                    })
                    .await?,
            );
            all_1.extend(
                world
                    .items(
                        &call(
                            world,
                            "hermes_cli.debug_summary:_log_section",
                            Args::new([log_lines.clone()]),
                        )
                        .await?,
                    )
                    .await?,
            );
            all_1.push(text("--- end summary ---"));
            all_1
        });
        op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &world
                    .look_up("hermes_cli.debug_summary:PUBLIC_SUMMARY_BANNER")
                    .await?,
                &world
                    .call(&text("\n"), "join", Args::new([lines.clone()]))
                    .await?,
            )
            .await?,
            &text("\n"),
        )
        .await
    })
}

/// `hermes_cli.debug_summary:collect_public_summary.<locals>.<lambda>`
fn collect_public_summary_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw_config = locals.shared("raw_config");
        Ok(call(
            world,
            "hermes_cli.debug_summary:_toolset_names",
            Args::new([raw_config.get()]),
        )
        .await?)
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.debug_summary:_guarded", guarded),
    code!("hermes_cli.debug_summary:_hermes_version", hermes_version),
    code!("hermes_cli.debug_summary:_install_kind", install_kind),
    code!("hermes_cli.debug_summary:_platform_names", platform_names),
    code!("hermes_cli.debug_summary:_toolset_names", toolset_names),
    code!("hermes_cli.debug_summary:_config_shape", config_shape),
    code!("hermes_cli.debug_summary:_resolve_module", resolve_module),
    code!(
        "hermes_cli.debug_summary:_resolve_module.<locals>.<lambda>",
        resolve_module_lambda
    ),
    code!("hermes_cli.debug_summary:_contained", contained),
    code!("hermes_cli.debug_summary:_module_path", module_path),
    code!("hermes_cli.debug_summary:_module_names", module_names),
    code!("hermes_cli.debug_summary:_source_text", source_text),
    code!(
        "hermes_cli.debug_summary:_source_text.<locals>.<lambda>",
        source_text_lambda
    ),
    code!("hermes_cli.debug_summary:_logger_label", logger_label),
    code!("hermes_cli.debug_summary:_exception_label", exception_label),
    code!("hermes_cli.debug_summary:_log_counts", log_counts),
    code!("hermes_cli.debug_summary:_log_section", log_section),
    code!(
        "hermes_cli.debug_summary:collect_public_summary",
        collect_public_summary
    ),
    code!(
        "hermes_cli.debug_summary:collect_public_summary.<locals>.<lambda>",
        collect_public_summary_lambda
    ),
];
