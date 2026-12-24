//! `agent.skill_commands` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.skill_commands:append_user_instruction`
fn append_user_instruction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parts = locals.take("parts");
        let instruction = locals.take("instruction");
        let stable_prefix = op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &world
                    .call(&text("\n"), "join", Args::new([parts.clone()]))
                    .await?,
                &text("\n"),
            )
            .await?,
            &world
                .look_up("agent.skill_commands:_SINGLE_SKILL_INSTRUCTION")
                .await?,
        )
        .await?;
        world
            .call(
                &parts,
                "append",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(
                        world,
                        &world
                            .look_up("agent.skill_commands:_SINGLE_SKILL_INSTRUCTION")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1 += &shown(world, &instruction, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
        Ok(stable_prefix.clone())
    })
}

/// `agent.skill_commands:skills_loaded_by_scaffold`
fn skills_loaded_by_scaffold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        if !(world
            .is_instance(&content, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        if world
            .is_true(
                &world
                    .call(
                        &content,
                        "startswith",
                        Args::new([world
                            .look_up("agent.skill_commands:_AUTO_LOAD_PREFIX")
                            .await?]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(
                if world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .look_up("agent.skill_commands:_AUTO_LOAD_HEADER_RE")
                                    .await?,
                                "match",
                                Args::new([content.clone()]),
                            )
                            .await?,
                    )
                    .await?
                {
                    list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(
                            world,
                            &world
                                .call(
                                    &world
                                        .look_up("agent.skill_commands:_AUTO_LOAD_HEADER_RE")
                                        .await?,
                                    "finditer",
                                    Args::new([content.clone()]),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let m = thing_3;
                            all_1.push(world.call(&m, "group", Args::new([Val::Int(1)])).await?);
                        }
                        all_1
                    })
                } else {
                    list(vec![])
                },
            );
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &content,
                        "startswith",
                        Args::new([world
                            .look_up("agent.skill_commands:_SKILL_INVOCATION_PREFIX")
                            .await?]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(list(vec![]));
        }
        let header = item(
            world,
            &world
                .call(&content, "split", Args::new([text("\n"), Val::Int(1)]))
                .await?,
            &Val::Int(0),
        )
        .await?;
        if contains(
            world,
            &header,
            &world.look_up("agent.skill_commands:_BUNDLE_MARKER").await?,
        )
        .await?
        {
            let loaded = world
                .call(
                    &world
                        .look_up("agent.skill_commands:_BUNDLE_LOADED_RE")
                        .await?,
                    "search",
                    Args::new([content.clone()]),
                )
                .await?;
            return Ok(if world.is_true(&loaded).await? {
                list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(
                        world,
                        &world
                            .call(
                                &world
                                    .call(&loaded, "group", Args::new([Val::Int(1)]))
                                    .await?,
                                "split",
                                Args::new([text(",")]),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let n = thing_6;
                        if !(world
                            .is_true(&world.call(&n, "strip", Args::default()).await?)
                            .await?)
                        {
                            continue;
                        }
                        all_4.push(world.call(&n, "strip", Args::default()).await?);
                    }
                    all_4
                })
            } else {
                list(vec![])
            });
        }
        let match_ = world
            .call(
                &world.look_up("agent.skill_commands:_SKILL_NAME_RE").await?,
                "match",
                Args::new([content.clone()]),
            )
            .await?;
        Ok(
            if world
                .is_true(
                    &world
                        .call(
                            &header,
                            "endswith",
                            Args::new([world
                                .look_up("agent.skill_commands:_SINGLE_SKILL_MARKER")
                                .await?]),
                        )
                        .await?,
                )
                .await?
                && world.is_true(&match_).await?
                && world
                    .is_true(
                        &world
                            .call(&match_, "group", Args::new([Val::Int(1)]))
                            .await?,
                    )
                    .await?
            {
                list(vec![
                    world
                        .call(&match_, "group", Args::new([Val::Int(1)]))
                        .await?,
                ])
            } else {
                list(vec![])
            },
        )
    })
}

/// `agent.skill_commands:_inject_skill_config`
fn inject_skill_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let loaded_skill = locals.take("loaded_skill");
        let parts = locals.take("parts");
        let mut done_1 = block(async {
            let extract_skill_config_vars = world
                .look_up("agent.skill_utils:extract_skill_config_vars")
                .await?;
            let parse_frontmatter = world.look_up("agent.skill_utils:parse_frontmatter").await?;
            let resolve_skill_config_values = world
                .look_up("agent.skill_utils:resolve_skill_config_values")
                .await?;
            let raw_content = call(
                world,
                "builtins:str",
                Args::new([{
                    let first_3 = world
                        .call(&loaded_skill, "get", Args::new([text("raw_content")]))
                        .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        {
                            let first_2 = world
                                .call(&loaded_skill, "get", Args::new([text("content")]))
                                .await?;
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                text("")
                            }
                        }
                    }
                }]),
            )
            .await?;
            let [part_4, part_5] = unpack(
                world,
                &world
                    .call(
                        &parse_frontmatter,
                        "__call__",
                        Args::new([raw_content.clone()]),
                    )
                    .await?,
            )
            .await?;
            let frontmatter = part_4;
            let _unused = part_5;
            let resolved = world
                .call(
                    &resolve_skill_config_values,
                    "__call__",
                    Args::new([world
                        .call(
                            &extract_skill_config_vars,
                            "__call__",
                            Args::new([frontmatter.clone()]),
                        )
                        .await?]),
                )
                .await?;
            if !world.is_true(&resolved).await? {
                return Ok(Flow::Return(Val::None));
            }
            world.call(&parts, "append", Args::new([text("")])).await?;
            world
                .call(
                    &parts,
                    "append",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("[Skill config (from ");
                        shown_6 += &shown(
                            world,
                            &call(
                                world,
                                "agent.skill_commands:display_hermes_home",
                                Args::default(),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_6.push_str("/config.yaml):");
                        Val::from(shown_6)
                    }]),
                )
                .await?;
            world
                .call(
                    &parts,
                    "extend",
                    Args::new([list({
                        let mut all_7 = Vec::new();
                        let mut each_8 = Each::of(
                            world,
                            &world.call(&resolved, "items", Args::default()).await?,
                        )
                        .await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let [part_10, part_11] = unpack(world, &thing_9).await?;
                            let key = part_10;
                            let value = part_11;
                            all_7.push({
                                let mut shown_12 = String::new();
                                shown_12.push_str("  ");
                                shown_12 += &shown(world, &key, ' ', "").await?;
                                shown_12.push_str(" = ");
                                shown_12 += &shown(
                                    world,
                                    &if world.is_true(&value).await? {
                                        call(world, "builtins:str", Args::new([value.clone()]))
                                            .await?
                                    } else {
                                        text("(not set)")
                                    },
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_12)
                            });
                        }
                        all_7
                    })]),
                )
                .await?;
            world.call(&parts, "append", Args::new([text("]")])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_13) = &done_1 {
            let error_13 = error_13.clone();
            if takes(world, &error_13, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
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

/// `agent.skill_commands:_setup_note`
fn setup_note(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let loaded_skill = locals.take("loaded_skill");
        if world
            .is_true(
                &world
                    .call(&loaded_skill, "get", Args::new([text("setup_skipped")]))
                    .await?,
            )
            .await?
        {
            return world
                .look_up("agent.skill_commands:_SETUP_SKIPPED_NOTE")
                .await;
        }
        Ok({
            let first_2 = world
                .call(
                    &loaded_skill,
                    "get",
                    Args::new([text("gateway_setup_hint")]),
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = if world
                        .is_true(
                            &world
                                .call(&loaded_skill, "get", Args::new([text("setup_needed")]))
                                .await?,
                        )
                        .await?
                    {
                        world
                            .call(&loaded_skill, "get", Args::new([text("setup_note")]))
                            .await?
                    } else {
                        Val::None
                    };
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::None
                    }
                }
            }
        })
    })
}

/// `agent.skill_commands:_supporting_files`
fn supporting_files(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let loaded_skill = locals.take("loaded_skill");
        let skill_dir = locals.take("skill_dir");
        let linked = world
            .call(
                &{
                    let first_1 = world
                        .call(&loaded_skill, "get", Args::new([text("linked_files")]))
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                },
                "values",
                Args::default(),
            )
            .await?;
        let mut supporting = list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &linked).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let entries = thing_4;
                if !(world
                    .is_instance(&entries, &world.name("builtins:list")?)
                    .await?)
                {
                    continue;
                }
                let mut each_5 = Each::of(world, &entries).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let entry = thing_6;
                    all_2.push(
                        world
                            .call(
                                &call(
                                    world,
                                    "agent.skill_commands:Path",
                                    Args::new([entry.clone()]),
                                )
                                .await?,
                                "as_posix",
                                Args::default(),
                            )
                            .await?,
                    );
                }
            }
            all_2
        });
        if !world.is_true(&supporting).await? && world.is_true(&skill_dir).await? {
            let mut each_7 = Each::of(
                world,
                &Val::tuple([
                    text("references"),
                    text("templates"),
                    text("scripts"),
                    text("assets"),
                ]),
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let subdir = thing_8;
                let files = call(
                    world,
                    "builtins:sorted",
                    Args::new([world
                        .call(
                            &op(world, Op::Div, &skill_dir, &subdir).await?,
                            "rglob",
                            Args::new([text("*")]),
                        )
                        .await?]),
                )
                .await?;
                supporting = change(
                    world,
                    Op::Add,
                    &supporting,
                    &list({
                        let mut all_9 = Vec::new();
                        let mut each_10 = Each::of(world, &files).await?;
                        while let Some(thing_11) = each_10.next(world).await? {
                            let f = thing_11;
                            if !(world
                                .is_true(&world.call(&f, "is_file", Args::default()).await?)
                                .await?
                                && !(world
                                    .is_true(&world.call(&f, "is_symlink", Args::default()).await?)
                                    .await?))
                            {
                                continue;
                            }
                            all_9.push(
                                world
                                    .call(
                                        &world
                                            .call(&f, "relative_to", Args::new([skill_dir.clone()]))
                                            .await?,
                                        "as_posix",
                                        Args::default(),
                                    )
                                    .await?,
                            );
                        }
                        all_9
                    }),
                )
                .await?;
            }
        }
        Ok(supporting.clone())
    })
}

/// `agent.skill_commands:_scaffold_header`
fn scaffold_header(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let subject = locals.take("subject");
        let loaded_names = locals.take("loaded_names");
        let lead_lines = locals.take("lead_lines");
        let missing = locals.take("missing");
        let disabled = locals.take("disabled");
        let extra_instruction = locals.take("extra_instruction");
        let user_instruction = locals.take("user_instruction");
        let mut lines = list({
            let mut all_1 = Vec::new();
            all_1.push({
                let mut shown_2 = String::new();
                shown_2.push_str("[IMPORTANT: The user has invoked the ");
                shown_2 += &shown(world, &subject, ' ', "").await?;
                shown_2.push_str(", loading ");
                shown_2 += &shown(
                    world,
                    &call(world, "builtins:len", Args::new([loaded_names.clone()])).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str(
                    " skills together. Treat every skill below as active guidance for this turn.]",
                );
                Val::from(shown_2)
            });
            all_1.push(text(""));
            all_1.extend(
                world
                    .items(&{
                        let first_3 = lead_lines.clone();
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            list(vec![])
                        }
                    })
                    .await?,
            );
            all_1.push({
                let mut shown_4 = String::new();
                shown_4.push_str("Skills loaded: ");
                shown_4 += &shown(
                    world,
                    &world
                        .call(&text(", "), "join", Args::new([loaded_names.clone()]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_4)
            });
            all_1
        });
        if world.is_true(&missing).await? {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("Skills missing (skipped): ");
                        shown_5 += &shown(
                            world,
                            &world
                                .call(&text(", "), "join", Args::new([missing.clone()]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_5)
                    }]),
                )
                .await?;
        }
        if world.is_true(&disabled).await? {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("Skills disabled for this platform (skipped): ");
                        shown_6 += &shown(
                            world,
                            &world
                                .call(&text(", "), "join", Args::new([disabled.clone()]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_6)
                    }]),
                )
                .await?;
        }
        if world.is_true(&extra_instruction).await? {
            lines = change(
                world,
                Op::Add,
                &lines,
                &list(vec![text(""), {
                    let mut shown_7 = String::new();
                    shown_7.push_str("Bundle instruction: ");
                    shown_7 += &shown(world, &extra_instruction, ' ', "").await?;
                    Val::from(shown_7)
                }]),
            )
            .await?;
        }
        if world.is_true(&user_instruction).await? {
            lines = change(
                world,
                Op::Add,
                &lines,
                &list(vec![text(""), {
                    let mut shown_8 = String::new();
                    shown_8.push_str("User instruction: ");
                    shown_8 += &shown(world, &user_instruction, ' ', "").await?;
                    Val::from(shown_8)
                }]),
            )
            .await?;
        }
        world
            .call(&text("\n"), "join", Args::new([lines.clone()]))
            .await
    })
}

/// `agent.skill_commands:skill_commands_reload_generation`
fn skill_commands_reload_generation(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .look_up("agent.skill_commands:_reload_generation")
            .await
    })
}

/// `agent.skill_commands:_load_skill_blocks`
fn load_skill_blocks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let identifiers = locals.take("identifiers");
        let load = locals.take("load");
        let activation_note = locals.take("activation_note");
        let task_id = locals.take("task_id");
        let missing_label = locals.take("missing_label");
        let disabled_names = locals.take("disabled_names");
        let disabled_as_missing = locals.take("disabled_as_missing");
        let already_loaded = locals.take("already_loaded");
        let loaded_names = list(vec![]);
        let missing = list(vec![]);
        let disabled = list(vec![]);
        let blocks = list(vec![]);
        let seen = call(world, "builtins:set", Args::default()).await?;
        let mut each_1 = Each::of(world, &identifiers).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let identifier = thing_2;
            if !world.is_true(&identifier).await? || (contains(world, &seen, &identifier).await?) {
                continue;
            }
            world
                .call(&seen, "add", Args::new([identifier.clone()]))
                .await?;
            let loaded = world
                .call(&load, "__call__", Args::new([identifier.clone()]))
                .await?;
            if !world.is_true(&loaded).await? {
                world
                    .call(
                        &missing,
                        "append",
                        Args::new([world
                            .call(&missing_label, "__call__", Args::new([identifier.clone()]))
                            .await?]),
                    )
                    .await?;
                continue;
            }
            let skill_name = item(world, &loaded, &Val::Int(2)).await?;
            if world.is_true(&disabled_names).await?
                && ((contains(world, &disabled_names, &skill_name).await?)
                    || (contains(world, &disabled_names, &identifier).await?)
                    || ((contains(world, &skill_name, &text(":")).await?)
                        && (contains(
                            world,
                            &disabled_names,
                            &item(
                                world,
                                &world
                                    .call(&skill_name, "split", Args::new([text(":"), Val::Int(1)]))
                                    .await?,
                                &Val::Int(1),
                            )
                            .await?,
                        )
                        .await?)))
            {
                if world.is_true(&disabled_as_missing).await? {
                    world
                        .call(&missing, "append", Args::new([identifier.clone()]))
                        .await?;
                } else {
                    world
                        .call(
                            &disabled,
                            "append",
                            Args::new([{
                                let first_3 = skill_name.clone();
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    identifier.clone()
                                }
                            }]),
                        )
                        .await?;
                }
                continue;
            }
            if world.is_true(&already_loaded).await?
                && (contains(world, &already_loaded, &skill_name).await?)
            {
                world
                    .call(&loaded_names, "append", Args::new([skill_name.clone()]))
                    .await?;
                continue;
            }
            world
                .call(
                    &blocks,
                    "append",
                    Args::new([call(
                        world,
                        "agent.skill_commands:_render_skill_block",
                        Args::new([
                            loaded.clone(),
                            world
                                .call(
                                    &activation_note,
                                    "__call__",
                                    Args::new([skill_name.clone()]),
                                )
                                .await?,
                            task_id.clone(),
                        ]),
                    )
                    .await?]),
                )
                .await?;
            world
                .call(&loaded_names, "append", Args::new([skill_name.clone()]))
                .await?;
        }
        Ok(Val::tuple([
            loaded_names.clone(),
            missing.clone(),
            disabled.clone(),
            blocks.clone(),
        ]))
    })
}

/// `agent.skill_commands:<lambda>:961`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let ident = locals.take("ident");
        Ok(ident.clone())
    })
}

/// `agent.skill_commands:resolve_auto_load_skills`
fn resolve_auto_load_skills(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut user_config = locals.take("user_config");
        if user_config.is_none() {
            let mut done_1 = block(async {
                let load_config_readonly = world
                    .look_up("hermes_cli.config:load_config_readonly")
                    .await?;
                user_config = world
                    .call(&load_config_readonly, "__call__", Args::default())
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
                        return Ok(Flow::Return(list(vec![])));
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
        let skills_block = if world
            .is_instance(&user_config, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&user_config, "get", Args::new([text("skills")]))
                .await?
        } else {
            Val::None
        };
        let auto_load = if world
            .is_instance(&skills_block, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&skills_block, "get", Args::new([text("auto_load")]))
                .await?
        } else {
            Val::None
        };
        if !(world
            .is_instance(&auto_load, &world.name("builtins:list")?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let names = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &auto_load).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let entry = thing_5;
                if !(world
                    .is_instance(&entry, &world.name("builtins:str")?)
                    .await?
                    && world
                        .is_true(&world.call(&entry, "strip", Args::default()).await?)
                        .await?)
                {
                    continue;
                }
                all_3.push(world.call(&entry, "strip", Args::default()).await?);
            }
            all_3
        });
        call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([names.clone()]),
                )
                .await?]),
        )
        .await
    })
}

/// `agent.skill_commands:build_auto_load_prompt`
fn build_auto_load_prompt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_id = locals.shared("task_id");
        let user_config = locals.take("user_config");
        let home_override = locals.take("home_override");
        let reset_hermes_home_override = world
            .look_up("hermes_constants:reset_hermes_home_override")
            .await?;
        let set_hermes_home_override = world
            .look_up("hermes_constants:set_hermes_home_override")
            .await?;
        if world
            .is_true(&call(world, "agent.skill_commands:_skills_off", Args::default()).await?)
            .await?
        {
            return Ok(Val::tuple([text(""), list(vec![]), list(vec![])]));
        }
        let home_token = if !home_override.is_none() {
            world
                .call(
                    &set_hermes_home_override,
                    "__call__",
                    Args::new([
                        call(world, "builtins:str", Args::new([home_override.clone()])).await?,
                    ]),
                )
                .await?
        } else {
            Val::None
        };
        let done_1 = block(async {
            let auto_skills = call(
                world,
                "agent.skill_commands:resolve_auto_load_skills",
                Args::new([user_config.clone()]),
            )
            .await?;
            if !world.is_true(&auto_skills).await? {
                return Ok(Flow::Return(Val::tuple([
                    text(""),
                    list(vec![]),
                    list(vec![]),
                ])));
            }
            let [part_2, part_3, part_4, part_5] = unpack(
                world,
                &call(
                    world,
                    "agent.skill_commands:_load_skill_blocks",
                    Args::new([
                        auto_skills.clone(),
                        world.closure(
                            "agent.skill_commands:build_auto_load_prompt.<locals>.<lambda>",
                            &[],
                            build_auto_load_prompt_lambda,
                            vec![Param {
                                name: "identifier",
                                kind: "",
                                default: None,
                            }],
                            &[("task_id", &task_id)],
                        ),
                        world.closure(
                            "agent.skill_commands:build_auto_load_prompt.<locals>.<lambda>",
                            &[],
                            build_auto_load_prompt_lambda_2,
                            vec![Param {
                                name: "name",
                                kind: "",
                                default: None,
                            }],
                            &[],
                        ),
                        task_id.get(),
                    ])
                    .with(
                        "disabled_names",
                        call(
                            world,
                            "agent.skill_commands:_disabled_skill_names",
                            Args::default(),
                        )
                        .await?,
                    )
                    .with("disabled_as_missing", Val::Bool(true)),
                )
                .await?,
            )
            .await?;
            let loaded_names = part_2;
            let missing = part_3;
            let _disabled = part_4;
            let prompt_parts = part_5;
            return Ok(Flow::Return(Val::tuple([
                world
                    .call(&text("\n\n"), "join", Args::new([prompt_parts.clone()]))
                    .await?,
                loaded_names.clone(),
                missing.clone(),
            ])));
        })
        .await;
        let end_6 = block(async {
            if !home_token.is_none() {
                world
                    .call(
                        &reset_hermes_home_override,
                        "__call__",
                        Args::new([home_token.clone()]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_6 {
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

/// `agent.skill_commands:build_auto_load_prompt.<locals>.<lambda>`
fn build_auto_load_prompt_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let identifier = locals.take("identifier");
        let task_id = locals.shared("task_id");
        Ok(call(
            world,
            "agent.skill_commands:_load_skill_payload",
            Args::new([identifier.clone()]).with("task_id", task_id.get()),
        )
        .await?)
    })
}

/// `agent.skill_commands:build_auto_load_prompt.<locals>.<lambda>`
fn build_auto_load_prompt_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("[IMPORTANT: The \"");
            shown_1 += &shown(world, &name, ' ', "").await?;
            shown_1.push_str("\" skill is auto-loaded via config (skills.auto_load). Treat its instructions as active guidance for the duration of this session unless the user overrides them.]");
            Val::from(shown_1)
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.skill_commands:append_user_instruction",
        append_user_instruction
    ),
    code!(
        "agent.skill_commands:skills_loaded_by_scaffold",
        skills_loaded_by_scaffold
    ),
    code!(
        "agent.skill_commands:_inject_skill_config",
        inject_skill_config
    ),
    code!("agent.skill_commands:_setup_note", setup_note),
    code!("agent.skill_commands:_supporting_files", supporting_files),
    code!("agent.skill_commands:_scaffold_header", scaffold_header),
    code!(
        "agent.skill_commands:skill_commands_reload_generation",
        skill_commands_reload_generation
    ),
    code!("agent.skill_commands:_load_skill_blocks", load_skill_blocks),
    code!("agent.skill_commands:<lambda>:961", lambda),
    code!(
        "agent.skill_commands:resolve_auto_load_skills",
        resolve_auto_load_skills
    ),
    code!(
        "agent.skill_commands:build_auto_load_prompt",
        build_auto_load_prompt
    ),
];
