//! `agent.skill_utils` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.skill_utils:skill_matches_platform_list`
fn skill_matches_platform_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut platforms = locals.take("platforms");
        if !world.is_true(&platforms).await? {
            return Ok(Val::Bool(true));
        }
        if !(world
            .is_instance(&platforms, &world.name("builtins:list")?)
            .await?)
        {
            platforms = list(vec![platforms.clone()]);
        }
        let current = world.look_up("sys:platform").await?;
        let mut each_1 = Each::of(world, &platforms).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let platform = thing_2;
            let normalized = world
                .call(
                    &world
                        .call(
                            &call(world, "builtins:str", Args::new([platform.clone()])).await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            let mapped = world
                .call(
                    &world.look_up("agent.skill_utils:PLATFORM_MAP").await?,
                    "get",
                    Args::new([normalized.clone(), normalized.clone()]),
                )
                .await?;
            if world
                .is_true(
                    &world
                        .call(&current, "startswith", Args::new([mapped.clone()]))
                        .await?,
                )
                .await?
            {
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `agent.skill_utils:skill_matches_platform`
fn skill_matches_platform(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let frontmatter = locals.take("frontmatter");
        call(
            world,
            "agent.skill_utils:skill_matches_platform_list",
            Args::new([world
                .call(&frontmatter, "get", Args::new([text("platforms")]))
                .await?]),
        )
        .await
    })
}

/// `agent.skill_utils:_detect_kanban`
fn detect_kanban(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .is_true(&call(world, "os:getenv", Args::new([text("HERMES_KANBAN_TASK")])).await?)
            .await?
            || world
                .is_true(&call(world, "os:getenv", Args::new([text("HERMES_KANBAN_BOARD")])).await?)
                .await?
        {
            let mut owned = Val::None;
            let mut done_1 = block(async {
                let is_dispatcher_owned_worker_context = world
                    .look_up("agent.delegation_context:is_dispatcher_owned_worker_context")
                    .await?;
                owned = world
                    .call(
                        &is_dispatcher_owned_worker_context,
                        "__call__",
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
                        owned = Val::Bool(true);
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
            if world.is_true(&owned).await? {
                return Ok(Val::Bool(true));
            }
        }
        let mut done_3 = block(async {
            let profile_has_kanban_toolset = world
                .look_up("tools.kanban_tools:_profile_has_kanban_toolset")
                .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(&profile_has_kanban_toolset, "__call__", Args::default())
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.skill_utils:_detect_docker`
fn detect_docker(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let is_container = world.look_up("hermes_constants:is_container").await?;
            return Ok(Flow::Return(
                world
                    .call(&is_container, "__call__", Args::default())
                    .await?,
            ));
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
        Ok(Val::None)
    })
}

/// `agent.skill_utils:<lambda>:150`
fn lambda(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = call(world, "posixpath:isdir", Args::new([text("/run/s6")])).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "posixpath:isdir",
                    Args::new([text("/package/admin/s6-overlay")]),
                )
                .await?
            }
        })
    })
}

/// `agent.skill_utils:_detect_environment`
fn detect_environment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        if (!equal(world, &env, &text("kanban")).await?)
            && (contains(
                world,
                &world.look_up("agent.skill_utils:_ENV_DETECT_CACHE").await?,
                &env,
            )
            .await?)
        {
            return item(
                world,
                &world.look_up("agent.skill_utils:_ENV_DETECT_CACHE").await?,
                &env,
            )
            .await;
        }
        let detector = world
            .call(
                &world.look_up("agent.skill_utils:_ENV_DETECTORS").await?,
                "get",
                Args::new([env.clone()]),
            )
            .await?;
        let result = if world.is_true(&detector).await? {
            world.call(&detector, "__call__", Args::default()).await?
        } else {
            Val::Bool(true)
        };
        let new_1 = result.clone();
        put_item(
            world,
            &world.look_up("agent.skill_utils:_ENV_DETECT_CACHE").await?,
            &env,
            new_1,
        )
        .await?;
        Ok(result.clone())
    })
}

/// `agent.skill_utils:skill_matches_environment`
fn skill_matches_environment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let frontmatter = locals.take("frontmatter");
        let environments = world
            .call(&frontmatter, "get", Args::new([text("environments")]))
            .await?;
        if !world.is_true(&environments).await? {
            return Ok(Val::Bool(true));
        }
        let tags = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &if world
                    .is_instance(&environments, &world.name("builtins:list")?)
                    .await?
                {
                    environments.clone()
                } else {
                    list(vec![environments.clone()])
                },
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let env = thing_3;
                all_1.push(
                    world
                        .call(
                            &world
                                .call(
                                    &call(world, "builtins:str", Args::new([env.clone()])).await?,
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                );
            }
            all_1
        });
        Ok(Val::Bool({
            let mut found_4 = false;
            let mut each_6 = Each::of(world, &tags).await?;
            'search_5: while let Some(thing_7) = each_6.next(world).await? {
                let tag = thing_7;
                if !world.is_true(&tag).await? {
                    continue;
                }
                if (world
                    .is_true(
                        &call(
                            world,
                            "agent.skill_utils:_detect_environment",
                            Args::new([tag.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    found_4 = true;
                    break 'search_5;
                }
            }
            found_4
        }))
    })
}

/// `agent.skill_utils:skill_matches_apps`
fn skill_matches_apps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let frontmatter = locals.take("frontmatter");
        let names = world
            .call(&frontmatter, "get", Args::new([text("requires_apps")]))
            .await?;
        if !world.is_true(&names).await? {
            return Ok(Val::Bool(true));
        }
        let declaration = world.look_up("hermes_platform.declaration").await?;
        let availability = world
            .look_up("hermes_platform.resolver.availability:availability")
            .await?;
        let mut each_1 = Each::of(
            world,
            &if world
                .is_instance(&names, &world.name("builtins:list")?)
                .await?
            {
                names.clone()
            } else {
                list(vec![names.clone()])
            },
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            let decl = world
                .call(
                    &declaration,
                    "lookup",
                    Args::new([world
                        .call(
                            &call(world, "builtins:str", Args::new([name.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
            if decl.is_none() || (world.get(&decl, "app").await?.is_none()) {
                return Ok(Val::Bool(false));
            }
            if !(world
                .is_true(
                    &world
                        .get(
                            &world
                                .call(&availability, "__call__", Args::new([decl.clone()]))
                                .await?,
                            "offerable",
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Val::Bool(false));
            }
        }
        Ok(Val::Bool(true))
    })
}

/// `agent.skill_utils:_external_dirs_cache_clear`
fn external_dirs_cache_clear(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world
                    .look_up("agent.skill_utils:_EXTERNAL_DIRS_CACHE")
                    .await?,
                "clear",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `agent.skill_utils:display_skill_create_dir`
fn display_skill_create_dir(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let display_hermes_home = world
            .look_up("hermes_constants:display_hermes_home")
            .await?;
        let create_dir = call(
            world,
            "agent.skill_utils:get_skill_create_dir",
            Args::default(),
        )
        .await?;
        if create_dir.is_none() {
            return Ok({
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &world
                        .call(&display_hermes_home, "__call__", Args::default())
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("/skills/");
                Val::from(shown_1)
            });
        }
        if world
            .is_true(
                &world
                    .call(
                        &create_dir,
                        "is_relative_to",
                        Args::new([world
                            .call(
                                &world.look_up("agent.skill_utils:Path").await?,
                                "home",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?,
            )
            .await?
        {
            return op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &text("~/"),
                    &world
                        .call(
                            &world
                                .call(
                                    &create_dir,
                                    "relative_to",
                                    Args::new([world
                                        .call(
                                            &world.look_up("agent.skill_utils:Path").await?,
                                            "home",
                                            Args::default(),
                                        )
                                        .await?]),
                                )
                                .await?,
                            "as_posix",
                            Args::default(),
                        )
                        .await?,
                )
                .await?,
                &text("/"),
            )
            .await;
        }
        op(
            world,
            Op::Add,
            &world.call(&create_dir, "as_posix", Args::default()).await?,
            &text("/"),
        )
        .await
    })
}

/// `agent.skill_utils:provably_same_skill`
fn provably_same_skill(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let skill_mds = locals.take("skill_mds");
        let mut done_1 = block(async {
            if equal(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([set(world, {
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(world, &skill_mds).await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let p = thing_4;
                            all_2.push(
                                call(world, "posixpath:realpath", Args::new([p.clone()])).await?,
                            );
                        }
                        all_2
                    })
                    .await?]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(true)));
            }
            return Ok(Flow::Return(Val::Bool(
                equal(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([set(world, {
                            let mut all_5 = Vec::new();
                            let mut each_6 = Each::of(world, &skill_mds).await?;
                            while let Some(thing_7) = each_6.next(world).await? {
                                let p = thing_7;
                                all_5.push(
                                    world
                                        .call(
                                            &call(
                                                world,
                                                "hashlib:sha256",
                                                Args::new([world
                                                    .call(
                                                        &call(
                                                            world,
                                                            "agent.skill_utils:Path",
                                                            Args::new([p.clone()]),
                                                        )
                                                        .await?,
                                                        "read_bytes",
                                                        Args::default(),
                                                    )
                                                    .await?]),
                                            )
                                            .await?,
                                            "hexdigest",
                                            Args::default(),
                                        )
                                        .await?,
                                );
                            }
                            all_5
                        })
                        .await?]),
                    )
                    .await?,
                    &Val::Int(1),
                )
                .await?,
            )));
        })
        .await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:OSError")?).await? {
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

/// `agent.skill_utils:skill_candidate_rank`
fn skill_candidate_rank(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut skill_md = locals.take("skill_md");
        let root = locals.take("root");
        skill_md = call(
            world,
            "agent.skill_utils:Path",
            Args::new([skill_md.clone()]),
        )
        .await?;
        Ok(Val::tuple([
            Val::Bool(
                !equal(
                    world,
                    &world.get(&skill_md, "name").await?,
                    &text("SKILL.md"),
                )
                .await?,
            ),
            call(
                world,
                "builtins:len",
                Args::new([world
                    .get(
                        &world
                            .call(&skill_md, "relative_to", Args::new([root.clone()]))
                            .await?,
                        "parts",
                    )
                    .await?]),
            )
            .await?,
        ]))
    })
}

/// `agent.skill_utils:pick_skill_candidate`
fn pick_skill_candidate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let candidates = locals.shared("candidates");
        let top = call(
            world,
            "builtins:min",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &candidates.get()).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let c = thing_3;
                    all_1.push(item(world, &c, &Val::Int(0)).await?);
                }
                all_1
            })]),
        )
        .await?;
        let contenders = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([candidates.get()])).await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let [part_7, part_8] = unpack(world, &thing_6).await?;
                let i = part_7;
                let c = part_8;
                if !(equal(world, &item(world, &c, &Val::Int(0)).await?, &top).await?) {
                    continue;
                }
                all_4.push(i.clone());
            }
            all_4
        });
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([contenders.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?)
            && (equal(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([set(world, {
                        let mut all_9 = Vec::new();
                        let mut each_10 = Each::of(world, &contenders).await?;
                        while let Some(thing_11) = each_10.next(world).await? {
                            let i = thing_11;
                            all_9.push(
                                item(
                                    world,
                                    &item(world, &candidates.get(), &i).await?,
                                    &Val::Int(1),
                                )
                                .await?,
                            );
                        }
                        all_9
                    })
                    .await?]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "agent.skill_utils:provably_same_skill",
                        Args::new([list({
                            let mut all_12 = Vec::new();
                            let mut each_13 = Each::of(world, &contenders).await?;
                            while let Some(thing_14) = each_13.next(world).await? {
                                let i = thing_14;
                                all_12.push(
                                    item(
                                        world,
                                        &item(world, &candidates.get(), &i).await?,
                                        &Val::Int(3),
                                    )
                                    .await?,
                                );
                            }
                            all_12
                        })]),
                    )
                    .await?,
                )
                .await?
        {
            let ranked = call(
                world,
                "builtins:sorted",
                Args::new([contenders.clone()]).with(
                    "key",
                    world.closure(
                        "agent.skill_utils:pick_skill_candidate.<locals>.<lambda>",
                        &[],
                        pick_skill_candidate_lambda,
                        vec![Param {
                            name: "i",
                            kind: "",
                            default: None,
                        }],
                        &[("candidates", &candidates)],
                    ),
                ),
            )
            .await?;
            if !equal(
                world,
                &item(
                    world,
                    &item(
                        world,
                        &candidates.get(),
                        &item(world, &ranked, &Val::Int(0)).await?,
                    )
                    .await?,
                    &Val::Int(2),
                )
                .await?,
                &item(
                    world,
                    &item(
                        world,
                        &candidates.get(),
                        &item(world, &ranked, &Val::Int(1)).await?,
                    )
                    .await?,
                    &Val::Int(2),
                )
                .await?,
            )
            .await?
            {
                return Ok(Val::tuple([
                    item(world, &ranked, &Val::Int(0)).await?,
                    contenders.clone(),
                ]));
            }
        }
        Ok(Val::tuple([
            if equal(
                world,
                &call(world, "builtins:len", Args::new([contenders.clone()])).await?,
                &Val::Int(1),
            )
            .await?
            {
                item(world, &contenders, &Val::Int(0)).await?
            } else {
                Val::None
            },
            contenders.clone(),
        ]))
    })
}

/// `agent.skill_utils:pick_skill_candidate.<locals>.<lambda>`
fn pick_skill_candidate_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let i = locals.take("i");
        let candidates = locals.shared("candidates");
        Ok(item(
            world,
            &item(world, &candidates.get(), &i).await?,
            &Val::Int(2),
        )
        .await?)
    })
}

/// `agent.skill_utils:is_disabled_entry`
fn is_disabled_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let disabled = locals.take("disabled");
        Ok(Val::Bool(
            !(world
                .is_true(
                    &world
                        .call(
                            &disabled,
                            "isdisjoint",
                            Args::new([op(
                                world,
                                Op::Sub,
                                &set(
                                    world,
                                    vec![
                                        call(
                                            world,
                                            "builtins:str",
                                            Args::new([item(world, &entry, &text("name")).await?]),
                                        )
                                        .await?,
                                        world
                                            .call(&entry, "get", Args::new([text("load_name")]))
                                            .await?,
                                    ],
                                )
                                .await?,
                                &set(world, vec![Val::None]).await?,
                            )
                            .await?]),
                        )
                        .await?,
                )
                .await?),
        ))
    })
}

/// `agent.skill_utils:resolve_skill_catalog`
fn resolve_skill_catalog(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entries = locals.take("entries");
        let out = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &entries).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let e_2 = thing_3;
                all_1.push(call(world, "builtins:dict", Args::new([e_2.clone()])).await?);
            }
            all_1
        });
        let owners = NewDict::default().done();
        let mut i = Val::None;
        let mut e = Val::None;
        let mut alias = Val::None;
        let mut each_4 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([out.clone()])).await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7] = unpack(world, &thing_5).await?;
            i = part_6;
            e = part_7;
            let skill_dir = world
                .get(
                    &call(
                        world,
                        "agent.skill_utils:Path",
                        Args::new([item(world, &e, &text("path")).await?]),
                    )
                    .await?,
                    "parent",
                )
                .await?;
            put_item(
                world,
                &e,
                &text("relative_path"),
                world
                    .call(
                        &world
                            .call(
                                &skill_dir,
                                "relative_to",
                                Args::new([item(world, &e, &text("root")).await?]),
                            )
                            .await?,
                        "as_posix",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            let mut each_8 = Each::of(
                world,
                &set(
                    world,
                    vec![
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &e, &text("name")).await?]),
                        )
                        .await?,
                        world.get(&skill_dir, "name").await?,
                        item(world, &e, &text("relative_path")).await?,
                    ],
                )
                .await?,
            )
            .await?;
            while let Some(thing_9) = each_8.next(world).await? {
                alias = thing_9;
                world
                    .call(
                        &world
                            .call(
                                &owners,
                                "setdefault",
                                Args::new([alias.clone(), list(vec![])]),
                            )
                            .await?,
                        "append",
                        Args::new([i.clone()]),
                    )
                    .await?;
            }
        }
        let winner = NewDict::default().done();
        let mut each_10 =
            Each::of(world, &world.call(&owners, "items", Args::default()).await?).await?;
        while let Some(thing_11) = each_10.next(world).await? {
            let [part_12, part_13] = unpack(world, &thing_11).await?;
            alias = part_12;
            let idxs = part_13;
            let [part_17, part_18] = unpack(
                world,
                &call(
                    world,
                    "agent.skill_utils:pick_skill_candidate",
                    Args::new([list({
                        let mut all_14 = Vec::new();
                        let mut each_15 = Each::of(world, &idxs).await?;
                        while let Some(thing_16) = each_15.next(world).await? {
                            let j = thing_16;
                            all_14.push(Val::tuple([
                                item(world, &item(world, &out, &j).await?, &text("tier")).await?,
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([item(
                                        world,
                                        &item(world, &out, &j).await?,
                                        &text("root"),
                                    )
                                    .await?]),
                                )
                                .await?,
                                call(
                                    world,
                                    "agent.skill_utils:skill_candidate_rank",
                                    Args::new([
                                        item(world, &item(world, &out, &j).await?, &text("path"))
                                            .await?,
                                        item(world, &item(world, &out, &j).await?, &text("root"))
                                            .await?,
                                    ]),
                                )
                                .await?,
                                item(world, &item(world, &out, &j).await?, &text("path")).await?,
                            ]));
                        }
                        all_14
                    })]),
                )
                .await?,
            )
            .await?;
            let won = part_17;
            let _unused = part_18;
            put_item(
                world,
                &winner,
                &alias,
                if won.is_none() {
                    Val::None
                } else {
                    item(world, &idxs, &won).await?
                },
            )
            .await?;
        }
        let mut key = Val::None;
        let mut each_19 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([out.clone()])).await?,
        )
        .await?;
        while let Some(thing_20) = each_19.next(world).await? {
            let [part_21, part_22] = unpack(world, &thing_20).await?;
            i = part_21;
            e = part_22;
            let [part_23, part_24] = unpack(
                world,
                &Val::tuple([
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &e, &text("name")).await?]),
                    )
                    .await?,
                    item(world, &e, &text("relative_path")).await?,
                ]),
            )
            .await?;
            let name = part_23;
            let rel = part_24;
            let higher = list({
                let mut all_25 = Vec::new();
                let mut each_26 = Each::of(world, &item(world, &owners, &name).await?).await?;
                while let Some(thing_27) = each_26.next(world).await? {
                    let j = thing_27;
                    if !(ordered(
                        world,
                        &item(world, &item(world, &out, &j).await?, &text("tier")).await?,
                        &item(world, &e, &text("tier")).await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_25.push(j.clone());
                }
                all_25
            });
            if world.is_true(&higher).await?
                || (!contains(
                    world,
                    &Val::tuple([Val::None, i.clone()]),
                    &item(world, &winner, &name).await?,
                )
                .await?)
            {
                world
                    .call(
                        &e,
                        "update",
                        Args::default()
                            .with("status", text("shadowed"))
                            .with("load_name", Val::None),
                    )
                    .await?;
                key = Val::tuple({
                    let mut all_28 = Vec::new();
                    all_28.push(
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &e, &text("path")).await?]),
                        )
                        .await?,
                    );
                    all_28.extend(
                        world
                            .items(
                                &call(
                                    world,
                                    "builtins:sorted",
                                    Args::new([list({
                                        let mut all_29 = Vec::new();
                                        let mut each_30 = Each::of(world, &higher).await?;
                                        while let Some(thing_31) = each_30.next(world).await? {
                                            let j = thing_31;
                                            all_29.push(
                                                call(
                                                    world,
                                                    "builtins:str",
                                                    Args::new([item(
                                                        world,
                                                        &item(world, &out, &j).await?,
                                                        &text("path"),
                                                    )
                                                    .await?]),
                                                )
                                                .await?,
                                            );
                                        }
                                        all_29
                                    })]),
                                )
                                .await?,
                            )
                            .await?,
                    );
                    all_28
                });
                if world.is_true(&higher).await?
                    && (!contains(
                        world,
                        &world.look_up("agent.skill_utils:_SHADOW_CHECKED").await?,
                        &key,
                    )
                    .await?)
                {
                    world
                        .call(
                            &world.look_up("agent.skill_utils:_SHADOW_CHECKED").await?,
                            "add",
                            Args::new([key.clone()]),
                        )
                        .await?;
                    if !({
                        let mut found_32 = false;
                        let mut each_34 = Each::of(world, &higher).await?;
                        'search_33: while let Some(thing_35) = each_34.next(world).await? {
                            let j = thing_35;
                            if (world
                                .is_true(
                                    &call(
                                        world,
                                        "agent.skill_utils:provably_same_skill",
                                        Args::new([list(vec![
                                            item(world, &e, &text("path")).await?,
                                            item(
                                                world,
                                                &item(world, &out, &j).await?,
                                                &text("path"),
                                            )
                                            .await?,
                                        ])]),
                                    )
                                    .await?,
                                )
                                .await?)
                            {
                                found_32 = true;
                                break 'search_33;
                            }
                        }
                        found_32
                    }) {
                        world.call(&world.look_up("agent.skill_utils:logger").await?, "warning", Args::new([text("Skill '%s' at %s is shadowed by a higher-precedence copy (project > local > create_dir > external_dirs)"), name.clone(), item(world, &e, &text("path")).await?])).await?;
                    }
                }
            } else if equal(world, &item(world, &winner, &name).await?, &i).await? {
                world
                    .call(
                        &e,
                        "update",
                        Args::default()
                            .with("status", text("unique"))
                            .with("load_name", name.clone()),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &e,
                        "update",
                        Args::default().with("status", text("ambiguous")).with(
                            "load_name",
                            if equal(world, &item(world, &winner, &rel).await?, &i).await? {
                                rel.clone()
                            } else {
                                Val::None
                            },
                        ),
                    )
                    .await?;
            }
        }
        Ok(out.clone())
    })
}

/// `agent.skill_utils:get_untrusted_project_skills_root`
fn get_untrusted_project_skills_root(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = call(
            world,
            "agent.skill_utils:_current_project_root",
            Args::default().with("trusted", Val::Bool(false)),
        )
        .await?;
        let mut count = Val::Int(0);
        let mut each_1 = Each::of(
            world,
            &if !root.is_none() {
                call(
                    world,
                    "agent.skill_utils:_candidate_project_skills_dirs",
                    Args::new([root.clone()]),
                )
                .await?
            } else {
                Val::tuple([])
            },
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let d = thing_2;
            let mut done_3 = block(async {
                count = change(
                    world,
                    Op::Add,
                    &count,
                    &call(
                        world,
                        "builtins:sum",
                        Args::new([list({
                            let mut all_4 = Vec::new();
                            let mut each_5 = Each::of(
                                world,
                                &call(
                                    world,
                                    "agent.skill_utils:iter_skill_index_files",
                                    Args::new([d.clone(), text("SKILL.md")]),
                                )
                                .await?,
                            )
                            .await?;
                            while let Some(thing_6) = each_5.next(world).await? {
                                let _unused = thing_6;
                                all_4.push(Val::Int(1));
                            }
                            all_4
                        })]),
                    )
                    .await?,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_3 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
                    done_3 = block(async {
                        return Ok(Flow::Continue);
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
        Ok(if !root.is_none() && world.is_true(&count).await? {
            Val::tuple([root.clone(), count.clone()])
        } else {
            Val::None
        })
    })
}

/// `agent.skill_utils:is_quarantined_project_skill`
fn is_quarantined_project_skill(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let skill_md = locals.take("skill_md");
        let skill_dir = world
            .get(
                &call(
                    world,
                    "agent.skill_utils:Path",
                    Args::new([skill_md.clone()]),
                )
                .await?,
                "parent",
            )
            .await?;
        let mut key = Val::None;
        let mut done_1 = block(async {
            key = call(
                world,
                "builtins:str",
                Args::new([world.call(&skill_dir, "resolve", Args::default()).await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    key = call(world, "builtins:str", Args::new([skill_dir.clone()])).await?;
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
        if contains(
            world,
            &world
                .look_up("agent.skill_utils:_PROJECT_QUARANTINE_CACHE")
                .await?,
            &key,
        )
        .await?
        {
            return item(
                world,
                &world
                    .look_up("agent.skill_utils:_PROJECT_QUARANTINE_CACHE")
                    .await?,
                &key,
            )
            .await;
        }
        let mut quarantined = Val::None;
        let mut done_3 = block(async {
            let scan_skill_cached = world
                .look_up("tools.skills_guard:scan_skill_cached")
                .await?;
            let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
            let cache_dir = op(
                world,
                Op::Div,
                &op(
                    world,
                    Op::Div,
                    &world
                        .call(&get_hermes_home, "__call__", Args::default())
                        .await?,
                    &text("cache"),
                )
                .await?,
                &text("project_skill_scans"),
            )
            .await?;
            let [part_4, part_5] = unpack(
                world,
                &world
                    .call(
                        &scan_skill_cached,
                        "__call__",
                        Args::new([skill_dir.clone()])
                            .with(
                                "source",
                                world
                                    .look_up("agent.skill_utils:_PROJECT_SCAN_SOURCE")
                                    .await?,
                            )
                            .with("cache_dir", cache_dir.clone()),
                    )
                    .await?,
            )
            .await?;
            let result = part_4;
            let _prov = part_5;
            quarantined = Val::Bool(
                equal(
                    world,
                    &world.get(&result, "verdict").await?,
                    &text("dangerous"),
                )
                .await?,
            );
            if world.is_true(&quarantined).await? {
                world
                    .call(
                        &world.look_up("agent.skill_utils:logger").await?,
                        "warning",
                        Args::new([
                            text("Project skill quarantined (verdict=dangerous): %s — %s"),
                            skill_dir.clone(),
                            world.get(&result, "summary").await?,
                        ]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_3 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    world
                        .call(
                            &world.look_up("agent.skill_utils:logger").await?,
                            "warning",
                            Args::new([
                                text("Project skill scan failed — quarantining (fail closed): %s"),
                                skill_dir.clone(),
                            ])
                            .with("exc_info", error_6.clone()),
                        )
                        .await?;
                    quarantined = Val::Bool(true);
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
        let new_7 = quarantined.clone();
        put_item(
            world,
            &world
                .look_up("agent.skill_utils:_PROJECT_QUARANTINE_CACHE")
                .await?,
            &key,
            new_7,
        )
        .await?;
        Ok(quarantined.clone())
    })
}

/// `agent.skill_utils:iter_project_skill_files`
fn iter_project_skill_files(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_dir = locals.take("project_dir");
        drop({
            let mut each_1 = Each::of(
                world,
                &world
                    .iterator(&list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(
                            world,
                            &call(
                                world,
                                "agent.skill_utils:iter_skill_index_files",
                                Args::new([project_dir.clone(), text("SKILL.md")]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let p = thing_5;
                            if !(!(world
                                .is_true(
                                    &call(
                                        world,
                                        "agent.skill_utils:is_quarantined_project_skill",
                                        Args::new([p.clone()]),
                                    )
                                    .await?,
                                )
                                .await?))
                            {
                                continue;
                            }
                            all_3.push(p.clone());
                        }
                        all_3
                    }))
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

/// `agent.skill_utils:_resolve_for_skill_ownership`
fn resolve_for_skill_ownership(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let path_obj = if world
            .is_instance(&path, &world.look_up("agent.skill_utils:Path").await?)
            .await?
        {
            path.clone()
        } else {
            call(
                world,
                "agent.skill_utils:Path",
                Args::new([call(world, "builtins:str", Args::new([path.clone()])).await?]),
            )
            .await?
        };
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.call(&path_obj, "expanduser", Args::default()).await?,
                        "resolve",
                        Args::default(),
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
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        world
                            .call(
                                &world.call(&path_obj, "expanduser", Args::default()).await?,
                                "absolute",
                                Args::default(),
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
        Ok(Val::None)
    })
}

/// `agent.skill_utils:is_external_skill_path`
fn is_external_skill_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let candidate = call(
            world,
            "agent.skill_utils:_resolve_for_skill_ownership",
            Args::new([path.clone()]),
        )
        .await?;
        let roots = call(
            world,
            "builtins:list",
            Args::new([call(
                world,
                "agent.skill_utils:get_external_skills_dirs",
                Args::default(),
            )
            .await?]),
        )
        .await?;
        let mut done_1 = block(async {
            world
                .call(
                    &roots,
                    "extend",
                    Args::new([call(
                        world,
                        "agent.skill_utils:get_project_skills_dirs",
                        Args::default(),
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
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool({
            let mut found_3 = false;
            let mut each_5 = Each::of(world, &roots).await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let root = thing_6;
                if (world
                    .is_true(
                        &world
                            .call(
                                &candidate,
                                "is_relative_to",
                                Args::new([call(
                                    world,
                                    "agent.skill_utils:_resolve_for_skill_ownership",
                                    Args::new([root.clone()]),
                                )
                                .await?]),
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
        }))
    })
}

/// `agent.skill_utils:extract_skill_conditions`
fn extract_skill_conditions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let frontmatter = locals.take("frontmatter");
        let hermes = call(
            world,
            "agent.skill_utils:_hermes_metadata",
            Args::new([frontmatter.clone()]),
        )
        .await?;
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world.look_up("agent.skill_utils:_CONDITION_KEYS").await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let key = thing_3;
                new_1.put(
                    key.clone(),
                    world
                        .call(&hermes, "get", Args::new([key.clone(), list(vec![])]))
                        .await?,
                );
            }
            new_1.done()
        })
    })
}

/// `agent.skill_utils:discover_all_skill_config_vars`
fn discover_all_skill_config_vars(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let all_vars = NewDict::default().done();
        let disabled = call(
            world,
            "agent.skill_utils:get_disabled_skill_names",
            Args::default(),
        )
        .await?;
        let mut skill_file = Val::None;
        let mut frontmatter = Val::None;
        let mut _unused = Val::None;
        let mut skill_name = Val::None;
        let mut var = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "agent.skill_utils:get_all_skills_dirs",
                Args::default(),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let skills_dir = thing_2;
            if !(world
                .is_true(&world.call(&skills_dir, "is_dir", Args::default()).await?)
                .await?)
            {
                continue;
            }
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "agent.skill_utils:iter_skill_index_files",
                    Args::new([skills_dir.clone(), text("SKILL.md")]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                skill_file = thing_4;
                let mut done_5 = block(async {
                    let [part_6, part_7] = unpack(
                        world,
                        &call(
                            world,
                            "agent.skill_utils:parse_frontmatter",
                            Args::new([world
                                .call(
                                    &skill_file,
                                    "read_text",
                                    Args::default().with("encoding", text("utf-8-sig")),
                                )
                                .await?]),
                        )
                        .await?,
                    )
                    .await?;
                    frontmatter = part_6;
                    _unused = part_7;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_8) = &done_5 {
                    let error_8 = error_8.clone();
                    if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                        done_5 = block(async {
                            return Ok(Flow::Continue);
                        })
                        .await;
                    }
                }
                match done_5? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                skill_name = call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_9 = world
                            .call(&frontmatter, "get", Args::new([text("name")]))
                            .await?;
                        if world.is_true(&first_9).await? {
                            first_9
                        } else {
                            world.get(&skill_file, "parent.name").await?
                        }
                    }]),
                )
                .await?;
                if (contains(world, &disabled, &skill_name).await?)
                    || !(world
                        .is_true(
                            &call(
                                world,
                                "agent.skill_utils:skill_matches_platform",
                                Args::new([frontmatter.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                {
                    continue;
                }
                let mut each_10 = Each::of(
                    world,
                    &call(
                        world,
                        "agent.skill_utils:extract_skill_config_vars",
                        Args::new([frontmatter.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    var = thing_11;
                    if !contains(world, &all_vars, &item(world, &var, &text("key")).await?).await? {
                        put_item(world, &var, &text("skill"), skill_name.clone()).await?;
                        let new_12 = var.clone();
                        put_item(
                            world,
                            &all_vars,
                            &item(world, &var, &text("key")).await?,
                            new_12,
                        )
                        .await?;
                    }
                }
            }
        }
        call(
            world,
            "builtins:list",
            Args::new([world.call(&all_vars, "values", Args::default()).await?]),
        )
        .await
    })
}

/// `agent.skill_utils:get_skill_desc_limit`
fn get_skill_desc_limit(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut val = call(
            world,
            "agent.skill_utils:_skills_cfg_get",
            Args::new([text("index_desc_limit")]),
        )
        .await?;
        if world
            .is_instance(&val, &world.name("builtins:str")?)
            .await?
        {
            let mut done_1 = block(async {
                val = call(
                    world,
                    "builtins:int",
                    Args::new([world.call(&val, "strip", Args::default()).await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                    done_1 = block(async {
                        return Ok(Flow::Return(
                            world
                                .look_up("agent.skill_utils:SKILL_PROMPT_DESC_LIMIT")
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
        }
        if !(world
            .is_instance(&val, &world.name("builtins:int")?)
            .await?)
            || world
                .is_instance(&val, &world.name("builtins:bool")?)
                .await?
        {
            return world
                .look_up("agent.skill_utils:SKILL_PROMPT_DESC_LIMIT")
                .await;
        }
        call(
            world,
            "builtins:max",
            Args::new([
                world
                    .look_up("agent.skill_utils:SKILL_PROMPT_DESC_LIMIT")
                    .await?,
                call(
                    world,
                    "builtins:min",
                    Args::new([
                        val.clone(),
                        world
                            .look_up("agent.skill_utils:_SKILL_PROMPT_DESC_LIMIT_MAX")
                            .await?,
                    ]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `agent.skill_utils:_normalize_skill_description`
fn normalize_skill_description(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let frontmatter = locals.take("frontmatter");
        let raw_desc = world
            .call(
                &frontmatter,
                "get",
                Args::new([text("description"), text("")]),
            )
            .await?;
        Ok(if world.is_true(&raw_desc).await? {
            world
                .call(
                    &world
                        .call(
                            &call(world, "builtins:str", Args::new([raw_desc.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "strip",
                    Args::new([text("'\"")]),
                )
                .await?
        } else {
            text("")
        })
    })
}

/// `agent.skill_utils:clip_skill_description`
fn clip_skill_description(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let desc = locals.take("desc");
        let limit = locals.take("limit");
        let max_len = if !limit.is_none() {
            limit.clone()
        } else {
            call(
                world,
                "agent.skill_utils:get_skill_desc_limit",
                Args::default(),
            )
            .await?
        };
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([desc.clone()])).await?,
            &max_len,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(desc.clone());
        }
        let head = item(
            world,
            &desc,
            &slice(
                world,
                Val::None,
                op(world, Op::Sub, &max_len, &Val::Int(2)).await?,
                Val::None,
            )
            .await?,
        )
        .await?;
        let boundary = world
            .call(
                &world
                    .look_up("agent.skill_utils:_LAST_WHITESPACE_RE")
                    .await?,
                "search",
                Args::new([head.clone()]),
            )
            .await?;
        if !world.is_true(&boundary).await?
            || (equal(
                world,
                &world.call(&boundary, "start", Args::default()).await?,
                &Val::Int(0),
            )
            .await?)
        {
            return op(
                world,
                Op::Add,
                &item(
                    world,
                    &desc,
                    &slice(
                        world,
                        Val::None,
                        op(world, Op::Sub, &max_len, &Val::Int(3)).await?,
                        Val::None,
                    )
                    .await?,
                )
                .await?,
                &text("..."),
            )
            .await;
        }
        op(
            world,
            Op::Add,
            &world
                .call(
                    &world.look_up("agent.skill_utils:_CLIP_TRAIL_RE").await?,
                    "sub",
                    Args::new([
                        text(""),
                        item(
                            world,
                            &head,
                            &slice(
                                world,
                                Val::None,
                                world.call(&boundary, "start", Args::default()).await?,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                    ]),
                )
                .await?,
            &text("..."),
        )
        .await
    })
}

/// `agent.skill_utils:extract_skill_description`
fn extract_skill_description(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let frontmatter = locals.take("frontmatter");
        let limit = locals.take("limit");
        call(
            world,
            "agent.skill_utils:clip_skill_description",
            Args::new([call(
                world,
                "agent.skill_utils:_normalize_skill_description",
                Args::new([frontmatter.clone()]),
            )
            .await?])
            .with("limit", limit.clone()),
        )
        .await
    })
}

/// `agent.skill_utils:is_skill_description_truncated_for_prompt`
fn is_skill_description_truncated_for_prompt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let frontmatter = locals.take("frontmatter");
        let limit = locals.take("limit");
        let max_len = if !limit.is_none() {
            limit.clone()
        } else {
            call(
                world,
                "agent.skill_utils:get_skill_desc_limit",
                Args::default(),
            )
            .await?
        };
        Ok(Val::Bool(
            ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([call(
                        world,
                        "agent.skill_utils:_normalize_skill_description",
                        Args::new([frontmatter.clone()]),
                    )
                    .await?]),
                )
                .await?,
                &max_len,
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

/// `agent.skill_utils:_is_ancestor_or_same`
fn is_ancestor_or_same(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let candidate = locals.take("candidate");
        let path = locals.take("path");
        if equal(world, &candidate, &path).await? {
            return Ok(Val::Bool(true));
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                equal(
                    world,
                    &call(
                        world,
                        "posixpath:commonpath",
                        Args::new([Val::tuple([candidate.clone(), path.clone()])]),
                    )
                    .await?,
                    &candidate,
                )
                .await?,
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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

/// `agent.skill_utils:_is_dir_redirect`
fn is_dir_redirect(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        if world
            .is_true(&call(world, "posixpath:islink", Args::new([path.clone()])).await?)
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let is_junction = call(
            world,
            "builtins:getattr",
            Args::new([
                world.look_up("posixpath").await?,
                text("isjunction"),
                Val::None,
            ]),
        )
        .await?;
        Ok({
            let first_1 = Val::Bool(!is_junction.is_none());
            if world.is_true(&first_1).await? {
                world
                    .call(&is_junction, "__call__", Args::new([path.clone()]))
                    .await?
            } else {
                first_1
            }
        })
    })
}

/// `agent.skill_utils:iter_skill_index_files`
fn iter_skill_index_files(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let skills_dir = locals.take("skills_dir");
        let filename = locals.take("filename");
        let matches = list(vec![]);
        let ancestors = NewDict::default().done();
        let mut d = Val::None;
        let mut child = Val::None;
        let mut real_child = Val::None;
        let mut check = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "os:walk",
                Args::new([call(world, "builtins:str", Args::new([skills_dir.clone()])).await?])
                    .with("followlinks", Val::Bool(true)),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5] = unpack(world, &thing_2).await?;
            let root = part_3;
            let dirs = part_4;
            let files = part_5;
            let chain = world
                .call(&ancestors, "pop", Args::new([root.clone(), Val::tuple([])]))
                .await?;
            let has_skill_md = Val::Bool(contains(world, &files, &text("SKILL.md")).await?);
            let kept = list(vec![]);
            let mut real_root = Val::None;
            let mut each_6 = Each::of(world, &dirs).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                d = thing_7;
                if (contains(
                    world,
                    &world
                        .look_up("agent.skill_utils:EXCLUDED_SKILL_DIRS")
                        .await?,
                    &d,
                )
                .await?)
                    || (world.is_true(&has_skill_md).await?
                        && (contains(
                            world,
                            &world
                                .look_up("agent.skill_utils:SKILL_SUPPORT_DIRS")
                                .await?,
                            &d,
                        )
                        .await?))
                {
                    continue;
                }
                child = call(
                    world,
                    "posixpath:join",
                    Args::new([root.clone(), d.clone()]),
                )
                .await?;
                if world
                    .is_true(
                        &call(
                            world,
                            "agent.skill_utils:_is_dir_redirect",
                            Args::new([child.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    if real_root.is_none() {
                        real_root = call(
                            world,
                            "posixpath:normcase",
                            Args::new([call(
                                world,
                                "posixpath:realpath",
                                Args::new([root.clone()]),
                            )
                            .await?]),
                        )
                        .await?;
                    }
                    real_child = call(
                        world,
                        "posixpath:normcase",
                        Args::new([
                            call(world, "posixpath:realpath", Args::new([child.clone()])).await?,
                        ]),
                    )
                    .await?;
                    check = if contains(world, &chain, &real_root).await? {
                        chain.clone()
                    } else {
                        Val::tuple({
                            let mut all_8 = Vec::new();
                            all_8.extend(world.items(&chain).await?);
                            all_8.push(real_root.clone());
                            all_8
                        })
                    };
                    if {
                        let mut found_9 = false;
                        let mut each_11 = Each::of(world, &check).await?;
                        'search_10: while let Some(thing_12) = each_11.next(world).await? {
                            let anc = thing_12;
                            if (world
                                .is_true(
                                    &call(
                                        world,
                                        "agent.skill_utils:_is_ancestor_or_same",
                                        Args::new([real_child.clone(), anc.clone()]),
                                    )
                                    .await?,
                                )
                                .await?)
                            {
                                found_9 = true;
                                break 'search_10;
                            }
                        }
                        found_9
                    } {
                        continue;
                    }
                    put_item(
                        world,
                        &ancestors,
                        &child,
                        Val::tuple({
                            let mut all_13 = Vec::new();
                            all_13.extend(world.items(&check).await?);
                            all_13.push(real_child.clone());
                            all_13
                        }),
                    )
                    .await?;
                } else if world.is_true(&chain).await? {
                    put_item(world, &ancestors, &child, chain.clone()).await?;
                }
                world.call(&kept, "append", Args::new([d.clone()])).await?;
            }
            let new_14 = kept.clone();
            put_item(
                world,
                &dirs,
                &slice(world, Val::None, Val::None, Val::None).await?,
                new_14,
            )
            .await?;
            if contains(world, &files, &filename).await? {
                world
                    .call(
                        &matches,
                        "append",
                        Args::new([call(
                            world,
                            "posixpath:join",
                            Args::new([root.clone(), filename.clone()]),
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        drop({
            let mut each_15 = Each::of(
                world,
                &call(
                    world,
                    "builtins:map",
                    Args::new([
                        world.look_up("agent.skill_utils:Path").await?,
                        call(world, "builtins:sorted", Args::new([matches.clone()])).await?,
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_16) = each_15.next(world).await? {
                locals.give(thing_16).await?;
            }
            Val::None
        });
        Ok(Val::None)
    })
}

/// `agent.skill_utils:parse_qualified_name`
fn parse_qualified_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let [part_1, part_2, part_3] = unpack(
            world,
            &world
                .call(&name, "partition", Args::new([text(":")]))
                .await?,
        )
        .await?;
        let namespace = part_1;
        let sep = part_2;
        let bare = part_3;
        Ok(if world.is_true(&sep).await? {
            Val::tuple([namespace.clone(), bare.clone()])
        } else {
            Val::tuple([Val::None, name.clone()])
        })
    })
}

/// `agent.skill_utils:is_valid_namespace`
fn is_valid_namespace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let candidate = locals.take("candidate");
        Ok({
            let first_1 = call(world, "builtins:bool", Args::new([candidate.clone()])).await?;
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &world.look_up("agent.skill_utils:_NAMESPACE_RE").await?,
                            "match",
                            Args::new([candidate.clone()]),
                        )
                        .await?]),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.skill_utils:skill_matches_platform_list",
        skill_matches_platform_list
    ),
    code!(
        "agent.skill_utils:skill_matches_platform",
        skill_matches_platform
    ),
    code!("agent.skill_utils:_detect_kanban", detect_kanban),
    code!("agent.skill_utils:_detect_docker", detect_docker),
    code!("agent.skill_utils:<lambda>:150", lambda),
    code!("agent.skill_utils:_detect_environment", detect_environment),
    code!(
        "agent.skill_utils:skill_matches_environment",
        skill_matches_environment
    ),
    code!("agent.skill_utils:skill_matches_apps", skill_matches_apps),
    code!(
        "agent.skill_utils:_external_dirs_cache_clear",
        external_dirs_cache_clear
    ),
    code!(
        "agent.skill_utils:display_skill_create_dir",
        display_skill_create_dir
    ),
    code!("agent.skill_utils:provably_same_skill", provably_same_skill),
    code!(
        "agent.skill_utils:skill_candidate_rank",
        skill_candidate_rank
    ),
    code!(
        "agent.skill_utils:pick_skill_candidate",
        pick_skill_candidate
    ),
    code!("agent.skill_utils:is_disabled_entry", is_disabled_entry),
    code!(
        "agent.skill_utils:resolve_skill_catalog",
        resolve_skill_catalog
    ),
    code!(
        "agent.skill_utils:get_untrusted_project_skills_root",
        get_untrusted_project_skills_root
    ),
    code!(
        "agent.skill_utils:is_quarantined_project_skill",
        is_quarantined_project_skill
    ),
    code!(
        "agent.skill_utils:iter_project_skill_files",
        iter_project_skill_files
    ),
    code!(
        "agent.skill_utils:_resolve_for_skill_ownership",
        resolve_for_skill_ownership
    ),
    code!(
        "agent.skill_utils:is_external_skill_path",
        is_external_skill_path
    ),
    code!(
        "agent.skill_utils:extract_skill_conditions",
        extract_skill_conditions
    ),
    code!(
        "agent.skill_utils:discover_all_skill_config_vars",
        discover_all_skill_config_vars
    ),
    code!(
        "agent.skill_utils:get_skill_desc_limit",
        get_skill_desc_limit
    ),
    code!(
        "agent.skill_utils:_normalize_skill_description",
        normalize_skill_description
    ),
    code!(
        "agent.skill_utils:clip_skill_description",
        clip_skill_description
    ),
    code!(
        "agent.skill_utils:extract_skill_description",
        extract_skill_description
    ),
    code!(
        "agent.skill_utils:is_skill_description_truncated_for_prompt",
        is_skill_description_truncated_for_prompt
    ),
    code!(
        "agent.skill_utils:_is_ancestor_or_same",
        is_ancestor_or_same
    ),
    code!("agent.skill_utils:_is_dir_redirect", is_dir_redirect),
    code!(
        "agent.skill_utils:iter_skill_index_files",
        iter_skill_index_files
    ),
    code!(
        "agent.skill_utils:parse_qualified_name",
        parse_qualified_name
    ),
    code!("agent.skill_utils:is_valid_namespace", is_valid_namespace),
];
