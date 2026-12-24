//! `hermes_cli.kanban_decompose` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_decompose:_profile_author`
fn profile_author(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.kanban_decompose:_specify_author",
            Args::new([text("decomposer")]),
        )
        .await
    })
}

/// `hermes_cli.kanban_decompose:_resolve_profile_from_cfg`
fn resolve_profile_from_cfg(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg = locals.take("cfg");
        let key = locals.take("key");
        let fallback = locals.take("fallback");
        let kanban_cfg = if world
            .is_instance(&cfg, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(
                    &cfg,
                    "get",
                    Args::new([text("kanban"), NewDict::default().done()]),
                )
                .await?
        } else {
            NewDict::default().done()
        };
        let explicit = world
            .call(
                &{
                    let first_1 = world
                        .call(&kanban_cfg, "get", Args::new([key.clone()]))
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        let mut each_2 = Each::of(
            world,
            &Val::tuple([
                explicit.clone(),
                world
                    .call(
                        &{
                            let first_4 = fallback.clone();
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
            ]),
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let candidate = thing_3;
            if world.is_true(&candidate).await? {
                let mut done_5 = block(async {
                    if world
                        .is_true(
                            &world
                                .call(
                                    &world
                                        .look_up("hermes_cli.kanban_decompose:profiles_mod")
                                        .await?,
                                    "profile_exists",
                                    Args::new([candidate.clone()]),
                                )
                                .await?,
                        )
                        .await?
                    {
                        return Ok(Flow::Return(candidate.clone()));
                    }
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
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
        }
        let mut done_7 = block(async {
            return Ok(Flow::Return({
                let first_8 = world
                    .call(
                        &world
                            .look_up("hermes_cli.kanban_decompose:profiles_mod")
                            .await?,
                        "get_active_profile_name",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&first_8).await? {
                    first_8
                } else {
                    text("default")
                }
            }));
        })
        .await;
        if let Err(error_9) = &done_7 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                done_7 = block(async {
                    return Ok(Flow::Return(text("default")));
                })
                .await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_decompose:_build_roster`
fn build_roster(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut all_profiles = Val::None;
        let mut done_1 = block(async {
            all_profiles = world
                .call(
                    &world
                        .look_up("hermes_cli.kanban_decompose:profiles_mod")
                        .await?,
                    "list_profiles",
                    Args::default(),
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
                    world
                        .call(
                            &world.look_up("hermes_cli.kanban_decompose:logger").await?,
                            "warning",
                            Args::new([
                                text("decompose: failed to list profiles: %s"),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::tuple([
                        list(vec![]),
                        call(world, "builtins:set", Args::default()).await?,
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
        let roster = list(vec![]);
        let mut each_3 = Each::of(world, &all_profiles).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let p = thing_4;
            let desc = world
                .call(
                    &{
                        let first_5 = world.get(&p, "description").await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?;
            world
                .call(
                    &roster,
                    "append",
                    Args::new([{
                        let new_6 = NewDict::default();
                        new_6.put(text("name"), world.get(&p, "name").await?);
                        new_6.put(text("description"), {
                            let first_8 = desc.clone();
                            if world.is_true(&first_8).await? {
                                first_8
                            } else {
                                {
                                    let mut shown_7 = String::new();
                                    shown_7.push_str("(no description; profile named ");
                                    shown_7 +=
                                        &shown(world, &world.get(&p, "name").await?, 'r', "")
                                            .await?;
                                    shown_7.push_str(")");
                                    Val::from(shown_7)
                                }
                            }
                        });
                        new_6.put(
                            text("has_description"),
                            call(world, "builtins:bool", Args::new([desc.clone()])).await?,
                        );
                        new_6.done()
                    }]),
                )
                .await?;
        }
        Ok(Val::tuple([
            roster.clone(),
            set(world, {
                let mut all_9 = Vec::new();
                let mut each_10 = Each::of(world, &all_profiles).await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let p_2 = thing_11;
                    all_9.push(world.get(&p_2, "name").await?);
                }
                all_9
            })
            .await?,
        ]))
    })
}

/// `hermes_cli.kanban_decompose:_format_roster`
fn format_roster(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let roster = locals.take("roster");
        if !world.is_true(&roster).await? {
            return Ok(text(
                "  (no profiles installed — decomposer cannot route work)",
            ));
        }
        world
            .call(
                &text("\n"),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &roster).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let entry = thing_3;
                        all_1.push({
                            let mut shown_4 = String::new();
                            shown_4.push_str("  - ");
                            shown_4 +=
                                &shown(world, &item(world, &entry, &text("name")).await?, ' ', "")
                                    .await?;
                            shown_4 += &shown(
                                world,
                                &if world
                                    .is_true(&item(world, &entry, &text("has_description")).await?)
                                    .await?
                                {
                                    text("")
                                } else {
                                    text(" ⚠ undescribed")
                                },
                                ' ',
                                "",
                            )
                            .await?;
                            shown_4.push_str(": ");
                            shown_4 += &shown(
                                world,
                                &item(world, &entry, &text("description")).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_4)
                        });
                    }
                    all_1
                })]),
            )
            .await
    })
}

/// `hermes_cli.kanban_decompose:_normalize_assignee_choice`
fn normalize_assignee_choice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let assignee = locals.take("assignee");
        let default_assignee = locals.take("default_assignee");
        let valid_names = locals.take("valid_names");
        if !(world
            .is_instance(&assignee, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(&world.call(&assignee, "strip", Args::default()).await?)
                .await?)
        {
            return Ok(default_assignee.clone());
        }
        let chosen = world.call(&assignee, "strip", Args::default()).await?;
        Ok(if contains(world, &valid_names, &chosen).await? {
            chosen.clone()
        } else {
            default_assignee.clone()
        })
    })
}

/// `hermes_cli.kanban_decompose:_load_routing`
fn load_routing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root_assignee = locals.take("root_assignee");
        let load_config_readonly = world
            .look_up("hermes_cli.config:load_config_readonly")
            .await?;
        let mut cfg = Val::None;
        let mut done_1 = block(async {
            cfg = world
                .call(&load_config_readonly, "__call__", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    cfg = NewDict::default().done();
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
        let kanban_cfg = if world
            .is_instance(&cfg, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(
                    &cfg,
                    "get",
                    Args::new([text("kanban"), NewDict::default().done()]),
                )
                .await?
        } else {
            NewDict::default().done()
        };
        let [part_3, part_4] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_decompose:_build_roster",
                Args::default(),
            )
            .await?,
        )
        .await?;
        let roster = part_3;
        let valid_names = part_4;
        call(
            world,
            "hermes_cli.kanban_decompose:_Routing",
            Args::default()
                .with(
                    "orchestrator",
                    call(
                        world,
                        "hermes_cli.kanban_decompose:_resolve_profile_from_cfg",
                        Args::new([cfg.clone(), text("orchestrator_profile")])
                            .with("fallback", root_assignee.clone()),
                    )
                    .await?,
                )
                .with(
                    "default_assignee",
                    call(
                        world,
                        "hermes_cli.kanban_decompose:_resolve_profile_from_cfg",
                        Args::new([cfg.clone(), text("default_assignee")])
                            .with("fallback", root_assignee.clone()),
                    )
                    .await?,
                )
                .with(
                    "auto_promote",
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(
                                &kanban_cfg,
                                "get",
                                Args::new([text("auto_promote_children"), Val::Bool(true)]),
                            )
                            .await?]),
                    )
                    .await?,
                )
                .with("roster", roster.clone())
                .with("valid_names", valid_names.clone()),
        )
        .await
    })
}

/// `hermes_cli.kanban_decompose:_apply_single`
fn apply_single(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let parsed = locals.take("parsed");
        let routing = locals.take("routing");
        let author = locals.take("author");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_decompose:_title_body",
                Args::new([parsed.clone()]),
            )
            .await?,
        )
        .await?;
        let title_val = part_1;
        let body_val = part_2;
        let mut assignee_val = Val::None;
        if !(world.is_true(&world.get(&task, "assignee").await?).await?) {
            assignee_val = call(
                world,
                "hermes_cli.kanban_decompose:_normalize_assignee_choice",
                Args::new([world
                    .call(&parsed, "get", Args::new([text("assignee")]))
                    .await?])
                .with(
                    "default_assignee",
                    world.get(&routing, "default_assignee").await?,
                )
                .with("valid_names", world.get(&routing, "valid_names").await?),
            )
            .await?;
        }
        if title_val.is_none() && body_val.is_none() {
            return call(
                world,
                "hermes_cli.kanban_decompose:DecomposeOutcome",
                Args::new([
                    world.get(&task, "id").await?,
                    Val::Bool(false),
                    text("decomposer returned fanout=false with no title/body"),
                ]),
            )
            .await;
        }
        let mut ok_ = Val::None;
        let scope_3 = world
            .call(
                &world.look_up("hermes_cli.kanban_decompose:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_5 = enter(world, &scope_3).await?;
        let done_4 = block(async {
            let conn = entered_5;
            ok_ = world
                .call(
                    &world.look_up("hermes_cli.kanban_decompose:kb").await?,
                    "specify_triage_task",
                    Args::new([conn.clone(), world.get(&task, "id").await?])
                        .with("title", title_val.clone())
                        .with("body", body_val.clone())
                        .with("assignee", assignee_val.clone())
                        .with("author", author.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&ok_).await? {
            return call(
                world,
                "hermes_cli.kanban_decompose:DecomposeOutcome",
                Args::new([
                    world.get(&task, "id").await?,
                    Val::Bool(false),
                    text("task moved out of triage before promotion"),
                ]),
            )
            .await;
        }
        call(
            world,
            "hermes_cli.kanban_decompose:DecomposeOutcome",
            Args::new([
                world.get(&task, "id").await?,
                Val::Bool(true),
                text("single task (no fanout)"),
            ])
            .with("fanout", Val::Bool(false))
            .with("new_title", title_val.clone()),
        )
        .await
    })
}

/// `hermes_cli.kanban_decompose:_clean_children`
fn clean_children(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_id = locals.take("task_id");
        let raw_tasks = locals.take("raw_tasks");
        let routing = locals.take("routing");
        let children = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([raw_tasks.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let idx = part_3;
            let entry = part_4;
            if !(world
                .is_instance(&entry, &world.name("builtins:dict")?)
                .await?)
            {
                return Ok(Val::tuple([list(vec![]), {
                    let mut shown_5 = String::new();
                    shown_5.push_str("tasks[");
                    shown_5 += &shown(world, &idx, ' ', "").await?;
                    shown_5.push_str("] is not an object");
                    Val::from(shown_5)
                }]));
            }
            let title = world
                .call(&entry, "get", Args::new([text("title")]))
                .await?;
            if !(world
                .is_instance(&title, &world.name("builtins:str")?)
                .await?)
                || !(world
                    .is_true(&world.call(&title, "strip", Args::default()).await?)
                    .await?)
            {
                return Ok(Val::tuple([list(vec![]), {
                    let mut shown_6 = String::new();
                    shown_6.push_str("tasks[");
                    shown_6 += &shown(world, &idx, ' ', "").await?;
                    shown_6.push_str("].title is missing or empty");
                    Val::from(shown_6)
                }]));
            }
            let body = world.call(&entry, "get", Args::new([text("body")])).await?;
            let assignee = world
                .call(&entry, "get", Args::new([text("assignee")]))
                .await?;
            let chosen = call(
                world,
                "hermes_cli.kanban_decompose:_normalize_assignee_choice",
                Args::new([assignee.clone()])
                    .with(
                        "default_assignee",
                        world.get(&routing, "default_assignee").await?,
                    )
                    .with("valid_names", world.get(&routing, "valid_names").await?),
            )
            .await?;
            if world
                .is_instance(&assignee, &world.name("builtins:str")?)
                .await?
                && world
                    .is_true(&world.call(&assignee, "strip", Args::default()).await?)
                    .await?
                && (!contains(
                    world,
                    &world.get(&routing, "valid_names").await?,
                    &world.call(&assignee, "strip", Args::default()).await?,
                )
                .await?)
            {
                world.call(&world.look_up("hermes_cli.kanban_decompose:logger").await?, "info", Args::new([text("decompose: task %s child %d picked unknown assignee %r — routing to default_assignee %r"), task_id.clone(), idx.clone(), assignee.clone(), world.get(&routing, "default_assignee").await?])).await?;
            }
            let mut parents = {
                let first_7 = world
                    .call(&entry, "get", Args::new([text("parents")]))
                    .await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    list(vec![])
                }
            };
            if !(world
                .is_instance(&parents, &world.name("builtins:list")?)
                .await?)
            {
                parents = list(vec![]);
            }
            world
                .call(
                    &children,
                    "append",
                    Args::new([{
                        let new_8 = NewDict::default();
                        new_8.put(
                            text("title"),
                            item(
                                world,
                                &world.call(&title, "strip", Args::default()).await?,
                                &slice(world, Val::None, Val::Int(200), Val::None).await?,
                            )
                            .await?,
                        );
                        new_8.put(
                            text("body"),
                            if world
                                .is_instance(&body, &world.name("builtins:str")?)
                                .await?
                            {
                                world.call(&body, "strip", Args::default()).await?
                            } else {
                                text("")
                            },
                        );
                        new_8.put(text("assignee"), chosen.clone());
                        new_8.put(
                            text("parents"),
                            list({
                                let mut all_9 = Vec::new();
                                let mut each_10 = Each::of(world, &parents).await?;
                                while let Some(thing_11) = each_10.next(world).await? {
                                    let p = thing_11;
                                    if !(world
                                        .is_instance(&p, &world.name("builtins:int")?)
                                        .await?
                                        && ('compare: {
                                            let side_14 = Val::Int(0);
                                            let side_12 = p.clone();
                                            if !(ordered(
                                                world,
                                                &side_14,
                                                &side_12,
                                                std::cmp::Ordering::is_le,
                                            )
                                            .await?)
                                            {
                                                break 'compare false;
                                            }
                                            let side_13 = call(
                                                world,
                                                "builtins:len",
                                                Args::new([raw_tasks.clone()]),
                                            )
                                            .await?;
                                            if !(ordered(
                                                world,
                                                &side_12,
                                                &side_13,
                                                std::cmp::Ordering::is_lt,
                                            )
                                            .await?)
                                            {
                                                break 'compare false;
                                            }
                                            true
                                        })
                                        && (!equal(world, &p, &idx).await?))
                                    {
                                        continue;
                                    }
                                    all_9.push(p.clone());
                                }
                                all_9
                            }),
                        );
                        new_8.done()
                    }]),
                )
                .await?;
        }
        Ok(Val::tuple([children.clone(), text("")]))
    })
}

/// `hermes_cli.kanban_decompose:_apply_fanout`
fn apply_fanout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_id = locals.take("task_id");
        let parsed = locals.take("parsed");
        let routing = locals.take("routing");
        let author = locals.take("author");
        let raw_tasks = {
            let first_1 = world
                .call(&parsed, "get", Args::new([text("tasks")]))
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                list(vec![])
            }
        };
        if !(world
            .is_instance(&raw_tasks, &world.name("builtins:list")?)
            .await?)
            || !world.is_true(&raw_tasks).await?
        {
            return call(
                world,
                "hermes_cli.kanban_decompose:DecomposeOutcome",
                Args::new([
                    task_id.clone(),
                    Val::Bool(false),
                    text("decomposer returned fanout=true with empty tasks list"),
                ]),
            )
            .await;
        }
        let [part_2, part_3] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_decompose:_clean_children",
                Args::new([task_id.clone(), raw_tasks.clone(), routing.clone()]),
            )
            .await?,
        )
        .await?;
        let children = part_2;
        let reason = part_3;
        if world.is_true(&reason).await? {
            return call(
                world,
                "hermes_cli.kanban_decompose:DecomposeOutcome",
                Args::new([task_id.clone(), Val::Bool(false), reason.clone()]),
            )
            .await;
        }
        let mut child_ids = Val::None;
        let mut done_4 = block(async {
            let scope_5 = world
                .call(
                    &world.look_up("hermes_cli.kanban_decompose:kbc").await?,
                    "connect_closing",
                    Args::default(),
                )
                .await?;
            let entered_7 = enter(world, &scope_5).await?;
            let done_6 = block(async {
                let conn = entered_7;
                child_ids = call(
                    world,
                    "hermes_cli.kanban_decompose:decompose_triage_task",
                    Args::new([conn.clone(), task_id.clone()])
                        .with("root_assignee", world.get(&routing, "orchestrator").await?)
                        .with("children", children.clone())
                        .with("author", author.clone())
                        .with("auto_promote", world.get(&routing, "auto_promote").await?),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_5, done_6).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_4 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:ValueError")?).await? {
                let exc = Val::from(error_8.clone());
                done_4 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.kanban_decompose:DecomposeOutcome",
                            Args::new([task_id.clone(), Val::Bool(false), {
                                let mut shown_9 = String::new();
                                shown_9.push_str("DB rejected graph: ");
                                shown_9 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_9)
                            }]),
                        )
                        .await?,
                    ));
                })
                .await;
            } else if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_8.clone());
                done_4 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.kanban_decompose:logger").await?,
                            "exception",
                            Args::new([text("decompose: DB error on task %s"), task_id.clone()])
                                .with("exc_info", error_8.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.kanban_decompose:DecomposeOutcome",
                            Args::new([task_id.clone(), Val::Bool(false), {
                                let mut shown_10 = String::new();
                                shown_10.push_str("DB error: ");
                                shown_10 += &shown(
                                    world,
                                    &world
                                        .get(
                                            &call(world, "builtins:type", Args::new([exc.clone()]))
                                                .await?,
                                            "__name__",
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_10)
                            }]),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if child_ids.is_none() {
            return call(
                world,
                "hermes_cli.kanban_decompose:DecomposeOutcome",
                Args::new([
                    task_id.clone(),
                    Val::Bool(false),
                    text("task already decomposed or moved out of triage"),
                ]),
            )
            .await;
        }
        call(
            world,
            "hermes_cli.kanban_decompose:DecomposeOutcome",
            Args::new([task_id.clone(), Val::Bool(true), {
                let mut shown_11 = String::new();
                shown_11.push_str("decomposed into ");
                shown_11 += &shown(
                    world,
                    &call(world, "builtins:len", Args::new([child_ids.clone()])).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_11.push_str(" children");
                Val::from(shown_11)
            }])
            .with("fanout", Val::Bool(true))
            .with("child_ids", child_ids.clone()),
        )
        .await
    })
}

/// `hermes_cli.kanban_decompose:decompose_task`
fn decompose_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_id = locals.take("task_id");
        let author = locals.take("author");
        let timeout = locals.take("timeout");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_decompose:_load_triage_task",
                Args::new([task_id.clone()]),
            )
            .await?,
        )
        .await?;
        let task = part_1;
        let mut reason = part_2;
        if task.is_none() {
            return call(
                world,
                "hermes_cli.kanban_decompose:DecomposeOutcome",
                Args::new([task_id.clone(), Val::Bool(false), reason.clone()]),
            )
            .await;
        }
        let routing = call(
            world,
            "hermes_cli.kanban_decompose:_load_routing",
            Args::default().with("root_assignee", world.get(&task, "assignee").await?),
        )
        .await?;
        let [part_4, part_5] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_decompose:_call_aux",
                Args::new([text("decompose"), task_id.clone()])
                    .with("aux_task", text("kanban_decomposer"))
                    .with(
                        "system",
                        world
                            .look_up("hermes_cli.kanban_decompose:_SYSTEM_PROMPT")
                            .await?,
                    )
                    .with(
                        "user",
                        world
                            .call(
                                &world
                                    .look_up("hermes_cli.kanban_decompose:_USER_TEMPLATE")
                                    .await?,
                                "format",
                                Args::default()
                                    .all_named(
                                        &call(
                                            world,
                                            "hermes_cli.kanban_decompose:_task_prompt_fields",
                                            Args::new([task.clone()]),
                                        )
                                        .await?,
                                        world,
                                    )
                                    .await?
                                    .with(
                                        "roster",
                                        call(
                                            world,
                                            "hermes_cli.kanban_decompose:_format_roster",
                                            Args::new([world.get(&routing, "roster").await?]),
                                        )
                                        .await?,
                                    )
                                    .with(
                                        "default_assignee",
                                        world.get(&routing, "default_assignee").await?,
                                    ),
                            )
                            .await?,
                    )
                    .with("max_tokens", Val::Int(4000))
                    .with("timeout", {
                        let first_3 = timeout.clone();
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            Val::Int(180)
                        }
                    })
                    .with(
                        "log",
                        world.look_up("hermes_cli.kanban_decompose:logger").await?,
                    ),
            )
            .await?,
        )
        .await?;
        let raw = part_4;
        reason = part_5;
        if raw.is_none() {
            return call(
                world,
                "hermes_cli.kanban_decompose:DecomposeOutcome",
                Args::new([task_id.clone(), Val::Bool(false), reason.clone()]),
            )
            .await;
        }
        let parsed = call(
            world,
            "hermes_cli.kanban_decompose:_extract_json_blob",
            Args::new([
                raw.clone(),
                world
                    .look_up("hermes_cli.kanban_decompose:_FENCE_RE")
                    .await?,
            ]),
        )
        .await?;
        if parsed.is_none() {
            return call(
                world,
                "hermes_cli.kanban_decompose:DecomposeOutcome",
                Args::new([
                    task_id.clone(),
                    Val::Bool(false),
                    text("LLM returned malformed JSON"),
                ]),
            )
            .await;
        }
        let audit_author = {
            let first_6 = author.clone();
            if world.is_true(&first_6).await? {
                first_6
            } else {
                call(
                    world,
                    "hermes_cli.kanban_decompose:_profile_author",
                    Args::default(),
                )
                .await?
            }
        };
        if !(world
            .is_true(
                &world
                    .call(&parsed, "get", Args::new([text("fanout")]))
                    .await?,
            )
            .await?)
        {
            return call(
                world,
                "hermes_cli.kanban_decompose:_apply_single",
                Args::new([
                    task.clone(),
                    parsed.clone(),
                    routing.clone(),
                    audit_author.clone(),
                ]),
            )
            .await;
        }
        call(
            world,
            "hermes_cli.kanban_decompose:_apply_fanout",
            Args::new([
                task_id.clone(),
                parsed.clone(),
                routing.clone(),
                audit_author.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.kanban_decompose:list_triage_ids`
fn list_triage_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tenant = locals.take("tenant");
        let mut rows = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban_decompose:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            rows = world
                .call(
                    &world.look_up("hermes_cli.kanban_decompose:kb").await?,
                    "list_tasks",
                    Args::new([conn.clone()])
                        .with("status", text("triage"))
                        .with("tenant", tenant.clone())
                        .with("limit", Val::Int(1000)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &rows).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let row = thing_6;
                all_4.push(world.get(&row, "id").await?);
            }
            all_4
        }))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.kanban_decompose:_profile_author",
        profile_author
    ),
    code!(
        "hermes_cli.kanban_decompose:_resolve_profile_from_cfg",
        resolve_profile_from_cfg
    ),
    code!("hermes_cli.kanban_decompose:_build_roster", build_roster),
    code!("hermes_cli.kanban_decompose:_format_roster", format_roster),
    code!(
        "hermes_cli.kanban_decompose:_normalize_assignee_choice",
        normalize_assignee_choice
    ),
    code!("hermes_cli.kanban_decompose:_load_routing", load_routing),
    code!("hermes_cli.kanban_decompose:_apply_single", apply_single),
    code!(
        "hermes_cli.kanban_decompose:_clean_children",
        clean_children
    ),
    code!("hermes_cli.kanban_decompose:_apply_fanout", apply_fanout),
    code!("hermes_cli.kanban_decompose:decompose_task", decompose_task),
    code!(
        "hermes_cli.kanban_decompose:list_triage_ids",
        list_triage_ids
    ),
];
