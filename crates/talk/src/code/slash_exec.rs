//! `hermes_cli.slash_exec` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.slash_exec:_exec_version`
fn exec_version(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let format_banner_version_label = world
            .look_up("hermes_cli.banner:format_banner_version_label")
            .await?;
        call(
            world,
            "hermes_cli.slash_exec:CommandReply",
            Args::new([world
                .call(&format_banner_version_label, "__call__", Args::default())
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.slash_exec:_exec_profile`
fn exec_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ctx = locals.take("ctx");
        let get_active_profile_name = world
            .look_up("hermes_cli.profiles:get_active_profile_name")
            .await?;
        let display_hermes_home = world
            .look_up("hermes_constants:display_hermes_home")
            .await?;
        let profile_name = {
            let first_1 = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_2 = world
                                .call(
                                    &world.get(&ctx, "options").await?,
                                    "get",
                                    Args::new([text("profile_name")]),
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
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(&get_active_profile_name, "__call__", Args::default())
                    .await?
            }
        };
        let home_display = {
            let first_3 = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_4 = world
                                .call(
                                    &world.get(&ctx, "options").await?,
                                    "get",
                                    Args::new([text("home_display")]),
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
                .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                world
                    .call(&display_hermes_home, "__call__", Args::default())
                    .await?
            }
        };
        let mut label = profile_name.clone();
        let mut done_5 = block(async {
            let format_profile_label = world
                .look_up("hermes_cli.profiles:format_profile_label")
                .await?;
            let get_profile_dir = world.look_up("hermes_cli.profiles:get_profile_dir").await?;
            let read_profile_meta = world
                .look_up("hermes_cli.profiles:read_profile_meta")
                .await?;
            let display = world
                .call(
                    &world
                        .call(
                            &read_profile_meta,
                            "__call__",
                            Args::new([world
                                .call(
                                    &get_profile_dir,
                                    "__call__",
                                    Args::new([profile_name.clone()]),
                                )
                                .await?]),
                        )
                        .await?,
                    "get",
                    Args::new([text("display_name"), text("")]),
                )
                .await?;
            label = world
                .call(
                    &format_profile_label,
                    "__call__",
                    Args::new([profile_name.clone(), display.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_5 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.slash_exec:CommandReply",
            Args::new([call(
                world,
                "hermes_cli.slash_exec:t",
                Args::new([text("gateway.profile.plain")])
                    .with("profile", label.clone())
                    .with("home", home_display.clone()),
            )
            .await?])
            .with("data", {
                let new_7 = NewDict::default();
                new_7.put(text("profile"), profile_name.clone());
                new_7.put(text("home"), home_display.clone());
                new_7.done()
            }),
        )
        .await
    })
}

/// `hermes_cli.slash_exec:_exec_autoprune`
fn exec_autoprune(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ctx = locals.take("ctx");
        let run_command = world
            .look_up("hermes_cli.prune_advisor:run_command")
            .await?;
        call(
            world,
            "hermes_cli.slash_exec:CommandReply",
            Args::new([world
                .call(
                    &run_command,
                    "__call__",
                    Args::new([world.get(&ctx, "args").await?]),
                )
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.slash_exec:_exec_bundles`
fn exec_bundles(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut bundles_dir = Val::None;
        let mut list_bundles = Val::None;
        let mut done_1 = block(async {
            bundles_dir = world.look_up("agent.skill_bundles:_bundles_dir").await?;
            list_bundles = world.look_up("agent.skill_bundles:list_bundles").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.slash_exec:CommandReply",
                            Args::new([call(
                                world,
                                "hermes_cli.slash_exec:t",
                                Args::new([text("gateway.bundles.unavailable")])
                                    .with("error", exc.clone()),
                            )
                            .await?])
                            .with("data", {
                                let new_3 = NewDict::default();
                                new_3.put(
                                    text("error"),
                                    call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                );
                                new_3.done()
                            }),
                        )
                        .await?,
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
        let bundles = world
            .call(&list_bundles, "__call__", Args::default())
            .await?;
        let bundles_dir_2 = call(
            world,
            "builtins:str",
            Args::new([world
                .call(&bundles_dir, "__call__", Args::default())
                .await?]),
        )
        .await?;
        if !world.is_true(&bundles).await? {
            return call(
                world,
                "hermes_cli.slash_exec:CommandReply",
                Args::new([call(
                    world,
                    "hermes_cli.slash_exec:t",
                    Args::new([text("gateway.bundles.none_plain")])
                        .with("dir", bundles_dir_2.clone()),
                )
                .await?])
                .with("data", {
                    let new_4 = NewDict::default();
                    new_4.put(text("bundles"), list(vec![]));
                    new_4.put(text("dir"), bundles_dir_2.clone());
                    new_4.done()
                }),
            )
            .await;
        }
        let lines = list(vec![
            call(
                world,
                "hermes_cli.slash_exec:t",
                Args::new([text("gateway.bundles.header_plain")]).with(
                    "count",
                    call(world, "builtins:len", Args::new([bundles.clone()])).await?,
                ),
            )
            .await?,
        ]);
        let mut each_5 = Each::of(world, &bundles).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let info = thing_6;
            let skills = world
                .call(&info, "get", Args::new([text("skills"), list(vec![])]))
                .await?;
            let desc = {
                let first_7 = world
                    .call(&info, "get", Args::new([text("description")]))
                    .await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    call(
                        world,
                        "hermes_cli.slash_exec:t",
                        Args::new([text("gateway.bundles.default_desc")]).with(
                            "count",
                            call(world, "builtins:len", Args::new([skills.clone()])).await?,
                        ),
                    )
                    .await?
                }
            };
            world
                .call(
                    &lines,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.slash_exec:t",
                        Args::new([text("gateway.bundles.item_plain")])
                            .with("slug", item(world, &info, &text("slug")).await?)
                            .with("desc", desc.clone())
                            .with(
                                "count",
                                call(world, "builtins:len", Args::new([skills.clone()])).await?,
                            ),
                    )
                    .await?]),
                )
                .await?;
            world
                .call(
                    &lines,
                    "extend",
                    Args::new([list({
                        let mut all_8 = Vec::new();
                        let mut each_9 = Each::of(world, &skills).await?;
                        while let Some(thing_10) = each_9.next(world).await? {
                            let s = thing_10;
                            all_8.push({
                                let mut shown_11 = String::new();
                                shown_11.push_str("    · ");
                                shown_11 += &shown(world, &s, ' ', "").await?;
                                Val::from(shown_11)
                            });
                        }
                        all_8
                    })]),
                )
                .await?;
        }
        world
            .call(
                &lines,
                "append",
                Args::new([call(
                    world,
                    "hermes_cli.slash_exec:t",
                    Args::new([text("gateway.bundles.invoke_hint_plain")]),
                )
                .await?]),
            )
            .await?;
        call(
            world,
            "hermes_cli.slash_exec:CommandReply",
            Args::new([world
                .call(&text("\n"), "join", Args::new([lines.clone()]))
                .await?])
            .with("data", {
                let new_12 = NewDict::default();
                new_12.put(text("bundles"), bundles.clone());
                new_12.put(text("dir"), bundles_dir_2.clone());
                new_12.done()
            }),
        )
        .await
    })
}

/// `hermes_cli.slash_exec:_skill_commands`
fn skill_commands(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let get_skill_commands = world
                .look_up("agent.skill_commands:get_skill_commands")
                .await?;
            return Ok(Flow::Return({
                let first_2 = world
                    .call(&get_skill_commands, "__call__", Args::default())
                    .await?;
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.slash_exec:_exec_help`
fn exec_help(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ctx = locals.take("ctx");
        let gateway_help_lines = world
            .look_up("hermes_cli.commands:gateway_help_lines")
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .call(
                                &{
                                    let first_1 = world.get(&ctx, "args").await?;
                                    if world.is_true(&first_1).await? {
                                        first_1
                                    } else {
                                        text("")
                                    }
                                },
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "isdigit",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return call(
                world,
                "hermes_cli.slash_exec:_exec_commands",
                Args::new([ctx.clone()]),
            )
            .await;
        }
        let allowed = world
            .call(
                &world.get(&ctx, "options").await?,
                "get",
                Args::new([text("allowed_commands")]),
            )
            .await?;
        let lines = list({
            let mut all_2 = Vec::new();
            all_2.push(
                call(
                    world,
                    "hermes_cli.slash_exec:t",
                    Args::new([text("gateway.help.header")]),
                )
                .await?,
            );
            all_2.extend(
                world
                    .items(
                        &world
                            .call(
                                &gateway_help_lines,
                                "__call__",
                                Args::new([allowed.clone()]),
                            )
                            .await?,
                    )
                    .await?,
            );
            all_2
        });
        let skill_cmds = if allowed.is_none() {
            call(
                world,
                "hermes_cli.slash_exec:_skill_commands",
                Args::default(),
            )
            .await?
        } else {
            NewDict::default().done()
        };
        let mut done_3 = block(async {
            if world.is_true(&skill_cmds).await? {
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([call(
                            world,
                            "hermes_cli.slash_exec:t",
                            Args::new([text("gateway.help.skill_header")]).with(
                                "count",
                                call(world, "builtins:len", Args::new([skill_cmds.clone()]))
                                    .await?,
                            ),
                        )
                        .await?]),
                    )
                    .await?;
                let sorted_cmds =
                    call(world, "builtins:sorted", Args::new([skill_cmds.clone()])).await?;
                world
                    .call(
                        &lines,
                        "extend",
                        Args::new([list({
                            let mut all_4 = Vec::new();
                            let mut each_5 = Each::of(
                                world,
                                &item(
                                    world,
                                    &sorted_cmds,
                                    &slice(world, Val::None, Val::Int(10), Val::None).await?,
                                )
                                .await?,
                            )
                            .await?;
                            while let Some(thing_6) = each_5.next(world).await? {
                                let cmd = thing_6;
                                all_4.push({
                                    let mut shown_7 = String::new();
                                    shown_7.push_str("`");
                                    shown_7 += &shown(world, &cmd, ' ', "").await?;
                                    shown_7.push_str("` — ");
                                    shown_7 += &shown(
                                        world,
                                        &item(
                                            world,
                                            &item(world, &skill_cmds, &cmd).await?,
                                            &text("description"),
                                        )
                                        .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_7)
                                });
                            }
                            all_4
                        })]),
                    )
                    .await?;
                if ordered(
                    world,
                    &call(world, "builtins:len", Args::new([sorted_cmds.clone()])).await?,
                    &Val::Int(10),
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    world
                        .call(
                            &lines,
                            "append",
                            Args::new([call(
                                world,
                                "hermes_cli.slash_exec:t",
                                Args::new([text("gateway.help.more_use_commands")]).with(
                                    "count",
                                    op(
                                        world,
                                        Op::Sub,
                                        &call(
                                            world,
                                            "builtins:len",
                                            Args::new([sorted_cmds.clone()]),
                                        )
                                        .await?,
                                        &Val::Int(10),
                                    )
                                    .await?,
                                ),
                            )
                            .await?]),
                        )
                        .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_3 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_3 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.slash_exec:CommandReply",
            Args::new([world
                .call(&text("\n"), "join", Args::new([lines.clone()]))
                .await?])
            .with("format", text("markdown")),
        )
        .await
    })
}

/// `hermes_cli.slash_exec:_exec_commands`
fn exec_commands(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ctx = locals.take("ctx");
        let gateway_help_lines = world
            .look_up("hermes_cli.commands:gateway_help_lines")
            .await?;
        let mut requested_page = Val::None;
        let mut done_1 = block(async {
            requested_page = call(
                world,
                "builtins:int",
                Args::new([{
                    let first_2 = world
                        .call(
                            &{
                                let first_3 = world.get(&ctx, "args").await?;
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    text("")
                                }
                            },
                            "strip",
                            Args::default(),
                        )
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        Val::Int(1)
                    }
                }]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.slash_exec:CommandReply",
                            Args::new([call(
                                world,
                                "hermes_cli.slash_exec:t",
                                Args::new([text("gateway.commands.usage")]),
                            )
                            .await?])
                            .with("format", text("markdown")),
                        )
                        .await?,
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
        let allowed = world
            .call(
                &world.get(&ctx, "options").await?,
                "get",
                Args::new([text("allowed_commands")]),
            )
            .await?;
        let entries = call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &gateway_help_lines,
                    "__call__",
                    Args::new([allowed.clone()]),
                )
                .await?]),
        )
        .await?;
        let skill_cmds = if allowed.is_none() {
            call(
                world,
                "hermes_cli.slash_exec:_skill_commands",
                Args::default(),
            )
            .await?
        } else {
            NewDict::default().done()
        };
        let mut done_5 = block(async {
            if world.is_true(&skill_cmds).await? {
                world
                    .call(
                        &entries,
                        "extend",
                        Args::new([list(vec![
                            text(""),
                            call(
                                world,
                                "hermes_cli.slash_exec:t",
                                Args::new([text("gateway.commands.skill_header")]),
                            )
                            .await?,
                        ])]),
                    )
                    .await?;
                let mut each_6 = Each::of(
                    world,
                    &call(world, "builtins:sorted", Args::new([skill_cmds.clone()])).await?,
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let cmd = thing_7;
                    let desc = {
                        let first_8 = world
                            .call(
                                &world
                                    .call(
                                        &item(world, &skill_cmds, &cmd).await?,
                                        "get",
                                        Args::new([text("description"), text("")]),
                                    )
                                    .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?;
                        if world.is_true(&first_8).await? {
                            first_8
                        } else {
                            call(
                                world,
                                "hermes_cli.slash_exec:t",
                                Args::new([text("gateway.commands.default_desc")]),
                            )
                            .await?
                        }
                    };
                    world
                        .call(
                            &entries,
                            "append",
                            Args::new([{
                                let mut shown_9 = String::new();
                                shown_9.push_str("`");
                                shown_9 += &shown(world, &cmd, ' ', "").await?;
                                shown_9.push_str("` — ");
                                shown_9 += &shown(world, &desc, ' ', "").await?;
                                Val::from(shown_9)
                            }]),
                        )
                        .await?;
                }
            }
            let skill_command_collision_note = world
                .look_up("agent.skill_commands:skill_command_collision_note")
                .await?;
            let find_all_skills = world.look_up("tools.skills_tool:find_all_skills").await?;
            world
                .call(
                    &entries,
                    "extend",
                    Args::new([list({
                        let mut all_10 = Vec::new();
                        let mut each_11 = Each::of(
                            world,
                            &call(
                                world,
                                "builtins:filter",
                                Args::new([
                                    Val::None,
                                    call(
                                        world,
                                        "builtins:map",
                                        Args::new([
                                            skill_command_collision_note.clone(),
                                            call(
                                                world,
                                                "builtins:sorted",
                                                Args::new([list({
                                                    let mut all_13 = Vec::new();
                                                    let mut each_14 = Each::of(
                                                        world,
                                                        &world
                                                            .call(
                                                                &find_all_skills,
                                                                "__call__",
                                                                Args::default(),
                                                            )
                                                            .await?,
                                                    )
                                                    .await?;
                                                    while let Some(thing_15) =
                                                        each_14.next(world).await?
                                                    {
                                                        let s = thing_15;
                                                        all_13.push(
                                                            item(world, &s, &text("name")).await?,
                                                        );
                                                    }
                                                    all_13
                                                })]),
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
                        while let Some(thing_12) = each_11.next(world).await? {
                            let note = thing_12;
                            all_10.push({
                                let mut shown_16 = String::new();
                                shown_16.push_str("⚠ ");
                                shown_16 += &shown(world, &note, ' ', "").await?;
                                Val::from(shown_16)
                            });
                        }
                        all_10
                    })]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_17) = &done_5 {
            let error_17 = error_17.clone();
            if takes(world, &error_17, &world.name("builtins:Exception")?).await? {
                done_5 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&entries).await? {
            return call(
                world,
                "hermes_cli.slash_exec:CommandReply",
                Args::new([call(
                    world,
                    "hermes_cli.slash_exec:t",
                    Args::new([text("gateway.commands.none")]),
                )
                .await?])
                .with("format", text("markdown")),
            )
            .await;
        }
        let mut page_size = Val::None;
        let mut done_18 = block(async {
            page_size = call(
                world,
                "builtins:max",
                Args::new([
                    Val::Int(1),
                    call(
                        world,
                        "builtins:int",
                        Args::new([world
                            .call(
                                &world.get(&ctx, "options").await?,
                                "get",
                                Args::new([text("page_size"), Val::Int(20)]),
                            )
                            .await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_19) = &done_18 {
            let error_19 = error_19.clone();
            if takes(
                world,
                &error_19,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_18 = block(async {
                    page_size = Val::Int(20);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_18? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let total_pages = call(
            world,
            "builtins:max",
            Args::new([
                Val::Int(1),
                op(
                    world,
                    Op::Floor,
                    &op(
                        world,
                        Op::Sub,
                        &op(
                            world,
                            Op::Add,
                            &call(world, "builtins:len", Args::new([entries.clone()])).await?,
                            &page_size,
                        )
                        .await?,
                        &Val::Int(1),
                    )
                    .await?,
                    &page_size,
                )
                .await?,
            ]),
        )
        .await?;
        let page = call(
            world,
            "builtins:max",
            Args::new([
                Val::Int(1),
                call(
                    world,
                    "builtins:min",
                    Args::new([requested_page.clone(), total_pages.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        let start = op(
            world,
            Op::Mul,
            &op(world, Op::Sub, &page, &Val::Int(1)).await?,
            &page_size,
        )
        .await?;
        let lines = list({
            let mut all_20 = Vec::new();
            all_20.push(
                call(
                    world,
                    "hermes_cli.slash_exec:t",
                    Args::new([text("gateway.commands.header")])
                        .with(
                            "total",
                            call(world, "builtins:len", Args::new([entries.clone()])).await?,
                        )
                        .with("page", page.clone())
                        .with("total_pages", total_pages.clone()),
                )
                .await?,
            );
            all_20.push(text(""));
            all_20.extend(
                world
                    .items(
                        &item(
                            world,
                            &entries,
                            &slice(
                                world,
                                start.clone(),
                                op(world, Op::Add, &start, &page_size).await?,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                    )
                    .await?,
            );
            all_20
        });
        if ordered(world, &total_pages, &Val::Int(1), std::cmp::Ordering::is_gt).await? {
            let nav_parts = op(
                world,
                Op::Add,
                &if ordered(world, &page, &Val::Int(1), std::cmp::Ordering::is_gt).await? {
                    list(vec![
                        call(
                            world,
                            "hermes_cli.slash_exec:t",
                            Args::new([text("gateway.commands.nav_prev")])
                                .with("page", op(world, Op::Sub, &page, &Val::Int(1)).await?)
                                .with("command", text("help")),
                        )
                        .await?,
                    ])
                } else {
                    list(vec![])
                },
                &if ordered(world, &page, &total_pages, std::cmp::Ordering::is_lt).await? {
                    list(vec![
                        call(
                            world,
                            "hermes_cli.slash_exec:t",
                            Args::new([text("gateway.commands.nav_next")])
                                .with("page", op(world, Op::Add, &page, &Val::Int(1)).await?)
                                .with("command", text("help")),
                        )
                        .await?,
                    ])
                } else {
                    list(vec![])
                },
            )
            .await?;
            world
                .call(
                    &lines,
                    "extend",
                    Args::new([list(vec![
                        text(""),
                        world
                            .call(&text(" | "), "join", Args::new([nav_parts.clone()]))
                            .await?,
                    ])]),
                )
                .await?;
        }
        if !equal(world, &page, &requested_page).await? {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.slash_exec:t",
                        Args::new([text("gateway.commands.out_of_range")])
                            .with("requested", requested_page.clone())
                            .with("page", page.clone()),
                    )
                    .await?]),
                )
                .await?;
        }
        call(
            world,
            "hermes_cli.slash_exec:CommandReply",
            Args::new([world
                .call(&text("\n"), "join", Args::new([lines.clone()]))
                .await?])
            .with("format", text("markdown")),
        )
        .await
    })
}

/// `hermes_cli.slash_exec:resolve_executor`
fn resolve_executor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cmd_def = locals.take("cmd_def");
        world
            .call(
                &world.look_up("hermes_cli.slash_exec:EXECUTORS").await?,
                "get",
                Args::new([{
                    let first_1 = call(
                        world,
                        "builtins:getattr",
                        Args::new([cmd_def.clone(), text("execute"), Val::None]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                }]),
            )
            .await
    })
}

/// `hermes_cli.slash_exec:run_execute`
fn run_execute(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cmd_def = locals.take("cmd_def");
        let ctx = locals.take("ctx");
        let fn_ = call(
            world,
            "hermes_cli.slash_exec:resolve_executor",
            Args::new([cmd_def.clone()]),
        )
        .await?;
        Ok(if fn_.is_none() {
            Val::None
        } else {
            world
                .call(&fn_, "__call__", Args::new([ctx.clone()]))
                .await?
        })
    })
}

/// `hermes_cli.slash_exec:execute_command`
fn execute_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let ctx = locals.take("ctx");
        let resolve_command = world.look_up("hermes_cli.commands:resolve_command").await?;
        let cmd_def = world
            .call(&resolve_command, "__call__", Args::new([name.clone()]))
            .await?;
        let reply = if !cmd_def.is_none() {
            call(
                world,
                "hermes_cli.slash_exec:run_execute",
                Args::new([cmd_def.clone(), ctx.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        if reply.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:LookupError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("no registry-owned executor for /");
                        shown_1 += &shown(world, &name, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(reply.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.slash_exec:_exec_version", exec_version),
    code!("hermes_cli.slash_exec:_exec_profile", exec_profile),
    code!("hermes_cli.slash_exec:_exec_autoprune", exec_autoprune),
    code!("hermes_cli.slash_exec:_exec_bundles", exec_bundles),
    code!("hermes_cli.slash_exec:_skill_commands", skill_commands),
    code!("hermes_cli.slash_exec:_exec_help", exec_help),
    code!("hermes_cli.slash_exec:_exec_commands", exec_commands),
    code!("hermes_cli.slash_exec:resolve_executor", resolve_executor),
    code!("hermes_cli.slash_exec:run_execute", run_execute),
    code!("hermes_cli.slash_exec:execute_command", execute_command),
];
