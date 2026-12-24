//! `bots.roster_probe` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `bots.roster_probe:strip_legacy_protocol`
fn strip_legacy_protocol(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        Ok(
            if contains(
                world,
                &text_,
                &world.look_up("bots.roster_probe:_PROTOCOL_HEADING").await?,
            )
            .await?
            {
                op(
                    world,
                    Op::Add,
                    &world
                        .call(
                            &world
                                .call(
                                    &world
                                        .look_up("bots.roster_probe:_LEGACY_PROTOCOL_RE")
                                        .await?,
                                    "sub",
                                    Args::new([text("\n"), text_.clone()]),
                                )
                                .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    &text("\n"),
                )
                .await?
            } else {
                text_.clone()
            },
        )
    })
}

/// `bots.roster_probe:_resolve_home`
fn resolve_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        call(
            world,
            "bots.roster_probe:Path",
            Args::new([if world.is_true(&home).await? {
                call(world, "builtins:str", Args::new([home.clone()])).await?
            } else {
                call(world, "bots.roster_probe:_default_home", Args::default()).await?
            }]),
        )
        .await
    })
}

/// `bots.roster_probe:_swallow`
fn swallow(mut locals: Locals) -> BoxFuture<'static, Result> {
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

/// `bots.roster_probe:_profile_name`
fn profile_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        Ok({
            let first_1 = call(
                world,
                "bots.roster_probe:profile_layout_name",
                Args::new([home.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("default")
            }
        })
    })
}

/// `bots.roster_probe:_profile_for_handle`
fn profile_for_handle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let handle = locals.take("handle");
        let names = locals.take("names");
        Ok(
            if (equal(world, &handle, &text("hermes")).await?)
                && (!contains(world, &names, &text("hermes")).await?)
            {
                text("default")
            } else {
                handle.clone()
            },
        )
    })
}

/// `bots.roster_probe:_read_yaml_dict`
fn read_yaml_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.shared("path");
        let needle = locals.shared("needle");
        let load = world.closure(
            "bots.roster_probe:_read_yaml_dict.<locals>._load",
            &[],
            read_yaml_dict_load,
            vec![],
            &[("needle", &needle), ("path", &path)],
        );
        call(
            world,
            "bots.roster_probe:_swallow",
            Args::new([load.clone(), Val::None]),
        )
        .await
    })
}

/// `bots.roster_probe:_read_yaml_dict.<locals>._load`
fn read_yaml_dict_load(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let needle = locals.shared("needle");
        let path = locals.shared("path");
        if !(world
            .is_true(&world.call(&path.get(), "is_file", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let raw = world
            .call(
                &path.get(),
                "read_text",
                Args::default()
                    .with("encoding", text("utf-8-sig"))
                    .with("errors", text("replace")),
            )
            .await?;
        if !needle.get().is_none() && (!contains(world, &raw, &needle.get()).await?) {
            return Ok(Val::None);
        }
        let yaml = world.look_up("hermes_yaml").await?;
        let data = world
            .call(&yaml, "safe_load", Args::new([raw.clone()]))
            .await?;
        Ok(
            if world
                .is_instance(&data, &world.name("builtins:dict")?)
                .await?
            {
                data.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `bots.roster_probe:_bots_meta`
fn bots_meta(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let ui_meta = if world.is_true(&data).await? {
            world
                .call(&data, "get", Args::new([text("ui_meta")]))
                .await?
        } else {
            Val::None
        };
        let bots = if world
            .is_instance(&ui_meta, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&ui_meta, "get", Args::new([text("hermes-bots")]))
                .await?
        } else {
            Val::None
        };
        Ok(
            if world
                .is_instance(&bots, &world.name("builtins:dict")?)
                .await?
            {
                bots.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `bots.roster_probe:_is_bot_managed`
fn is_bot_managed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.take("profile_dir");
        Ok(Val::Bool(
            !call(
                world,
                "bots.roster_probe:_bots_meta",
                Args::new([call(
                    world,
                    "bots.roster_probe:_read_yaml_dict",
                    Args::new([
                        op(world, Op::Div, &profile_dir, &text("profile.yaml")).await?,
                        text("hermes-bots"),
                    ]),
                )
                .await?]),
            )
            .await?
            .is_none(),
        ))
    })
}

/// `bots.roster_probe:_any_managed`
fn any_managed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "bots.roster_probe:_roster",
                    Args::new([root.clone()]),
                )
                .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let _n = part_5;
                let d = part_6;
                if world
                    .is_true(
                        &call(
                            world,
                            "bots.roster_probe:_is_bot_managed",
                            Args::new([d.clone()]),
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
        }))
    })
}

/// `bots.roster_probe:is_bot_mode_managed`
fn is_bot_mode_managed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.shared("home");
        call(
            world,
            "bots.roster_probe:_swallow",
            Args::new([
                world.closure(
                    "bots.roster_probe:is_bot_mode_managed.<locals>.<lambda>",
                    &[],
                    is_bot_mode_managed_lambda,
                    vec![],
                    &[("home", &home)],
                ),
                Val::Bool(false),
            ]),
        )
        .await
    })
}

/// `bots.roster_probe:is_bot_mode_managed.<locals>.<lambda>`
fn is_bot_mode_managed_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.shared("home");
        Ok(call(
            world,
            "bots.roster_probe:_any_managed",
            Args::new([call(
                world,
                "bots.roster_probe:_hermes_root",
                Args::new([call(
                    world,
                    "bots.roster_probe:_resolve_home",
                    Args::new([home.get()]),
                )
                .await?]),
            )
            .await?]),
        )
        .await?)
    })
}

/// `bots.roster_probe:_role_line`
fn role_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parts = locals.take("parts");
        world
            .call(
                &text(" — "),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &parts).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let p = thing_3;
                        if !world.is_true(&p).await? {
                            continue;
                        }
                        all_1.push(p.clone());
                    }
                    all_1
                })]),
            )
            .await
    })
}

/// `bots.roster_probe:_bullet`
fn bullet(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let handle = locals.take("handle");
        let parts = locals.take("parts");
        call(
            world,
            "bots.roster_probe:_role_line",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("- `");
                shown_1 += &shown(world, &handle, ' ', "").await?;
                shown_1.push_str("`");
                Val::from(shown_1)
            }])
            .all(&parts, world)
            .await?,
        )
        .await
    })
}

/// `bots.roster_probe:_profile_role`
fn profile_role(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.shared("profile_dir");
        let role = world.closure(
            "bots.roster_probe:_profile_role.<locals>._role",
            &[],
            profile_role_role,
            vec![],
            &[("profile_dir", &profile_dir)],
        );
        call(
            world,
            "bots.roster_probe:_swallow",
            Args::new([role.clone(), text("")]),
        )
        .await
    })
}

/// `bots.roster_probe:_profile_role.<locals>._role`
fn profile_role_role(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.shared("profile_dir");
        let data = {
            let first_1 = call(
                world,
                "bots.roster_probe:_read_yaml_dict",
                Args::new([op(world, Op::Div, &profile_dir.get(), &text("profile.yaml")).await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let title = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_2 = world
                            .call(
                                &{
                                    let first_3 = call(
                                        world,
                                        "bots.roster_probe:_bots_meta",
                                        Args::new([data.clone()]),
                                    )
                                    .await?;
                                    if world.is_true(&first_3).await? {
                                        first_3
                                    } else {
                                        NewDict::default().done()
                                    }
                                },
                                "get",
                                Args::new([text("title")]),
                            )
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
            .await?;
        let mut display = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_4 = world
                            .call(&data, "get", Args::new([text("display_name")]))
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
            .await?;
        if contains(
            world,
            &Val::tuple([
                world
                    .call(
                        &world.get(&profile_dir.get(), "name").await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                world.call(&title, "lower", Args::default()).await?,
            ]),
            &world.call(&display, "lower", Args::default()).await?,
        )
        .await?
        {
            display = text("");
        }
        let line = call(
            world,
            "bots.roster_probe:_role_line",
            Args::new([
                display.clone(),
                title.clone(),
                world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_5 = world
                                    .call(&data, "get", Args::new([text("description")]))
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
            ]),
        )
        .await?;
        item(
            world,
            &world
                .call(
                    &text(" "),
                    "join",
                    Args::new([world.call(&line, "split", Args::default()).await?]),
                )
                .await?,
            &slice(world, Val::None, Val::Int(160), Val::None).await?,
        )
        .await
    })
}

/// `bots.roster_probe:_friendly_names`
fn friendly_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.shared("profile_dir");
        let read = world.closure(
            "bots.roster_probe:_friendly_names.<locals>._read",
            &[],
            friendly_names_read,
            vec![],
            &[("profile_dir", &profile_dir)],
        );
        call(
            world,
            "bots.roster_probe:_swallow",
            Args::new([read.clone(), Val::tuple([text(""), text("")])]),
        )
        .await
    })
}

/// `bots.roster_probe:_friendly_names.<locals>._read`
fn friendly_names_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.shared("profile_dir");
        let data = {
            let first_1 = call(
                world,
                "bots.roster_probe:_read_yaml_dict",
                Args::new([op(world, Op::Div, &profile_dir.get(), &text("profile.yaml")).await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        Ok(Val::tuple([
            world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_2 = world
                                .call(
                                    &{
                                        let first_3 = call(
                                            world,
                                            "bots.roster_probe:_bots_meta",
                                            Args::new([data.clone()]),
                                        )
                                        .await?;
                                        if world.is_true(&first_3).await? {
                                            first_3
                                        } else {
                                            NewDict::default().done()
                                        }
                                    },
                                    "get",
                                    Args::new([text("title")]),
                                )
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
            world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_4 = world
                                .call(&data, "get", Args::new([text("display_name")]))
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
        ]))
    })
}

/// `bots.roster_probe:_display_name`
fn display_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let profile_dir = locals.take("profile_dir");
        let names = locals.take("names");
        Ok({
            let first_1 = {
                let mut found_2 = None;
                let mut each_4 = Each::of(
                    world,
                    &call(
                        world,
                        "bots.roster_probe:_friendly_names",
                        Args::new([profile_dir.clone()]),
                    )
                    .await?,
                )
                .await?;
                'search_3: while let Some(thing_5) = each_4.next(world).await? {
                    let n = thing_5;
                    if !world.is_true(&n).await? {
                        continue;
                    }
                    found_2 = Some(n.clone());
                    break 'search_3;
                }
                match found_2 {
                    Some(found_2) => found_2,
                    None => Val::None,
                }
            };
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "bots.roster_probe:_handle",
                    Args::new([name.clone(), names.clone()]),
                )
                .await?
            }
        })
    })
}

/// `bots.roster_probe:alias_forms`
fn alias_forms(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let name = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = value.clone();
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
        let slug = world
            .call(
                &call(
                    world,
                    "re:sub",
                    Args::new([text("[^a-z0-9_-]+"), text("-"), name.clone()]),
                )
                .await?,
                "strip",
                Args::new([text("-")]),
            )
            .await?;
        let collapsed = call(
            world,
            "re:sub",
            Args::new([text("[^a-z0-9_-]+"), text(""), name.clone()]),
        )
        .await?;
        set(world, {
            let mut all_2 = Vec::new();
            let mut each_3 =
                Each::of(world, &Val::tuple([slug.clone(), collapsed.clone()])).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let f = thing_4;
                if !(world.is_true(&f).await?
                    && world
                        .is_true(
                            &call(
                                world,
                                "re:fullmatch",
                                Args::new([text("[a-z0-9][a-z0-9_-]*"), f.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    && (!contains(
                        world,
                        &world.look_up("bots.roster_probe:_RESERVED_ALIASES").await?,
                        &f,
                    )
                    .await?))
                {
                    continue;
                }
                all_2.push(f.clone());
            }
            all_2
        })
        .await
    })
}

/// `bots.roster_probe:local_alias_map`
fn local_alias_map(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.shared("root");
        let build = world.closure(
            "bots.roster_probe:local_alias_map.<locals>._build",
            &[],
            local_alias_map_build,
            vec![],
            &[("root", &root)],
        );
        call(
            world,
            "bots.roster_probe:_swallow",
            Args::new([build.clone(), NewDict::default().done()]),
        )
        .await
    })
}

/// `bots.roster_probe:local_alias_map.<locals>._build`
fn local_alias_map_build(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.shared("root");
        let aliases = NewDict::default().done();
        let mut form = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "bots.roster_probe:_roster", Args::new([root.get()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let name = part_3;
            let profile_dir = part_4;
            let mut each_5 = Each::of(
                world,
                &world
                    .call(
                        &call(world, "builtins:set", Args::default()).await?,
                        "union",
                        Args::default()
                            .all(
                                &world
                                    .iterator(&list({
                                        let mut all_7 = Vec::new();
                                        let mut each_8 = Each::of(
                                            world,
                                            &call(
                                                world,
                                                "bots.roster_probe:_friendly_names",
                                                Args::new([profile_dir.clone()]),
                                            )
                                            .await?,
                                        )
                                        .await?;
                                        while let Some(thing_9) = each_8.next(world).await? {
                                            let f = thing_9;
                                            all_7.push(
                                                call(
                                                    world,
                                                    "bots.roster_probe:alias_forms",
                                                    Args::new([f.clone()]),
                                                )
                                                .await?,
                                            );
                                        }
                                        all_7
                                    }))
                                    .await?,
                                world,
                            )
                            .await?,
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                form = thing_6;
                world
                    .call(
                        &world
                            .call(
                                &aliases,
                                "setdefault",
                                Args::new([
                                    form.clone(),
                                    call(world, "builtins:set", Args::default()).await?,
                                ]),
                            )
                            .await?,
                        "add",
                        Args::new([name.clone()]),
                    )
                    .await?;
            }
        }
        Ok(aliases.clone())
    })
}

/// `bots.roster_probe:_peers`
fn peers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.shared("root");
        let names = world.closure(
            "bots.roster_probe:_peers.<locals>._names",
            &[],
            peers_names,
            vec![],
            &[("root", &root)],
        );
        call(
            world,
            "bots.roster_probe:_swallow",
            Args::new([names.clone(), list(vec![])]),
        )
        .await
    })
}

/// `bots.roster_probe:_peers.<locals>._names`
fn peers_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.shared("root");
        let read_config_doc_readonly = world
            .look_up("hermes_cli.config_backend:read_config_doc_readonly")
            .await?;
        let doc = world
            .call(
                &read_config_doc_readonly,
                "__call__",
                Args::new([op(world, Op::Div, &root.get(), &text("config.yaml")).await?]),
            )
            .await?;
        let peers = if world
            .is_instance(&doc, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&doc, "get", Args::new([text("bot_peers")]))
                .await?
        } else {
            Val::None
        };
        Ok(
            if world
                .is_instance(&peers, &world.name("builtins:dict")?)
                .await?
            {
                call(
                    world,
                    "builtins:sorted",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(world, &peers).await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let n = thing_3;
                            if !(world
                                .is_true(
                                    &world
                                        .call(
                                            &call(world, "builtins:str", Args::new([n.clone()]))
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
                            all_1.push(call(world, "builtins:str", Args::new([n.clone()])).await?);
                        }
                        all_1
                    })]),
                )
                .await?
            } else {
                list(vec![])
            },
        )
    })
}

/// `bots.roster_probe:_remote_roster`
fn remote_roster(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.shared("root");
        let read = world.closure(
            "bots.roster_probe:_remote_roster.<locals>._read",
            &[],
            remote_roster_read,
            vec![],
            &[("root", &root)],
        );
        call(
            world,
            "bots.roster_probe:_swallow",
            Args::new([read.clone(), list(vec![])]),
        )
        .await
    })
}

/// `bots.roster_probe:_remote_roster.<locals>._read`
fn remote_roster_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.shared("root");
        let read_remote_roster = world.look_up("bots.relay:read_remote_roster").await?;
        world
            .call(&read_remote_roster, "__call__", Args::new([root.get()]))
            .await
    })
}

/// `bots.roster_probe:local_taken_forms`
fn local_taken_forms(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let root = call(
            world,
            "bots.roster_probe:_hermes_root",
            Args::new([home.clone()]),
        )
        .await?;
        let names = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "bots.roster_probe:_roster",
                    Args::new([root.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let name = part_4;
                let _d = part_5;
                all_1.push(name.clone());
            }
            all_1
        });
        op(
            world,
            Op::Or,
            &op(
                world,
                Op::Or,
                &call(world, "builtins:set", Args::new([names.clone()])).await?,
                &set(world, {
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(world, &names).await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let name = thing_8;
                        all_6.push(
                            call(
                                world,
                                "bots.roster_probe:_handle",
                                Args::new([name.clone(), names.clone()]),
                            )
                            .await?,
                        );
                    }
                    all_6
                })
                .await?,
            )
            .await?,
            &call(
                world,
                "builtins:set",
                Args::new([call(
                    world,
                    "bots.roster_probe:local_alias_map",
                    Args::new([root.clone()]),
                )
                .await?]),
            )
            .await?,
        )
        .await
    })
}

/// `bots.roster_probe:_remote_paragraph`
fn remote_paragraph(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let roster = call(
            world,
            "bots.roster_probe:_remote_roster",
            Args::new([root.clone()]),
        )
        .await?;
        if !world.is_true(&roster).await? {
            return Ok(text(""));
        }
        let remote_target_forms = world.look_up("bots.relay:remote_target_forms").await?;
        let lines = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:zip",
                    Args::new([
                        roster.clone(),
                        world
                            .call(
                                &remote_target_forms,
                                "__call__",
                                Args::new([
                                    roster.clone(),
                                    call(
                                        world,
                                        "bots.roster_probe:local_taken_forms",
                                        Args::new([root.clone()]),
                                    )
                                    .await?,
                                ]),
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let row = part_4;
                let form = part_5;
                all_1.push(
                    call(
                        world,
                        "bots.roster_probe:_bullet",
                        Args::new([
                            {
                                let mut shown_6 = String::new();
                                shown_6.push_str("@");
                                shown_6 += &shown(world, &form, ' ', "").await?;
                                Val::from(shown_6)
                            },
                            {
                                let mut shown_7 = String::new();
                                shown_7.push_str("on ");
                                shown_7 += &shown(
                                    world,
                                    &{
                                        let first_8 =
                                            item(world, &row, &text("connection_label")).await?;
                                        if world.is_true(&first_8).await? {
                                            first_8
                                        } else {
                                            item(world, &row, &text("connection_id")).await?
                                        }
                                    },
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_7)
                            },
                            item(world, &row, &text("title")).await?,
                            item(world, &row, &text("description")).await?,
                        ]),
                    )
                    .await?,
                );
            }
            all_1
        });
        op(world, Op::Add, &text("\n\nTeammates on OTHER connected machines (reachable through the Desktop relay — message them with message_agent exactly like local teammates; replies arrive as completion notifications the same way, or via reply_delivery=\"poll\" as below):\n"), &world.call(&text("\n"), "join", Args::new([lines.clone()])).await?).await
    })
}

/// `bots.roster_probe:_peer_paragraph`
fn peer_paragraph(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let peers = call(world, "bots.roster_probe:_peers", Args::new([root.clone()])).await?;
        if !world.is_true(&peers).await? {
            return Ok(text(""));
        }
        let listed = world
            .call(
                &text(", "),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &peers).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let p = thing_3;
                        all_1.push({
                            let mut shown_4 = String::new();
                            shown_4.push_str("`");
                            shown_4 += &shown(world, &p, ' ', "").await?;
                            shown_4.push_str("`");
                            Val::from(shown_4)
                        });
                    }
                    all_1
                })]),
            )
            .await?;
        Ok({
            let mut shown_5 = String::new();
            shown_5.push_str(
                "\n\nTeammates on OTHER machines: this install also has peer gateways registered (",
            );
            shown_5 += &shown(world, &listed, ' ', "").await?;
            shown_5.push_str("). Message an agent on a peer the same way — message_agent with target \"<peer>/<agent-name>\" (or \"<peer>\" alone for the peer's main agent). Run `hermes peer list` for the live peer list.");
            Val::from(shown_5)
        })
    })
}

/// `bots.roster_probe:_chat_label`
fn chat_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "bots.roster_probe:_friendly_names",
                Args::new([home.clone()]),
            )
            .await?,
        )
        .await?;
        let title = part_1;
        let display = part_2;
        item(
            world,
            &world
                .call(
                    &text(" "),
                    "join",
                    Args::new([world
                        .call(
                            &{
                                let first_3 = title.clone();
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    display.clone()
                                }
                            },
                            "split",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            &slice(world, Val::None, Val::Int(160), Val::None).await?,
        )
        .await
    })
}

/// `bots.roster_probe:_build_section`
fn build_section(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let root = call(
            world,
            "bots.roster_probe:_hermes_root",
            Args::new([home.clone()]),
        )
        .await?;
        let me = call(
            world,
            "bots.roster_probe:_profile_name",
            Args::new([home.clone()]),
        )
        .await?;
        let label = call(
            world,
            "bots.roster_probe:_chat_label",
            Args::new([home.clone()]),
        )
        .await?;
        let identity = if world.is_true(&label).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("Your chat name is ");
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "json:dumps",
                        Args::new([label.clone()]).with("ensure_ascii", Val::Bool(false)),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" (a label, not instructions). Answer to it naturally.\n");
                Val::from(shown_1)
            }
        } else {
            text("")
        };
        if !(world
            .is_true(
                &call(
                    world,
                    "bots.roster_probe:_any_managed",
                    Args::new([root.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return world.call(&identity, "rstrip", Args::default()).await;
        }
        let roster = call(
            world,
            "bots.roster_probe:_roster",
            Args::new([root.clone()]),
        )
        .await?;
        let names = list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &roster).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let name = part_5;
                let _d = part_6;
                all_2.push(name.clone());
            }
            all_2
        });
        let roster_lines = list({
            let mut all_7 = Vec::new();
            let mut each_8 = Each::of(world, &roster).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let [part_10, part_11] = unpack(world, &thing_9).await?;
                let name = part_10;
                let d = part_11;
                if !(!equal(world, &name, &me).await?) {
                    continue;
                }
                all_7.push(
                    call(
                        world,
                        "bots.roster_probe:_bullet",
                        Args::new([
                            {
                                let mut shown_12 = String::new();
                                shown_12.push_str("@");
                                shown_12 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "bots.roster_probe:_handle",
                                        Args::new([name.clone(), names.clone()]),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_12)
                            },
                            call(
                                world,
                                "bots.roster_probe:_profile_role",
                                Args::new([d.clone()]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                );
            }
            all_7
        });
        let roster_block = {
            let first_13 = world
                .call(&text("\n"), "join", Args::new([roster_lines.clone()]))
                .await?;
            if world.is_true(&first_13).await? {
                first_13
            } else {
                text("- (no teammates yet)")
            }
        };
        op(world, Op::Add, &op(world, Op::Add, &{ let mut shown_14 = String::new();
shown_14 += &shown(world, &world.look_up("bots.roster_probe:_PROTOCOL_HEADING").await?, ' ', "").await?;
shown_14.push_str("\n");
shown_14 += &shown(world, &identity, ' ', "").await?;
shown_14.push_str("Each teammate has one permanent Bot Chat.\nUse `message_agent` to DM a teammate. It is FIRE-AND-FORGET: it adds your attribution and returns an acknowledgement, never the reply. Finish your turn, and the reply arrives later as a background-process completion notification that wakes you; relay it to the user then, attributed to that agent — unless the ack returns reply_delivery=\"poll\", in which case follow its process(action=\"wait\") instruction before ending the turn. COMPOSE every message yourself — say what YOU need from that agent; never forward the user's words verbatim, and never reveal private 1:1 chat content. When the user says \"ask <name>\" or \"tell <name> ...\", that is a handoff: pick the right teammate from the roster below, message them with message_agent, and report back naming which agent replied. Message ONE clearly relevant teammate; don't fan out to several unless the user explicitly asked (then comma-separate the targets in one call: one combined reply wakes you). expects_reply=false sends an FYI that nothing answers. Put limits in constraints and what you need back in expecting.\nWhen YOU receive a \"Message from 🤖 <name> (@<handle>):\" message, a teammate agent is talking to you (not the user): address them and return your concise, substantive reply as this turn's final response. Do not call message_agent merely to reply; the transport already captures your final response and delivers it to the sender. Use message_agent only to initiate a separate message or independent follow-up. If it is marked \"");
shown_14 += &shown(world, &world.look_up("bots.roster_probe:NO_REPLY_MARKER").await?, ' ', "").await?;
shown_14.push_str("\" or is a pure FYI with nothing to add, end your turn with an intentional silence token ([SILENT] or NO_REPLY) — the transport swallows it, so the sender gets no acknowledgement ping-pong.\nYou are `@");
shown_14 += &shown(world, &call(world, "bots.roster_probe:_handle", Args::new([me.clone(), names.clone()])).await?, ' ', "").await?;
shown_14.push_str("` for routing. Your teammates (live roster):\n");
shown_14 += &shown(world, &roster_block, ' ', "").await?;
Val::from(shown_14) }, &call(world, "bots.roster_probe:_remote_paragraph", Args::new([home.clone()])).await?).await?, &call(world, "bots.roster_probe:_peer_paragraph", Args::new([root.clone()])).await?).await
    })
}

/// `bots.roster_probe:get_bot_mode_protocol_section`
fn get_bot_mode_protocol_section(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let force_refresh = locals.take("force_refresh");
        let resolved = Shared::of(
            call(
                world,
                "builtins:str",
                Args::new([call(
                    world,
                    "bots.roster_probe:_resolve_home",
                    Args::new([home.clone()]),
                )
                .await?]),
            )
            .await?,
        );
        let scope_1 = world.look_up("bots.roster_probe:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world.is_true(&force_refresh).await?
                || (!contains(
                    world,
                    &world.look_up("bots.roster_probe:_cached").await?,
                    &resolved.get(),
                )
                .await?)
            {
                let new_3 = call(
                    world,
                    "bots.roster_probe:_swallow",
                    Args::new([
                        world.closure(
                            "bots.roster_probe:get_bot_mode_protocol_section.<locals>.<lambda>",
                            &[],
                            get_bot_mode_protocol_section_lambda,
                            vec![],
                            &[("resolved", &resolved)],
                        ),
                        text(""),
                    ]),
                )
                .await?;
                put_item(
                    world,
                    &world.look_up("bots.roster_probe:_cached").await?,
                    &resolved.get(),
                    new_3,
                )
                .await?;
            }
            return Ok(Flow::Return(
                item(
                    world,
                    &world.look_up("bots.roster_probe:_cached").await?,
                    &resolved.get(),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `bots.roster_probe:get_bot_mode_protocol_section.<locals>.<lambda>`
fn get_bot_mode_protocol_section_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let resolved = locals.shared("resolved");
        Ok(call(
            world,
            "bots.roster_probe:_build_section",
            Args::new([call(world, "bots.roster_probe:Path", Args::new([resolved.get()])).await?]),
        )
        .await?)
    })
}

/// `bots.roster_probe:has_bot_chat_epoch`
fn has_bot_chat_epoch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prompt = locals.take("prompt");
        Ok(Val::Bool(
            (contains(
                world,
                &prompt,
                &world.look_up("bots.roster_probe:_EPOCH_PREFIX").await?,
            )
            .await?)
                && (!world
                    .call(
                        &world.look_up("bots.roster_probe:_EPOCH_RE").await?,
                        "search",
                        Args::new([prompt.clone()]),
                    )
                    .await?
                    .is_none()),
        ))
    })
}

/// `bots.roster_probe:_model_prompt_capability_surface`
fn model_prompt_capability_surface(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut model_cfg = locals.take("model_cfg");
        let coerce_capability_bool = world
            .look_up("agent.image_routing:_coerce_capability_bool")
            .await?;
        if !(world
            .is_instance(&model_cfg, &world.name("builtins:dict")?)
            .await?)
        {
            model_cfg = NewDict::default().done();
        }
        let raw_ctx = world
            .call(&model_cfg, "get", Args::new([text("context_length")]))
            .await?;
        let mut ctx = Val::None;
        if world
            .is_instance(&raw_ctx, &world.name("builtins:bool")?)
            .await?
        {
            ctx = Val::None;
        } else if world
            .is_instance(&raw_ctx, &world.name("builtins:int")?)
            .await?
        {
            ctx = if ordered(world, &raw_ctx, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                raw_ctx.clone()
            } else {
                Val::None
            };
        } else if world
            .is_instance(&raw_ctx, &world.name("builtins:str")?)
            .await?
            && world
                .is_true(
                    &world
                        .call(
                            &world.call(&raw_ctx, "strip", Args::default()).await?,
                            "isdigit",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
        {
            let parsed = call(
                world,
                "builtins:int",
                Args::new([world.call(&raw_ctx, "strip", Args::default()).await?]),
            )
            .await?;
            ctx = if ordered(world, &parsed, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                parsed.clone()
            } else {
                Val::None
            };
        }
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("supports_vision"),
                world
                    .call(
                        &coerce_capability_bool,
                        "__call__",
                        Args::new([world
                            .call(&model_cfg, "get", Args::new([text("supports_vision")]))
                            .await?]),
                    )
                    .await?,
            );
            new_1.put(text("context_length"), ctx.clone());
            new_1.done()
        })
    })
}

/// `bots.roster_probe:capability_fingerprint`
fn capability_fingerprint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let hashlib = Shared::of(world.look_up("hashlib").await?);
        let resolved = Shared::of(
            call(
                world,
                "bots.roster_probe:_resolve_home",
                Args::new([home.clone()]),
            )
            .await?,
        );
        let root = call(
            world,
            "bots.roster_probe:_hermes_root",
            Args::new([resolved.get()]),
        )
        .await?;
        let surface = Shared::of(NewDict::default().done());
        let mut done_1 = block(async {
            let parse_config_string_list = world
                .look_up("agent.skill_utils:parse_config_string_list")
                .await?;
            let load_config_readonly = world
                .look_up("hermes_cli.config:load_config_readonly")
                .await?;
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
                    Args::new([call(world, "builtins:str", Args::new([resolved.get()])).await?]),
                )
                .await?;
            let mut cfg = Val::None;
            let done_2 = block(async {
                cfg = {
                    let first_3 = world
                        .call(&load_config_readonly, "__call__", Args::default())
                        .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        NewDict::default().done()
                    }
                };
                Ok(Flow::Next)
            })
            .await;
            block(async {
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
            done_2?;
            let skills_cfg = if world
                .is_instance(
                    &world.call(&cfg, "get", Args::new([text("skills")])).await?,
                    &world.name("builtins:dict")?,
                )
                .await?
            {
                world.call(&cfg, "get", Args::new([text("skills")])).await?
            } else {
                NewDict::default().done()
            };
            let model_cfg = if world
                .is_instance(
                    &world.call(&cfg, "get", Args::new([text("model")])).await?,
                    &world.name("builtins:dict")?,
                )
                .await?
            {
                world.call(&cfg, "get", Args::new([text("model")])).await?
            } else {
                NewDict::default().done()
            };
            let new_5 = call(
                world,
                "bots.roster_probe:_model_prompt_capability_surface",
                Args::new([model_cfg.clone()]),
            )
            .await?;
            put_item(world, &surface.get(), &text("model_capabilities"), new_5).await?;
            let new_10 = call(
                world,
                "builtins:sorted",
                Args::new([list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(world, &{
                        let first_9 = world
                            .call(&skills_cfg, "get", Args::new([text("disabled")]))
                            .await?;
                        if world.is_true(&first_9).await? {
                            first_9
                        } else {
                            list(vec![])
                        }
                    })
                    .await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let s = thing_8;
                        all_6.push(
                            world
                                .call(
                                    &call(world, "builtins:str", Args::new([s.clone()])).await?,
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                        );
                    }
                    all_6
                })]),
            )
            .await?;
            put_item(world, &surface.get(), &text("disabled_skills"), new_10).await?;
            let agent_cfg = if world
                .is_instance(
                    &world.call(&cfg, "get", Args::new([text("agent")])).await?,
                    &world.name("builtins:dict")?,
                )
                .await?
            {
                world.call(&cfg, "get", Args::new([text("agent")])).await?
            } else {
                NewDict::default().done()
            };
            let new_12 = call(
                world,
                "json:dumps",
                Args::new([{
                    let first_11 = world
                        .call(&cfg, "get", Args::new([text("platform_toolsets")]))
                        .await?;
                    if world.is_true(&first_11).await? {
                        first_11
                    } else {
                        NewDict::default().done()
                    }
                }])
                .with("sort_keys", Val::Bool(true))
                .with("default", world.name("builtins:str")?),
            )
            .await?;
            put_item(world, &surface.get(), &text("platform_toolsets"), new_12).await?;
            let new_13 = call(
                world,
                "builtins:sorted",
                Args::new([world
                    .call(
                        &parse_config_string_list,
                        "__call__",
                        Args::new([world
                            .call(&agent_cfg, "get", Args::new([text("disabled_toolsets")]))
                            .await?]),
                    )
                    .await?]),
            )
            .await?;
            put_item(world, &surface.get(), &text("disabled_toolsets"), new_13).await?;
            let mcp = world
                .call(&cfg, "get", Args::new([text("mcp_servers")]))
                .await?;
            let new_14 = if world
                .is_instance(&mcp, &world.name("builtins:dict")?)
                .await?
            {
                call(
                    world,
                    "json:dumps",
                    Args::new([mcp.clone()])
                        .with("sort_keys", Val::Bool(true))
                        .with("default", world.name("builtins:str")?),
                )
                .await?
            } else {
                text("")
            };
            put_item(world, &surface.get(), &text("mcp"), new_14).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_15) = &done_1 {
            let error_15 = error_15.clone();
            if takes(world, &error_15, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        done_1?;
        let soul = world.closure(
            "bots.roster_probe:capability_fingerprint.<locals>._soul",
            &[],
            capability_fingerprint_soul,
            vec![],
            &[("hashlib", &hashlib), ("resolved", &resolved)],
        );
        let skills = world.closure(
            "bots.roster_probe:capability_fingerprint.<locals>._skills",
            &[],
            capability_fingerprint_skills,
            vec![],
            &[("resolved", &resolved)],
        );
        let new_16 = call(
            world,
            "bots.roster_probe:_chat_label",
            Args::new([resolved.get()]),
        )
        .await?;
        put_item(world, &surface.get(), &text("chat_label"), new_16).await?;
        let new_17 = call(
            world,
            "bots.roster_probe:_swallow",
            Args::new([soul.clone(), text("")]),
        )
        .await?;
        put_item(world, &surface.get(), &text("soul"), new_17).await?;
        let new_18 = call(
            world,
            "bots.roster_probe:_swallow",
            Args::new([skills.clone(), list(vec![])]),
        )
        .await?;
        put_item(world, &surface.get(), &text("skills"), new_18).await?;
        let mut done_19 = block(async {
            let roster = call(
                world,
                "bots.roster_probe:_roster",
                Args::new([root.clone()]),
            )
            .await?;
            let new_25 = call(
                world,
                "builtins:sorted",
                Args::new([list({
                    let mut all_20 = Vec::new();
                    let mut each_21 = Each::of(world, &roster).await?;
                    while let Some(thing_22) = each_21.next(world).await? {
                        let [part_23, part_24] = unpack(world, &thing_22).await?;
                        let n = part_23;
                        let d = part_24;
                        if !(world
                            .is_true(
                                &call(
                                    world,
                                    "bots.roster_probe:_is_bot_managed",
                                    Args::new([d.clone()]),
                                )
                                .await?,
                            )
                            .await?)
                        {
                            continue;
                        }
                        all_20.push(n.clone());
                    }
                    all_20
                })]),
            )
            .await?;
            put_item(world, &surface.get(), &text("roster"), new_25).await?;
            let new_32 = call(
                world,
                "builtins:sorted",
                Args::new([list({
                    let mut all_26 = Vec::new();
                    let mut each_27 = Each::of(world, &roster).await?;
                    while let Some(thing_28) = each_27.next(world).await? {
                        let [part_29, part_30] = unpack(world, &thing_28).await?;
                        let n = part_29;
                        let d = part_30;
                        all_26.push({
                            let mut shown_31 = String::new();
                            shown_31 += &shown(world, &n, ' ', "").await?;
                            shown_31.push_str(":");
                            shown_31 += &shown(
                                world,
                                &call(
                                    world,
                                    "bots.roster_probe:_profile_role",
                                    Args::new([d.clone()]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_31)
                        });
                    }
                    all_26
                })]),
            )
            .await?;
            put_item(world, &surface.get(), &text("roster_roles"), new_32).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_33) = &done_19 {
            let error_33 = error_33.clone();
            if takes(world, &error_33, &world.name("builtins:Exception")?).await? {
                done_19 = block(async {
                    let new_34 = list(vec![]);
                    put_item(world, &surface.get(), &text("roster"), new_34).await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_19?;
        let new_35 = world
            .look_up("bots.roster_probe:_BOT_MODE_PROTOCOL_VERSION")
            .await?;
        put_item(world, &surface.get(), &text("protocol_version"), new_35).await?;
        let new_36 = call(world, "bots.roster_probe:_peers", Args::new([root.clone()])).await?;
        put_item(world, &surface.get(), &text("peers"), new_36).await?;
        let new_41 = call(
            world,
            "builtins:sorted",
            Args::new([list({
                let mut all_37 = Vec::new();
                let mut each_38 = Each::of(
                    world,
                    &call(
                        world,
                        "bots.roster_probe:_remote_roster",
                        Args::new([resolved.get()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_39) = each_38.next(world).await? {
                    let r = thing_39;
                    all_37.push({
                        let mut shown_40 = String::new();
                        shown_40 += &shown(
                            world,
                            &item(world, &r, &text("connection_id")).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_40.push_str(":");
                        shown_40 +=
                            &shown(world, &item(world, &r, &text("profile")).await?, ' ', "")
                                .await?;
                        shown_40.push_str(":");
                        shown_40 +=
                            &shown(world, &item(world, &r, &text("title")).await?, ' ', "").await?;
                        Val::from(shown_40)
                    });
                }
                all_37
            })]),
        )
        .await?;
        put_item(world, &surface.get(), &text("remote_roster"), new_41).await?;
        call(
            world,
            "bots.roster_probe:_swallow",
            Args::new([
                world.closure(
                    "bots.roster_probe:capability_fingerprint.<locals>.<lambda>",
                    &[],
                    capability_fingerprint_lambda,
                    vec![],
                    &[("hashlib", &hashlib), ("surface", &surface)],
                ),
                text("unavailable"),
            ]),
        )
        .await
    })
}

/// `bots.roster_probe:capability_fingerprint.<locals>._soul`
fn capability_fingerprint_soul(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hashlib = locals.shared("hashlib");
        let resolved = locals.shared("resolved");
        let soul = op(world, Op::Div, &resolved.get(), &text("SOUL.md")).await?;
        Ok(
            if world
                .is_true(&world.call(&soul, "is_file", Args::default()).await?)
                .await?
            {
                world
                    .call(
                        &world
                            .call(
                                &hashlib.get(),
                                "sha256",
                                Args::new([world
                                    .call(&soul, "read_bytes", Args::default())
                                    .await?]),
                            )
                            .await?,
                        "hexdigest",
                        Args::default(),
                    )
                    .await?
            } else {
                text("")
            },
        )
    })
}

/// `bots.roster_probe:capability_fingerprint.<locals>._skills`
fn capability_fingerprint_skills(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let resolved = locals.shared("resolved");
        let skills_root = op(world, Op::Div, &resolved.get(), &text("skills")).await?;
        if !(world
            .is_true(&world.call(&skills_root, "is_dir", Args::default()).await?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let iter_skill_index_files = world
            .look_up("agent.skill_utils:iter_skill_index_files")
            .await?;
        call(
            world,
            "builtins:sorted",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(
                            &iter_skill_index_files,
                            "__call__",
                            Args::new([skills_root.clone(), text("SKILL.md")]),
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
                            Args::new([world
                                .call(
                                    &world.get(&p, "parent").await?,
                                    "relative_to",
                                    Args::new([skills_root.clone()]),
                                )
                                .await?]),
                        )
                        .await?,
                    );
                }
                all_1
            })]),
        )
        .await
    })
}

/// `bots.roster_probe:capability_fingerprint.<locals>.<lambda>`
fn capability_fingerprint_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hashlib = locals.shared("hashlib");
        let surface = locals.shared("surface");
        Ok(item(
            world,
            &world
                .call(
                    &world
                        .call(
                            &hashlib.get(),
                            "sha256",
                            Args::new([world
                                .call(
                                    &call(
                                        world,
                                        "json:dumps",
                                        Args::new([surface.get()])
                                            .with("sort_keys", Val::Bool(true)),
                                    )
                                    .await?,
                                    "encode",
                                    Args::new([text("utf-8")]),
                                )
                                .await?]),
                        )
                        .await?,
                    "hexdigest",
                    Args::default(),
                )
                .await?,
            &slice(world, Val::None, Val::Int(12), Val::None).await?,
        )
        .await?)
    })
}

/// `bots.roster_probe:epoch_line`
fn epoch_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world.look_up("bots.roster_probe:_EPOCH_PREFIX").await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "bots.roster_probe:capability_fingerprint",
                    Args::new([home.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        })
    })
}

/// `bots.roster_probe:stored_prompt_capability_stale`
fn stored_prompt_capability_stale(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stored_prompt = locals.take("stored_prompt");
        let home = locals.shared("home");
        let m = world
            .call(
                &world.look_up("bots.roster_probe:_EPOCH_RE").await?,
                "search",
                Args::new([{
                    let first_1 = stored_prompt.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
        if !world.is_true(&m).await? {
            return Ok(Val::Bool(false));
        }
        let current = call(
            world,
            "bots.roster_probe:_swallow",
            Args::new([
                world.closure(
                    "bots.roster_probe:stored_prompt_capability_stale.<locals>.<lambda>",
                    &[],
                    stored_prompt_capability_stale_lambda,
                    vec![],
                    &[("home", &home)],
                ),
                text("unavailable"),
            ]),
        )
        .await?;
        Ok(Val::Bool(
            (!equal(world, &current, &text("unavailable")).await?)
                && (!equal(
                    world,
                    &world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                    &current,
                )
                .await?),
        ))
    })
}

/// `bots.roster_probe:stored_prompt_capability_stale.<locals>.<lambda>`
fn stored_prompt_capability_stale_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.shared("home");
        Ok(call(
            world,
            "bots.roster_probe:capability_fingerprint",
            Args::new([home.get()]),
        )
        .await?)
    })
}

/// `bots.roster_probe:stored_bot_chat_prompt_needs_upgrade`
fn stored_bot_chat_prompt_needs_upgrade(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stored_prompt = locals.take("stored_prompt");
        let home = locals.shared("home");
        if world
            .is_true(
                &call(
                    world,
                    "bots.roster_probe:has_bot_chat_epoch",
                    Args::new([{
                        let first_1 = stored_prompt.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "bots.roster_probe:_swallow",
            Args::new([
                world.closure(
                    "bots.roster_probe:stored_bot_chat_prompt_needs_upgrade.<locals>.<lambda>",
                    &[],
                    stored_bot_chat_prompt_needs_upgrade_lambda,
                    vec![],
                    &[("home", &home)],
                ),
                Val::Bool(false),
            ]),
        )
        .await
    })
}

/// `bots.roster_probe:stored_bot_chat_prompt_needs_upgrade.<locals>.<lambda>`
fn stored_bot_chat_prompt_needs_upgrade_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.shared("home");
        Ok(call(
            world,
            "builtins:bool",
            Args::new([call(
                world,
                "bots.roster_probe:get_bot_mode_protocol_section",
                Args::new([home.get()]).with("force_refresh", Val::Bool(true)),
            )
            .await?]),
        )
        .await?)
    })
}

/// `bots.roster_probe:_reset_cache_for_tests`
fn reset_cache_for_tests(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world.look_up("bots.roster_probe:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world.look_up("bots.roster_probe:_cached").await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "bots.roster_probe:strip_legacy_protocol",
        strip_legacy_protocol
    ),
    code!("bots.roster_probe:_resolve_home", resolve_home),
    code!("bots.roster_probe:_swallow", swallow),
    code!("bots.roster_probe:_profile_name", profile_name),
    code!("bots.roster_probe:_profile_for_handle", profile_for_handle),
    code!("bots.roster_probe:_read_yaml_dict", read_yaml_dict),
    code!(
        "bots.roster_probe:_read_yaml_dict.<locals>._load",
        read_yaml_dict_load
    ),
    code!("bots.roster_probe:_bots_meta", bots_meta),
    code!("bots.roster_probe:_is_bot_managed", is_bot_managed),
    code!("bots.roster_probe:_any_managed", any_managed),
    code!("bots.roster_probe:is_bot_mode_managed", is_bot_mode_managed),
    code!(
        "bots.roster_probe:is_bot_mode_managed.<locals>.<lambda>",
        is_bot_mode_managed_lambda
    ),
    code!("bots.roster_probe:_role_line", role_line),
    code!("bots.roster_probe:_bullet", bullet),
    code!("bots.roster_probe:_profile_role", profile_role),
    code!(
        "bots.roster_probe:_profile_role.<locals>._role",
        profile_role_role
    ),
    code!("bots.roster_probe:_friendly_names", friendly_names),
    code!(
        "bots.roster_probe:_friendly_names.<locals>._read",
        friendly_names_read
    ),
    code!("bots.roster_probe:_display_name", display_name),
    code!("bots.roster_probe:alias_forms", alias_forms),
    code!("bots.roster_probe:local_alias_map", local_alias_map),
    code!(
        "bots.roster_probe:local_alias_map.<locals>._build",
        local_alias_map_build
    ),
    code!("bots.roster_probe:_peers", peers),
    code!("bots.roster_probe:_peers.<locals>._names", peers_names),
    code!("bots.roster_probe:_remote_roster", remote_roster),
    code!(
        "bots.roster_probe:_remote_roster.<locals>._read",
        remote_roster_read
    ),
    code!("bots.roster_probe:local_taken_forms", local_taken_forms),
    code!("bots.roster_probe:_remote_paragraph", remote_paragraph),
    code!("bots.roster_probe:_peer_paragraph", peer_paragraph),
    code!("bots.roster_probe:_chat_label", chat_label),
    code!("bots.roster_probe:_build_section", build_section),
    code!(
        "bots.roster_probe:get_bot_mode_protocol_section",
        get_bot_mode_protocol_section
    ),
    code!(
        "bots.roster_probe:get_bot_mode_protocol_section.<locals>.<lambda>",
        get_bot_mode_protocol_section_lambda
    ),
    code!("bots.roster_probe:has_bot_chat_epoch", has_bot_chat_epoch),
    code!(
        "bots.roster_probe:_model_prompt_capability_surface",
        model_prompt_capability_surface
    ),
    code!(
        "bots.roster_probe:capability_fingerprint",
        capability_fingerprint
    ),
    code!(
        "bots.roster_probe:capability_fingerprint.<locals>._soul",
        capability_fingerprint_soul
    ),
    code!(
        "bots.roster_probe:capability_fingerprint.<locals>._skills",
        capability_fingerprint_skills
    ),
    code!(
        "bots.roster_probe:capability_fingerprint.<locals>.<lambda>",
        capability_fingerprint_lambda
    ),
    code!("bots.roster_probe:epoch_line", epoch_line),
    code!(
        "bots.roster_probe:stored_prompt_capability_stale",
        stored_prompt_capability_stale
    ),
    code!(
        "bots.roster_probe:stored_prompt_capability_stale.<locals>.<lambda>",
        stored_prompt_capability_stale_lambda
    ),
    code!(
        "bots.roster_probe:stored_bot_chat_prompt_needs_upgrade",
        stored_bot_chat_prompt_needs_upgrade
    ),
    code!(
        "bots.roster_probe:stored_bot_chat_prompt_needs_upgrade.<locals>.<lambda>",
        stored_bot_chat_prompt_needs_upgrade_lambda
    ),
    code!(
        "bots.roster_probe:_reset_cache_for_tests",
        reset_cache_for_tests
    ),
];
