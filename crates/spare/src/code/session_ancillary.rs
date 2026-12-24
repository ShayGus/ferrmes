//! `gateway.session_ancillary` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_ancillary:subagent_control`
fn subagent_control(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let ref_ = locals.take("ref");
        let params = locals.take("params");
        let steer = locals.take("steer");
        let fields = op(
            world,
            Op::Or,
            &set(
                world,
                vec![text("session_id"), text("profile"), text("subagent_id")],
            )
            .await?,
            &if world.is_true(&steer).await? {
                set(world, vec![text("text")]).await?
            } else {
                call(world, "builtins:set", Args::default()).await?
            },
        )
        .await?;
        if world
            .is_true(
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([params.clone()])).await?,
                    &fields,
                )
                .await?,
            )
            .await?
            || !(world
                .is_true(&world.get(&ref_, "session_id").await?)
                .await?)
            || {
                let mut found_1 = false;
                let mut each_3 = Each::of(
                    world,
                    &op(
                        world,
                        Op::Sub,
                        &fields,
                        &set(world, vec![text("profile")]).await?,
                    )
                    .await?,
                )
                .await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let k = thing_4;
                    if (!(world
                        .is_instance(
                            &world.call(&params, "get", Args::new([k.clone()])).await?,
                            &world.name("builtins:str")?,
                        )
                        .await?)
                        || !(world.is_true(&item(world, &params, &k).await?).await?))
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            }
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        if !contains(
            world,
            &world.get(&connection, "authority.sessions").await?,
            &world.get(&ref_, "session_id").await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "gateway.session_ancillary:authorize",
            Args::new([
                connection.clone(),
                ref_.clone(),
                params.clone(),
                text("session:control"),
            ]),
        )
        .await?;
        let [part_5, part_6] = unpack(
            world,
            &Val::tuple([
                item(
                    world,
                    &world.get(&connection, "authority.sessions").await?,
                    &world.get(&ref_, "session_id").await?,
                )
                .await?,
                item(world, &params, &text("subagent_id")).await?,
            ]),
        )
        .await?;
        let live = part_5;
        let sub = part_6;
        let target = call(
            world,
            "gateway.session_ancillary:physical_target",
            Args::new([world.get(&connection, "authority").await?, ref_.clone()]),
        )
        .await?;
        let mut parent = Val::None;
        let mut records = Val::None;
        let mut child = Val::None;
        let scope_7 = world.get(&live, "event_stream.lock").await?;
        enter(world, &scope_7).await?;
        let done_8 = block(async {
            call(
                world,
                "gateway.session_ancillary:_require_current_route",
                Args::new([world.get(&connection, "authority").await?, ref_.clone()])
                    .with("target", target.clone()),
            )
            .await?;
            let [part_9, part_10] = unpack(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:_owner_objects",
                    Args::new([world.get(&connection, "authority").await?, ref_.clone()]),
                )
                .await?,
            )
            .await?;
            parent = part_9;
            records = part_10;
            child = {
                let mut found_11 = None;
                let mut each_13 = Each::of(world, &records).await?;
                'search_12: while let Some(thing_14) = each_13.next(world).await? {
                    let r = thing_14;
                    if !(equal(
                        world,
                        &world
                            .call(&r, "get", Args::new([text("subagent_id")]))
                            .await?,
                        &sub,
                    )
                    .await?)
                    {
                        continue;
                    }
                    found_11 = Some(item(world, &r, &text("agent")).await?);
                    break 'search_12;
                }
                match found_11 {
                    Some(found_11) => found_11,
                    None => Val::None,
                }
            };
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_7, done_8).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&steer).await? && child.is_none() {
            let stop_unregistered_continue = world
                .look_up("agent.subagents.auto_resume:stop_unregistered_continue")
                .await?;
            let recorded = world
                .wait(
                    call(
                        world,
                        "asyncio:to_thread",
                        Args::new([
                            stop_unregistered_continue.clone(),
                            parent.clone(),
                            sub.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?;
            let scope_15 = world.get(&live, "event_stream.lock").await?;
            enter(world, &scope_15).await?;
            let done_16 = block(async {
                if !is_same(
                    &world
                        .call(
                            &world.get(&connection, "authority.sessions").await?,
                            "get",
                            Args::new([world.get(&ref_, "session_id").await?]),
                        )
                        .await?,
                    &live,
                ) {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "gateway.session_ancillary:AuthorityRefusal",
                            Args::new([text("stale_generation")]),
                        )
                        .await?,
                    )
                    .await);
                }
                call(
                    world,
                    "gateway.session_ancillary:_require_current_route",
                    Args::new([world.get(&connection, "authority").await?, ref_.clone()])
                        .with("target", target.clone()),
                )
                .await?;
                let [part_17, part_18] = unpack(
                    world,
                    &call(
                        world,
                        "gateway.session_ancillary:_owner_objects",
                        Args::new([world.get(&connection, "authority").await?, ref_.clone()]),
                    )
                    .await?,
                )
                .await?;
                let owner = part_17;
                records = part_18;
                if !is_same(&owner, &parent) {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "gateway.session_ancillary:AuthorityRefusal",
                            Args::new([text("stale_generation")]),
                        )
                        .await?,
                    )
                    .await);
                }
                if world.is_true(&recorded).await? {
                    return Ok(Flow::Return({
                        let new_19 = NewDict::default();
                        new_19.put(text("found"), Val::Bool(true));
                        new_19.put(text("subagent_id"), sub.clone());
                        new_19.done()
                    }));
                }
                child = {
                    let mut found_20 = None;
                    let mut each_22 = Each::of(world, &records).await?;
                    'search_21: while let Some(thing_23) = each_22.next(world).await? {
                        let r = thing_23;
                        if !(equal(
                            world,
                            &world
                                .call(&r, "get", Args::new([text("subagent_id")]))
                                .await?,
                            &sub,
                        )
                        .await?)
                        {
                            continue;
                        }
                        found_20 = Some(item(world, &r, &text("agent")).await?);
                        break 'search_21;
                    }
                    match found_20 {
                        Some(found_20) => found_20,
                        None => Val::None,
                    }
                };
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_15, done_16).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if child.is_none() && recorded.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_ancillary:AuthorityRefusal",
                        Args::new([text("storage_unavailable")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        if !world.is_true(&steer).await? {
            let interrupt_child = world
                .look_up("agent.subagents.registry:interrupt_child")
                .await?;
            return Ok({
                let new_24 = NewDict::default();
                new_24.put(
                    text("found"),
                    world
                        .call(
                            &interrupt_child,
                            "__call__",
                            Args::new([child.clone(), sub.clone()]).with("source", text("Desktop")),
                        )
                        .await?,
                );
                new_24.put(text("subagent_id"), sub.clone());
                new_24.done()
            });
        }
        let registry = world.look_up("agent.subagents.registry").await?;
        let mut queued = Val::None;
        let scope_25 = world.get(&registry, "_active_subagents_lock").await?;
        enter(world, &scope_25).await?;
        let done_26 = block(async {
            let record = world
                .call(
                    &world.get(&registry, "_active_subagents").await?,
                    "get",
                    Args::new([sub.clone()]),
                )
                .await?;
            queued = call(
                world,
                "builtins:bool",
                Args::new([{
                    let first_30 = Val::Bool(!child.is_none());
                    if world.is_true(&first_30).await? {
                        {
                            let first_29 = record.clone();
                            if world.is_true(&first_29).await? {
                                {
                                    let first_28 = Val::Bool(is_same(
                                        &world
                                            .call(&record, "get", Args::new([text("agent")]))
                                            .await?,
                                        &child,
                                    ));
                                    if world.is_true(&first_28).await? {
                                        {
                                            let first_27 = world
                                                .call(
                                                    &record,
                                                    "get",
                                                    Args::new([text("accepting_steer")]),
                                                )
                                                .await?;
                                            if world.is_true(&first_27).await? {
                                                world
                                                    .call(
                                                        &child,
                                                        "steer",
                                                        Args::new([item(
                                                            world,
                                                            &params,
                                                            &text("text"),
                                                        )
                                                        .await?]),
                                                    )
                                                    .await?
                                            } else {
                                                first_27
                                            }
                                        }
                                    } else {
                                        first_28
                                    }
                                }
                            } else {
                                first_29
                            }
                        }
                    } else {
                        first_30
                    }
                }]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_25, done_26).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok({
            let new_31 = NewDict::default();
            new_31.put(
                text("status"),
                if world.is_true(&queued).await? {
                    text("queued")
                } else {
                    text("rejected")
                },
            );
            new_31.put(text("subagent_id"), sub.clone());
            new_31.put(text("text"), item(world, &params, &text("text")).await?);
            new_31.done()
        })
    })
}

/// `gateway.session_ancillary:show_tools`
fn show_tools(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let ref_ = locals.take("ref");
        let params = locals.take("params");
        if world
            .is_true(
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([params.clone()])).await?,
                    &set(world, vec![text("session_id"), text("profile")]).await?,
                )
                .await?,
            )
            .await?
            || !(world
                .is_instance(
                    &world.get(&ref_, "session_id").await?,
                    &world.name("builtins:str")?,
                )
                .await?)
            || !(world
                .is_true(&world.get(&ref_, "session_id").await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let authority = Shared::of(world.get(&connection, "authority").await?);
        if !contains(
            world,
            &world.get(&authority.get(), "sessions").await?,
            &world.get(&ref_, "session_id").await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "gateway.session_ancillary:authorize",
            Args::new([
                connection.clone(),
                ref_.clone(),
                params.clone(),
                text("session:read"),
            ]),
        )
        .await?;
        let owner_scope = Shared::of(
            world
                .look_up("gateway.session_authorities:owner_scope")
                .await?,
        );
        let policy_for_source = world
            .look_up("gateway.session_policy:policy_for_source")
            .await?;
        let policy = Shared::of(
            world
                .call(
                    &policy_for_source,
                    "__call__",
                    Args::new([
                        world.get(&authority.get(), "runner").await?,
                        world
                            .get(
                                &item(
                                    world,
                                    &world.get(&authority.get(), "sessions").await?,
                                    &world.get(&ref_, "session_id").await?,
                                )
                                .await?,
                                "source",
                            )
                            .await?,
                    ]),
                )
                .await?,
        );
        let agent = Shared::of(
            world
                .call(&authority.get(), "agent", Args::new([ref_.clone()]))
                .await?,
        );
        let build = world.closure(
            "gateway.session_ancillary:show_tools.<locals>.build",
            &[],
            show_tools_build,
            vec![],
            &[
                ("agent", &agent),
                ("authority", &authority),
                ("owner_scope", &owner_scope),
                ("policy", &policy),
            ],
        );
        world
            .wait(call(world, "asyncio:to_thread", Args::new([build.clone()])).await?)
            .await
    })
}

/// `gateway.session_ancillary:show_tools.<locals>.build`
fn show_tools_build(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.shared("agent");
        let authority = locals.shared("authority");
        let owner_scope = locals.shared("owner_scope");
        let policy = locals.shared("policy");
        let tool_schemas = world.look_up("tools.schemas").await?;
        let parse_config_string_list = world
            .look_up("agent.skill_utils:parse_config_string_list")
            .await?;
        let session_disabled_toolsets = world
            .look_up("tools.toolsets:session_disabled_toolsets")
            .await?;
        let mut tools = Val::None;
        let mut sections = Val::None;
        let scope_1 = world
            .call(&owner_scope.get(), "__call__", Args::new([authority.get()]))
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut enabled = Val::None;
            let mut disabled = Val::None;
            if !agent.get().is_none() {
                let [part_3, part_4] = unpack(
                    world,
                    &Val::tuple([
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([agent.get(), text("enabled_toolsets"), Val::None]),
                        )
                        .await?,
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([agent.get(), text("disabled_toolsets"), Val::None]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                enabled = part_3;
                disabled = part_4;
            } else {
                let config = if !policy.get().is_none() {
                    world
                        .call(
                            &policy.get(),
                            "config",
                            Args::new([authority.get()]).with("secrets", Val::Bool(false)),
                        )
                        .await?
                } else {
                    NewDict::default().done()
                };
                enabled = if !policy.get().is_none() {
                    call(
                        world,
                        "builtins:list",
                        Args::new([world
                            .call(
                                &policy.get(),
                                "current_toolsets",
                                Args::new([config.clone()]),
                            )
                            .await?]),
                    )
                    .await?
                } else {
                    Val::None
                };
                disabled = world
                    .call(
                        &session_disabled_toolsets,
                        "__call__",
                        Args::new([
                            {
                                let first_5 = world
                                    .call(
                                        &parse_config_string_list,
                                        "__call__",
                                        Args::new([world
                                            .call(
                                                &{
                                                    let first_6 = world
                                                        .call(
                                                            &config,
                                                            "get",
                                                            Args::new([text("agent")]),
                                                        )
                                                        .await?;
                                                    if world.is_true(&first_6).await? {
                                                        first_6
                                                    } else {
                                                        NewDict::default().done()
                                                    }
                                                },
                                                "get",
                                                Args::new([text("disabled_toolsets")]),
                                            )
                                            .await?]),
                                    )
                                    .await?;
                                if world.is_true(&first_5).await? {
                                    first_5
                                } else {
                                    Val::None
                                }
                            },
                            if !policy.get().is_none() {
                                world.get(&policy.get(), "platform").await?
                            } else {
                                text("cli")
                            },
                        ])
                        .with(
                            "oneshot",
                            Val::Bool(
                                !policy.get().is_none()
                                    && (equal(
                                        world,
                                        &world.get(&policy.get(), "source").await?,
                                        &text("oneshot"),
                                    )
                                    .await?),
                            ),
                        ),
                    )
                    .await?;
            }
            tools = world
                .call(
                    &tool_schemas,
                    "get_tool_definitions",
                    Args::default()
                        .with("enabled_toolsets", enabled.clone())
                        .with("disabled_toolsets", disabled.clone())
                        .with("quiet_mode", Val::Bool(true))
                        .with("skip_tool_search_assembly", Val::Bool(true)),
                )
                .await?;
            sections = NewDict::default().done();
            let mut each_7 = Each::of(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([{
                        let first_9 = tools.clone();
                        if world.is_true(&first_9).await? {
                            first_9
                        } else {
                            list(vec![])
                        }
                    }])
                    .with(
                        "key",
                        world.closure(
                            "gateway.session_ancillary:show_tools.<locals>.build.<locals>.<lambda>",
                            &[],
                            show_tools_build_lambda,
                            vec![Param {
                                name: "item",
                                kind: "",
                                default: None,
                            }],
                            &[],
                        ),
                    ),
                )
                .await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let tool = thing_8;
                let name = item(
                    world,
                    &item(world, &tool, &text("function")).await?,
                    &text("name"),
                )
                .await?;
                let mut desc = item(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_10 = world
                                        .call(
                                            &item(world, &tool, &text("function")).await?,
                                            "get",
                                            Args::new([text("description"), text("")]),
                                        )
                                        .await?;
                                    if world.is_true(&first_10).await? {
                                        first_10
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                            "split",
                            Args::new([text("\n")]),
                        )
                        .await?,
                    &Val::Int(0),
                )
                .await?;
                if contains(world, &desc, &text(". ")).await? {
                    desc = item(
                        world,
                        &desc,
                        &slice(
                            world,
                            Val::None,
                            op(
                                world,
                                Op::Add,
                                &world.call(&desc, "index", Args::new([text(". ")])).await?,
                                &Val::Int(1),
                            )
                            .await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?;
                }
                world
                    .call(
                        &world
                            .call(
                                &sections,
                                "setdefault",
                                Args::new([
                                    {
                                        let first_11 = world
                                            .call(
                                                &tool_schemas,
                                                "get_toolset_for_tool",
                                                Args::new([name.clone()]),
                                            )
                                            .await?;
                                        if world.is_true(&first_11).await? {
                                            first_11
                                        } else {
                                            text("unknown")
                                        }
                                    },
                                    list(vec![]),
                                ]),
                            )
                            .await?,
                        "append",
                        Args::new([{
                            let new_12 = NewDict::default();
                            new_12.put(text("name"), name.clone());
                            new_12.put(text("description"), desc.clone());
                            new_12.done()
                        }]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok({
            let new_13 = NewDict::default();
            new_13.put(
                text("sections"),
                list({
                    let mut all_14 = Vec::new();
                    let mut each_15 = Each::of(
                        world,
                        &call(
                            world,
                            "builtins:sorted",
                            Args::new([world.call(&sections, "items", Args::default()).await?]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_16) = each_15.next(world).await? {
                        let [part_17, part_18] = unpack(world, &thing_16).await?;
                        let n = part_17;
                        let rows = part_18;
                        all_14.push({
                            let new_19 = NewDict::default();
                            new_19.put(text("name"), n.clone());
                            new_19.put(text("tools"), rows.clone());
                            new_19.done()
                        });
                    }
                    all_14
                }),
            );
            new_13.put(
                text("total"),
                call(
                    world,
                    "builtins:len",
                    Args::new([{
                        let first_20 = tools.clone();
                        if world.is_true(&first_20).await? {
                            first_20
                        } else {
                            list(vec![])
                        }
                    }]),
                )
                .await?,
            );
            new_13.done()
        })
    })
}

/// `gateway.session_ancillary:show_tools.<locals>.build.<locals>.<lambda>`
fn show_tools_build_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let item_ = locals.take("item");
        Ok(item(
            world,
            &item(world, &item_, &text("function")).await?,
            &text("name"),
        )
        .await?)
    })
}

/// `gateway.session_ancillary:reload_skills`
fn reload_skills(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let ref_ = locals.take("ref");
        let params = locals.take("params");
        if world
            .is_true(
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([params.clone()])).await?,
                    &set(world, vec![text("session_id"), text("profile")]).await?,
                )
                .await?,
            )
            .await?
            || !(world
                .is_instance(
                    &world.get(&ref_, "session_id").await?,
                    &world.name("builtins:str")?,
                )
                .await?)
            || !(world
                .is_true(&world.get(&ref_, "session_id").await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let authority = Shared::of(world.get(&connection, "authority").await?);
        if !contains(
            world,
            &world.get(&authority.get(), "sessions").await?,
            &world.get(&ref_, "session_id").await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "gateway.session_ancillary:authorize",
            Args::new([
                connection.clone(),
                ref_.clone(),
                params.clone(),
                text("session:control"),
            ]),
        )
        .await?;
        let owner_scope = Shared::of(
            world
                .look_up("gateway.session_authorities:owner_scope")
                .await?,
        );
        let policy_for_source = world
            .look_up("gateway.session_policy:policy_for_source")
            .await?;
        let policy_scope = Shared::of(world.look_up("gateway.session_policy:policy_scope").await?);
        let policy = Shared::of(
            world
                .call(
                    &policy_for_source,
                    "__call__",
                    Args::new([
                        world.get(&authority.get(), "runner").await?,
                        world
                            .get(
                                &item(
                                    world,
                                    &world.get(&authority.get(), "sessions").await?,
                                    &world.get(&ref_, "session_id").await?,
                                )
                                .await?,
                                "source",
                            )
                            .await?,
                    ]),
                )
                .await?,
        );
        let rescan = world.closure(
            "gateway.session_ancillary:reload_skills.<locals>.rescan",
            &[],
            reload_skills_rescan,
            vec![],
            &[
                ("authority", &authority),
                ("owner_scope", &owner_scope),
                ("policy", &policy),
                ("policy_scope", &policy_scope),
            ],
        );
        let result = world
            .wait(call(world, "asyncio:to_thread", Args::new([rescan.clone()])).await?)
            .await?;
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                {
                    let first_1 = world
                        .call(&result, "get", Args::new([text("added")]))
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        list(vec![])
                    }
                },
                {
                    let first_2 = world
                        .call(&result, "get", Args::new([text("removed")]))
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        list(vec![])
                    }
                },
            ]),
        )
        .await?;
        let added = part_3;
        let removed = part_4;
        let lines = op(
            world,
            Op::Add,
            &list(vec![text("Reloading skills...")]),
            &if world.is_true(&added).await? || world.is_true(&removed).await? {
                list(vec![])
            } else {
                list(vec![text("No new skills detected.")])
            },
        )
        .await?;
        let mut each_5 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([text("Added skills:"), added.clone()]),
                Val::tuple([text("Removed skills:"), removed.clone()]),
            ]),
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let [part_7, part_8] = unpack(world, &thing_6).await?;
            let label = part_7;
            let items = part_8;
            if world.is_true(&items).await? {
                world
                    .call(&lines, "append", Args::new([label.clone()]))
                    .await?;
                world
                    .call(
                        &lines,
                        "extend",
                        Args::new([list({
                            let mut all_9 = Vec::new();
                            let mut each_10 = Each::of(world, &items).await?;
                            while let Some(thing_11) = each_10.next(world).await? {
                                let item_ = thing_11;
                                all_9.push({
                                    let mut shown_12 = String::new();
                                    shown_12.push_str("  - ");
                                    shown_12 += &shown(
                                        world,
                                        &world
                                            .call(
                                                &item_,
                                                "get",
                                                Args::new([text("name"), text("")]),
                                            )
                                            .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_12)
                                });
                            }
                            all_9
                        })]),
                    )
                    .await?;
            }
        }
        world
            .call(
                &lines,
                "append",
                Args::new([{
                    let mut shown_13 = String::new();
                    shown_13 += &shown(
                        world,
                        &call(
                            world,
                            "builtins:int",
                            Args::new([{
                                let first_14 = world
                                    .call(&result, "get", Args::new([text("total")]))
                                    .await?;
                                if world.is_true(&first_14).await? {
                                    first_14
                                } else {
                                    Val::Int(0)
                                }
                            }]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_13.push_str(" skill(s) available");
                    Val::from(shown_13)
                }]),
            )
            .await?;
        Ok({
            let new_15 = NewDict::default();
            new_15.put(
                text("output"),
                world
                    .call(&text("\n"), "join", Args::new([lines.clone()]))
                    .await?,
            );
            new_15.put(text("result"), result.clone());
            new_15.done()
        })
    })
}

/// `gateway.session_ancillary:reload_skills.<locals>.rescan`
fn reload_skills_rescan(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.shared("authority");
        let owner_scope = locals.shared("owner_scope");
        let policy = locals.shared("policy");
        let policy_scope = locals.shared("policy_scope");
        let rescan_skills = world.look_up("agent.skill_commands:reload_skills").await?;
        let scope_1 = world
            .call(&owner_scope.get(), "__call__", Args::new([authority.get()]))
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world
                .call(
                    &policy_scope.get(),
                    "__call__",
                    Args::new([policy.get()]).with("authority", authority.get()),
                )
                .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                return Ok(Flow::Return(
                    world
                        .call(&rescan_skills, "__call__", Args::default())
                        .await?,
                ));
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ancillary:attach_file`
fn attach_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let ref_ = locals.take("ref");
        let params = locals.shared("params");
        let staged_upload = Shared::of(
            world
                .call(&params.get(), "get", Args::new([text("staged_upload")]))
                .await?,
        );
        if world
            .is_true(
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([params.get()])).await?,
                    &set(
                        world,
                        vec![
                            text("session_id"),
                            text("profile"),
                            text("path"),
                            text("data_url"),
                            text("name"),
                            text("staged_upload"),
                        ],
                    )
                    .await?,
                )
                .await?,
            )
            .await?
            || !(world
                .is_true(&world.get(&ref_, "session_id").await?)
                .await?)
            || {
                let mut found_1 = false;
                let mut each_3 = Each::of(
                    world,
                    &world.call(&params.get(), "items", Args::default()).await?,
                )
                .await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let [part_5, part_6] = unpack(world, &thing_4).await?;
                    let key = part_5;
                    let value = part_6;
                    if !(!equal(world, &key, &text("staged_upload")).await?) {
                        continue;
                    }
                    if (!(world
                        .is_instance(&value, &world.name("builtins:str")?)
                        .await?))
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            }
            || (!staged_upload.get().is_none()
                && !(world
                    .is_instance(&staged_upload.get(), &world.name("builtins:dict")?)
                    .await?))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        if !contains(
            world,
            &world.get(&connection, "subscriptions").await?,
            &world.get(&ref_, "session_id").await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("permission_denied")])
                        .all_named(
                            &world
                                .look_up("gateway.session_ancillary:SUBSCRIPTION_REQUIRED")
                                .await?,
                            world,
                        )
                        .await?,
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "gateway.session_ancillary:authorize",
            Args::new([
                connection.clone(),
                ref_.clone(),
                params.get(),
                text("session:submit"),
            ]),
        )
        .await?;
        if !staged_upload.get().is_none()
            && !(world
                .is_true(
                    &call(
                        world,
                        "gateway.session_ancillary:_reachable_upload_home",
                        Args::new([
                            connection.clone(),
                            world
                                .call(
                                    &staged_upload.get(),
                                    "get",
                                    Args::new([text("profile_home")]),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        let policy_for_source = world
            .look_up("gateway.session_policy:policy_for_source")
            .await?;
        let authority = Shared::of(world.get(&connection, "authority").await?);
        let source = world
            .get(
                &item(
                    world,
                    &world.get(&authority.get(), "sessions").await?,
                    &world.get(&ref_, "session_id").await?,
                )
                .await?,
                "source",
            )
            .await?;
        let policy = Shared::of(
            world
                .call(
                    &policy_for_source,
                    "__call__",
                    Args::new([world.get(&authority.get(), "runner").await?, source.clone()]),
                )
                .await?,
        );
        let server = Shared::of(world.look_up("tui_gateway.server").await?);
        let session = Shared::of(Val::None);
        let stage = world.closure(
            "gateway.session_ancillary:attach_file.<locals>.stage",
            &[],
            attach_file_stage,
            vec![],
            &[
                ("authority", &authority),
                ("params", &params),
                ("policy", &policy),
                ("server", &server),
                ("session", &session),
                ("staged_upload", &staged_upload),
            ],
        );
        let attachmentreadpermissionerror = world
            .look_up("tui_gateway.prompt_attachments:AttachmentReadPermissionError")
            .await?;
        let mut stored = Val::None;
        let mut uploaded = Val::None;
        let mut done_7 = block(async {
            let cwd = if !policy.get().is_none() {
                world.get(&policy.get(), "cwd").await?
            } else {
                world
                    .wait(
                        call(
                            world,
                            "asyncio:to_thread",
                            Args::new([
                                world
                                    .look_up("gateway.session_ancillary:_messaging_attachment_cwd")
                                    .await?,
                                authority.get(),
                                source.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?
            };
            session.set({
                let new_8 = NewDict::default();
                new_8.put(text("cwd"), cwd.clone());
                new_8.put(
                    text("profile_home"),
                    world.get(&authority.get(), "profile_id").await?,
                );
                new_8.done()
            });
            let [part_9, part_10] = unpack(
                world,
                &world
                    .wait(call(world, "asyncio:to_thread", Args::new([stage.clone()])).await?)
                    .await?,
            )
            .await?;
            stored = part_9;
            uploaded = part_10;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_11) = &done_7 {
            let error_11 = error_11.clone();
            if takes(
                world,
                &error_11,
                &world
                    .look_up("gateway.session_ancillary:AuthorityRefusal")
                    .await?,
            )
            .await?
            {
                done_7 = block(async {
                    return Err(error_11.clone());
                })
                .await;
            } else if takes(
                world,
                &error_11,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:OverflowError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_11.clone());
                done_7 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "gateway.session_ancillary:AuthorityRefusal",
                            Args::new([text("invalid_params")]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            } else if takes(world, &error_11, &attachmentreadpermissionerror).await? {
                let exc = Val::from(error_11.clone());
                done_7 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "gateway.session_ancillary:AuthorityRefusal",
                            Args::new([text("permission_denied")])
                                .with("field", text("path"))
                                .with(
                                    "detail",
                                    text(
                                        "gateway cannot read the attached file (permission denied)",
                                    ),
                                ),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            } else if takes(world, &error_11, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_11.clone());
                done_7 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "gateway.session_ancillary:AuthorityRefusal",
                            Args::new([text("storage_unavailable")]),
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
        let ref_path = if !policy.get().is_none() {
            world
                .call(
                    &server.get(),
                    "_attachment_ref_path",
                    Args::new([session.get(), stored.clone()]),
                )
                .await?
        } else {
            call(world, "builtins:str", Args::new([stored.clone()])).await?
        };
        Ok({
            let new_12 = NewDict::default();
            new_12.put(text("attached"), Val::Bool(true));
            new_12.put(text("name"), world.get(&stored, "name").await?);
            new_12.put(
                text("path"),
                call(world, "builtins:str", Args::new([stored.clone()])).await?,
            );
            new_12.put(text("ref_path"), ref_path.clone());
            new_12.put(text("ref_text"), {
                let mut shown_13 = String::new();
                shown_13.push_str("@file:");
                shown_13 += &shown(
                    world,
                    &world
                        .call(
                            &server.get(),
                            "_format_ref_value",
                            Args::new([ref_path.clone()]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_13)
            });
            new_12.put(text("uploaded"), uploaded.clone());
            new_12.done()
        })
    })
}

/// `gateway.session_ancillary:attach_file.<locals>.stage`
fn attach_file_stage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.shared("authority");
        let params = locals.shared("params");
        let policy = locals.shared("policy");
        let server = locals.shared("server");
        let session = locals.shared("session");
        let staged_upload = locals.shared("staged_upload");
        if policy.get().is_none() {
            let cross_profile_reads_confined = world
                .look_up("tools.session_search_tool:_cross_profile_reads_confined")
                .await?;
            if world
                .is_true(
                    &world
                        .call(
                            &cross_profile_reads_confined,
                            "__call__",
                            Args::new([Val::None]),
                        )
                        .await?,
                )
                .await?
            {
                let new_1 = call(
                    world,
                    "gateway.session_ancillary:Path",
                    Args::new([world.get(&authority.get(), "profile_id").await?]),
                )
                .await?;
                put_item(world, &session.get(), &text("attachment_own_home"), new_1).await?;
            }
        }
        if !staged_upload.get().is_none() {
            return world
                .call(
                    &server.get(),
                    "_stage_browser_file_attachment",
                    Args::new([
                        session.get(),
                        staged_upload.get(),
                        world
                            .call(&params.get(), "get", Args::new([text("name"), text("")]))
                            .await?,
                    ]),
                )
                .await;
        }
        world
            .call(
                &server.get(),
                "_stage_session_file_attachment",
                Args::new([session.get()])
                    .with(
                        "raw_path",
                        world
                            .call(&params.get(), "get", Args::new([text("path"), text("")]))
                            .await?,
                    )
                    .with(
                        "data_url",
                        world
                            .call(
                                &params.get(),
                                "get",
                                Args::new([text("data_url"), text("")]),
                            )
                            .await?,
                    )
                    .with(
                        "name",
                        world
                            .call(&params.get(), "get", Args::new([text("name"), text("")]))
                            .await?,
                    ),
            )
            .await
    })
}

/// `gateway.session_ancillary:_messaging_attachment_cwd`
fn messaging_attachment_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let source = locals.take("source");
        let profilerouterejected = world
            .look_up("gateway.profile_routing:ProfileRouteRejected")
            .await?;
        let resolve_profile_home_for_source = world
            .look_up("gateway.run_profile_home:resolve_profile_home_for_source")
            .await?;
        let inbound_cwd = world
            .look_up("gateway.session_context_refs:_inbound_cwd")
            .await?;
        let messaging_platform = world
            .look_up("gateway.session_route_recovery:_messaging_platform")
            .await?;
        let terminalpolicyunavailable = world
            .look_up("terminal_backends.terminal_scope:TerminalPolicyUnavailable")
            .await?;
        if source.is_none()
            || (world
                .call(
                    &messaging_platform,
                    "__call__",
                    Args::new([world.get(&source, "platform.value").await?]),
                )
                .await?
                .is_none())
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        let home = world
            .call(
                &call(
                    world,
                    "gateway.session_ancillary:Path",
                    Args::new([world.get(&authority, "profile_id").await?]),
                )
                .await?,
                "resolve",
                Args::default(),
            )
            .await?;
        let mut routed = Val::None;
        let mut exc = Val::None;
        let mut done_1 = block(async {
            routed = world
                .call(
                    &world
                        .call(
                            &resolve_profile_home_for_source,
                            "__call__",
                            Args::new([world.get(&authority, "runner").await?, source.clone()]),
                        )
                        .await?,
                    "resolve",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &profilerouterejected).await? {
                exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "gateway.session_ancillary:AuthorityRefusal",
                            Args::new([text("profile_mismatch")]),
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
        if !equal(world, &routed, &home).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("profile_mismatch")]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_true(&world.call(&home, "is_dir", Args::default()).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("storage_unavailable")]),
                )
                .await?,
            )
            .await);
        }
        let mut cwd = Val::None;
        let mut done_3 = block(async {
            cwd = world
                .call(
                    &inbound_cwd,
                    "__call__",
                    Args::new([world.get(&authority, "runner").await?, source.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &terminalpolicyunavailable).await? {
                exc = Val::from(error_4.clone());
                done_3 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "gateway.session_ancillary:AuthorityRefusal",
                            Args::new([text("storage_unavailable")])
                                .with("field", text("terminal"))
                                .with("detail", text("the profile terminal policy cannot be read")),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&cwd).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("storage_unavailable")]),
                )
                .await?,
            )
            .await);
        }
        let mut done_5 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "gateway.session_ancillary:Path",
                                        Args::new([cwd.clone()]),
                                    )
                                    .await?,
                                    "expanduser",
                                    Args::default(),
                                )
                                .await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &Val::tuple([
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                exc = Val::from(error_6.clone());
                done_5 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "gateway.session_ancillary:AuthorityRefusal",
                            Args::new([text("storage_unavailable")])
                                .with("field", text("terminal"))
                                .with("detail", text("the workspace cannot be resolved")),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ancillary:_reachable_upload_home`
fn reachable_upload_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let raw_home = locals.take("raw_home");
        let path = world.look_up("pathlib:Path").await?;
        if !(world
            .is_instance(&raw_home, &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&raw_home).await?
        {
            return Ok(Val::Bool(false));
        }
        let mut homes = set(
            world,
            vec![world.get(&connection, "authority.profile_id").await?],
        )
        .await?;
        if world
            .is_true(&world.get(&connection, "host_scoped").await?)
            .await?
        {
            let registry = call(
                world,
                "builtins:getattr",
                Args::new([
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            world.get(&connection, "authority").await?,
                            text("runner"),
                            Val::None,
                        ]),
                    )
                    .await?,
                    text("session_authorities"),
                    Val::None,
                ]),
            )
            .await?;
            homes = change(
                world,
                Op::Or,
                &homes,
                &set(world, {
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &{
                        let first_4 = registry.clone();
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            Val::tuple([])
                        }
                    })
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let sibling = thing_3;
                        all_1.push(world.get(&sibling, "profile_id").await?);
                    }
                    all_1
                })
                .await?,
            )
            .await?;
        }
        let mut done_5 = block(async {
            let target = world
                .call(
                    &world
                        .call(&path, "__call__", Args::new([raw_home.clone()]))
                        .await?,
                    "resolve",
                    Args::default(),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool({
                let mut found_6 = false;
                let mut each_8 = Each::of(world, &homes).await?;
                'search_7: while let Some(thing_9) = each_8.next(world).await? {
                    let home = thing_9;
                    if (equal(
                        world,
                        &world
                            .call(
                                &world
                                    .call(&path, "__call__", Args::new([home.clone()]))
                                    .await?,
                                "resolve",
                                Args::default(),
                            )
                            .await?,
                        &target,
                    )
                    .await?)
                    {
                        found_6 = true;
                        break 'search_7;
                    }
                }
                found_6
            })));
        })
        .await;
        if let Err(error_10) = &done_5 {
            let error_10 = error_10.clone();
            if takes(
                world,
                &error_10,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_5 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ancillary:approvals`
fn approvals(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let ref_ = locals.take("ref");
        let params = locals.take("params");
        let ack = locals.take("ack");
        let fields = op(
            world,
            Op::Or,
            &set(world, vec![text("session_id"), text("profile")]).await?,
            &if world.is_true(&ack).await? {
                set(world, vec![text("request_id")]).await?
            } else {
                call(world, "builtins:set", Args::default()).await?
            },
        )
        .await?;
        if world
            .is_true(
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([params.clone()])).await?,
                    &fields,
                )
                .await?,
            )
            .await?
            || !(world
                .is_instance(
                    &world.get(&ref_, "session_id").await?,
                    &world.name("builtins:str")?,
                )
                .await?)
            || !(world
                .is_true(&world.get(&ref_, "session_id").await?)
                .await?)
            || (world.is_true(&ack).await?
                && (!(world
                    .is_instance(
                        &world
                            .call(&params, "get", Args::new([text("request_id")]))
                            .await?,
                        &world.name("builtins:str")?,
                    )
                    .await?)
                    || !(world
                        .is_true(&item(world, &params, &text("request_id")).await?)
                        .await?)))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let authority = world.get(&connection, "authority").await?;
        if !contains(
            world,
            &world.get(&authority, "sessions").await?,
            &world.get(&ref_, "session_id").await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "gateway.session_ancillary:authorize",
            Args::new([
                connection.clone(),
                ref_.clone(),
                params.clone(),
                text("session:read"),
            ]),
        )
        .await?;
        let live = item(
            world,
            &world.get(&authority, "sessions").await?,
            &world.get(&ref_, "session_id").await?,
        )
        .await?;
        let mut pending = Val::None;
        let scope_1 = world.get(&live, "event_stream.lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            pending = list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &world
                        .call(
                            &world.get(&live, "controls.pending").await?,
                            "values",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7] = unpack(world, &thing_5).await?;
                    let route_2 = part_6;
                    let prompt = part_7;
                    if !(equal(
                        world,
                        &item(world, &prompt, &text("kind")).await?,
                        &text("approval"),
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_3.push(Val::tuple([route_2.clone(), prompt.clone()]));
                }
                all_3
            });
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&ack).await? {
            let ack_gateway_approval = world.look_up("approval.gate:ack_gateway_approval").await?;
            let route = {
                let mut found_8 = None;
                let mut each_10 = Each::of(world, &pending).await?;
                'search_9: while let Some(thing_11) = each_10.next(world).await? {
                    let [part_12, part_13] = unpack(world, &thing_11).await?;
                    let route_2 = part_12;
                    let prompt = part_13;
                    if !(equal(
                        world,
                        &item(world, &prompt, &text("prompt_id")).await?,
                        &item(world, &params, &text("request_id")).await?,
                    )
                    .await?)
                    {
                        continue;
                    }
                    found_8 = Some(route_2.clone());
                    break 'search_9;
                }
                match found_8 {
                    Some(found_8) => found_8,
                    None => Val::None,
                }
            };
            return Ok({
                let new_14 = NewDict::default();
                new_14.put(text("acknowledged"), {
                    let first_15 = Val::Bool(!route.is_none());
                    if world.is_true(&first_15).await? {
                        world
                            .call(
                                &ack_gateway_approval,
                                "__call__",
                                Args::new([
                                    route.clone(),
                                    item(world, &params, &text("request_id")).await?,
                                ]),
                            )
                            .await?
                    } else {
                        first_15
                    }
                });
                new_14.done()
            });
        }
        Ok({
            let new_16 = NewDict::default();
            new_16.put(
                text("approvals"),
                list({
                    let mut all_17 = Vec::new();
                    let mut each_18 = Each::of(world, &pending).await?;
                    while let Some(thing_19) = each_18.next(world).await? {
                        let [part_20, part_21] = unpack(world, &thing_19).await?;
                        let _unused = part_20;
                        let prompt = part_21;
                        all_17.push({
                            let new_22 = NewDict::default();
                            new_22.put(
                                text("request_id"),
                                item(world, &prompt, &text("prompt_id")).await?,
                            );
                            new_22.put(
                                text("command"),
                                item(world, &prompt, &text("command")).await?,
                            );
                            new_22.put(
                                text("description"),
                                item(world, &prompt, &text("description")).await?,
                            );
                            new_22.put(
                                text("choices"),
                                call(
                                    world,
                                    "builtins:list",
                                    Args::new([item(world, &prompt, &text("choices")).await?]),
                                )
                                .await?,
                            );
                            new_22.put(
                                text("allow_permanent"),
                                Val::Bool(
                                    contains(
                                        world,
                                        &item(world, &prompt, &text("choices")).await?,
                                        &text("always"),
                                    )
                                    .await?,
                                ),
                            );
                            new_22.done()
                        });
                    }
                    all_17
                }),
            );
            new_16.done()
        })
    })
}

/// `gateway.session_ancillary:read`
fn read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let ref_ = locals.shared("ref");
        let params = locals.shared("params");
        let kind = locals.shared("kind");
        let fields = op(
            world,
            Op::Or,
            &set(world, vec![text("session_id"), text("profile")]).await?,
            &if equal(world, &kind.get(), &text("tail")).await? {
                set(world, vec![text("subagent_id")]).await?
            } else {
                call(world, "builtins:set", Args::default()).await?
            },
        )
        .await?;
        if world
            .is_true(
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([params.get()])).await?,
                    &fields,
                )
                .await?,
            )
            .await?
            || !(world
                .is_instance(
                    &world.get(&ref_.get(), "session_id").await?,
                    &world.name("builtins:str")?,
                )
                .await?)
            || !(world
                .is_true(&world.get(&ref_.get(), "session_id").await?)
                .await?)
            || ((equal(world, &kind.get(), &text("tail")).await?)
                && (!(world
                    .is_instance(
                        &world
                            .call(&params.get(), "get", Args::new([text("subagent_id")]))
                            .await?,
                        &world.name("builtins:str")?,
                    )
                    .await?)
                    || !(world
                        .is_true(&item(world, &params.get(), &text("subagent_id")).await?)
                        .await?)))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let authority = Shared::of(world.get(&connection, "authority").await?);
        if !contains(
            world,
            &world.get(&authority.get(), "sessions").await?,
            &world.get(&ref_.get(), "session_id").await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "gateway.session_ancillary:authorize",
            Args::new([
                connection.clone(),
                ref_.get(),
                params.get(),
                text("session:read"),
            ]),
        )
        .await?;
        let live = Shared::of(
            item(
                world,
                &world.get(&authority.get(), "sessions").await?,
                &world.get(&ref_.get(), "session_id").await?,
            )
            .await?,
        );
        let project = world.closure(
            "gateway.session_ancillary:read.<locals>.project",
            &[],
            read_project,
            vec![],
            &[
                ("authority", &authority),
                ("kind", &kind),
                ("live", &live),
                ("params", &params),
                ("ref", &ref_),
            ],
        );
        world
            .wait(call(world, "asyncio:to_thread", Args::new([project.clone()])).await?)
            .await
    })
}

/// `gateway.session_ancillary:read.<locals>.project`
fn read_project(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.shared("authority");
        let kind = locals.shared("kind");
        let live = locals.shared("live");
        let params = locals.shared("params");
        let ref_ = locals.shared("ref");
        if equal(world, &kind.get(), &text("control")).await? {
            return call(
                world,
                "gateway.session_ancillary:locked_projection",
                Args::new([
                    authority.get(),
                    live.get(),
                    ref_.get(),
                    call(
                        world,
                        "gateway.session_ancillary:partial",
                        Args::new([
                            world.look_up("gateway.session_ancillary:_project").await?,
                            authority.get(),
                            ref_.get(),
                            params.get(),
                            kind.get(),
                        ]),
                    )
                    .await?,
                ])
                .with("lock", Val::Bool(false)),
            )
            .await;
        }
        let run = world.closure(
            "gateway.session_ancillary:read.<locals>.project.<locals>.run",
            &[],
            read_project_run,
            vec![],
            &[
                ("authority", &authority),
                ("kind", &kind),
                ("live", &live),
                ("params", &params),
                ("ref", &ref_),
            ],
        );
        call(
            world,
            "gateway.session_ancillary:_while_live",
            Args::new([authority.get(), live.get(), ref_.get(), run.clone()]),
        )
        .await
    })
}

/// `gateway.session_ancillary:read.<locals>.project.<locals>.run`
fn read_project_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.shared("authority");
        let kind = locals.shared("kind");
        let live = locals.shared("live");
        let params = locals.shared("params");
        let ref_ = locals.shared("ref");
        let target = call(
            world,
            "gateway.session_ancillary:physical_target",
            Args::new([authority.get(), ref_.get()]),
        )
        .await?;
        if equal(world, &kind.get(), &text("tail")).await? {
            let path = call(
                world,
                "gateway.session_ancillary:locked_projection",
                Args::new([
                    authority.get(),
                    live.get(),
                    ref_.get(),
                    call(
                        world,
                        "gateway.session_ancillary:partial",
                        Args::new([
                            world
                                .look_up("gateway.session_ancillary:_project_tail_path")
                                .await?,
                            authority.get(),
                            ref_.get(),
                            item(world, &params.get(), &text("subagent_id")).await?,
                            target.clone(),
                        ]),
                    )
                    .await?,
                ]),
            )
            .await?;
            return call(
                world,
                "gateway.session_ancillary:_read_tail_file",
                Args::new([
                    item(world, &params.get(), &text("subagent_id")).await?,
                    path.clone(),
                ]),
            )
            .await;
        }
        let lineage = if equal(world, &kind.get(), &text("processes")).await? {
            call(
                world,
                "gateway.session_ancillary:_process_lineage",
                Args::new([authority.get(), ref_.get(), live.get()]),
            )
            .await?
        } else {
            call(world, "builtins:frozenset", Args::default()).await?
        };
        let stored = if equal(world, &kind.get(), &text("subagents")).await? {
            call(
                world,
                "gateway.session_ancillary:_compression_lineage",
                Args::new([
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([authority.get(), text("persistence"), Val::None]),
                    )
                    .await?,
                    target.clone(),
                ]),
            )
            .await?
        } else {
            Val::None
        };
        call(
            world,
            "gateway.session_ancillary:locked_projection",
            Args::new([
                authority.get(),
                live.get(),
                ref_.get(),
                call(
                    world,
                    "gateway.session_ancillary:partial",
                    Args::new([
                        world.look_up("gateway.session_ancillary:_project").await?,
                        authority.get(),
                        ref_.get(),
                        params.get(),
                        kind.get(),
                        lineage.clone(),
                        stored.clone(),
                        target.clone(),
                    ]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `gateway.session_ancillary:_while_live`
fn while_live(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let live = locals.take("live");
        let ref_ = locals.take("ref");
        let fn_ = locals.take("fn");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world.call(&fn_, "__call__", Args::default()).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:KeyError")?).await? {
                done_1 = block(async {
                    if !is_same(
                        &world
                            .call(
                                &world.get(&authority, "sessions").await?,
                                "get",
                                Args::new([world.get(&ref_, "session_id").await?]),
                            )
                            .await?,
                        &live,
                    ) {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "gateway.session_ancillary:AuthorityRefusal",
                                Args::new([text("not_found")]),
                            )
                            .await?,
                            &Val::None,
                        )
                        .await);
                    }
                    return Err(error_2.clone());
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

/// `gateway.session_ancillary:locked_projection`
fn locked_projection(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let live = locals.take("live");
        let ref_ = locals.take("ref");
        let project = locals.take("project");
        let lock = locals.take("lock");
        let nullcontext = world.look_up("contextlib:nullcontext").await?;
        let scope_1 = if world.is_true(&lock).await? {
            world.get(&live, "event_stream.lock").await?
        } else {
            world
                .call(&nullcontext, "__call__", Args::default())
                .await?
        };
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "gateway.session_ancillary:_while_live",
                    Args::new([
                        authority.clone(),
                        live.clone(),
                        ref_.clone(),
                        project.clone(),
                    ]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ancillary:_project`
fn project(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let ref_ = locals.take("ref");
        let params = locals.take("params");
        let kind = locals.take("kind");
        let lineage = locals.take("lineage");
        let stored = locals.take("stored");
        let target = locals.take("target");
        if equal(world, &kind, &text("control")).await? {
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(
                    text("control"),
                    call(
                        world,
                        "gateway.session_ancillary:control_snapshot",
                        Args::new([authority.clone(), ref_.clone()]),
                    )
                    .await?,
                );
                new_1.done()
            });
        }
        call(
            world,
            "gateway.session_ancillary:_require_current_route",
            Args::new([authority.clone(), ref_.clone()]).with("target", target.clone()),
        )
        .await?;
        let [part_2, part_3] = unpack(
            world,
            &call(
                world,
                "gateway.session_ancillary:_owner_objects",
                Args::new([authority.clone(), ref_.clone()])
                    .with(
                        "include_fallback_evicted",
                        Val::Bool(equal(world, &kind, &text("subagents")).await?),
                    )
                    .with("stored", stored.clone()),
            )
            .await?,
        )
        .await?;
        let agent = part_2;
        let records = part_3;
        if equal(world, &kind, &text("subagents")).await? {
            return Ok({
                let new_4 = NewDict::default();
                new_4.put(
                    text("subagents"),
                    list({
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(world, &records).await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let record = thing_7;
                            all_5.push(
                                call(
                                    world,
                                    "gateway.session_ancillary:subagent_row",
                                    Args::new([record.clone()]),
                                )
                                .await?,
                            );
                        }
                        all_5
                    }),
                );
                new_4.put(text("delegations"), list(vec![]));
                new_4.done()
            });
        }
        if equal(world, &kind, &text("tail")).await? {
            return call(
                world,
                "gateway.session_ancillary:subagent_tail",
                Args::new([
                    records.clone(),
                    item(world, &params, &text("subagent_id")).await?,
                ]),
            )
            .await;
        }
        Ok({
            let new_8 = NewDict::default();
            new_8.put(
                text("processes"),
                call(
                    world,
                    "gateway.session_ancillary:process_snapshot",
                    Args::new([
                        authority.clone(),
                        ref_.clone(),
                        agent.clone(),
                        records.clone(),
                        lineage.clone(),
                    ]),
                )
                .await?,
            );
            new_8.done()
        })
    })
}

/// `gateway.session_ancillary:_owned_targets`
fn owned_targets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let ref_ = locals.shared("ref");
        let params = locals.take("params");
        let select = locals.shared("select");
        let authority = Shared::of(world.get(&connection, "authority").await?);
        if !contains(
            world,
            &world.get(&authority.get(), "sessions").await?,
            &world.get(&ref_.get(), "session_id").await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "gateway.session_ancillary:authorize",
            Args::new([
                connection.clone(),
                ref_.get(),
                params.clone(),
                text("session:control"),
            ]),
        )
        .await?;
        let live = Shared::of(
            item(
                world,
                &world.get(&authority.get(), "sessions").await?,
                &world.get(&ref_.get(), "session_id").await?,
            )
            .await?,
        );
        let targets = Shared::of(world.closure(
            "gateway.session_ancillary:_owned_targets.<locals>.targets",
            &[],
            owned_targets_targets,
            vec![
                Param {
                    name: "lineage",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "target",
                    kind: "",
                    default: None,
                },
            ],
            &[
                ("authority", &authority),
                ("ref", &ref_),
                ("select", &select),
            ],
        ));
        let lookup = world.closure(
            "gateway.session_ancillary:_owned_targets.<locals>.lookup",
            &[],
            owned_targets_lookup,
            vec![],
            &[
                ("authority", &authority),
                ("live", &live),
                ("ref", &ref_),
                ("targets", &targets),
            ],
        );
        world
            .wait(call(world, "asyncio:to_thread", Args::new([lookup.clone()])).await?)
            .await
    })
}

/// `gateway.session_ancillary:_owned_targets.<locals>.targets`
fn owned_targets_targets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lineage = locals.take("lineage");
        let target = locals.take("target");
        let authority = locals.shared("authority");
        let ref_ = locals.shared("ref");
        let select = locals.shared("select");
        call(
            world,
            "gateway.session_ancillary:_require_current_route",
            Args::new([authority.get(), ref_.get()]).with("target", target.clone()),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "gateway.session_ancillary:_owner_objects",
                Args::new([authority.get(), ref_.get()]),
            )
            .await?,
        )
        .await?;
        let agent = part_1;
        let records = part_2;
        let module = call(
            world,
            "sys:modules.get",
            Args::new([text("terminal_backends.process_registry")]),
        )
        .await?;
        if module.is_none() {
            return Ok(Val::tuple([Val::None, list(vec![])]));
        }
        let registry = world.get(&module, "process_registry").await?;
        let [part_3, part_4] = unpack(
            world,
            &call(
                world,
                "gateway.session_ancillary:_ownership",
                Args::new([
                    authority.get(),
                    ref_.get(),
                    agent.clone(),
                    records.clone(),
                    lineage.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        let keys = part_3;
        let owners = part_4;
        let scope_5 = world.get(&registry, "_lock").await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            return Ok(Flow::Return(Val::tuple([
                registry.clone(),
                list({
                    let mut all_7 = Vec::new();
                    let mut each_8 = Each::of(
                        world,
                        &call(
                            world,
                            "gateway.session_ancillary:_owned_locked",
                            Args::new([registry.clone(), keys.clone(), owners.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        let p = thing_9;
                        if !(world
                            .is_true(
                                &world
                                    .call(&select.get(), "__call__", Args::new([p.clone()]))
                                    .await?,
                            )
                            .await?)
                        {
                            continue;
                        }
                        all_7.push(world.get(&p, "id").await?);
                    }
                    all_7
                }),
            ])));
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ancillary:_owned_targets.<locals>.lookup`
fn owned_targets_lookup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.shared("authority");
        let live = locals.shared("live");
        let ref_ = locals.shared("ref");
        let targets = locals.shared("targets");
        call(
            world,
            "gateway.session_ancillary:_while_live",
            Args::new([
                authority.get(),
                live.get(),
                ref_.get(),
                world.closure(
                    "gateway.session_ancillary:_owned_targets.<locals>.lookup.<locals>.<lambda>",
                    &[],
                    owned_targets_lookup_lambda,
                    vec![],
                    &[
                        ("authority", &authority),
                        ("live", &live),
                        ("ref", &ref_),
                        ("targets", &targets),
                    ],
                ),
            ]),
        )
        .await
    })
}

/// `gateway.session_ancillary:_owned_targets.<locals>.lookup.<locals>.<lambda>`
fn owned_targets_lookup_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.shared("authority");
        let live = locals.shared("live");
        let ref_ = locals.shared("ref");
        let targets = locals.shared("targets");
        Ok(call(
            world,
            "gateway.session_ancillary:locked_projection",
            Args::new([
                authority.get(),
                live.get(),
                ref_.get(),
                call(
                    world,
                    "gateway.session_ancillary:partial",
                    Args::new([
                        targets.get(),
                        call(
                            world,
                            "gateway.session_ancillary:_process_lineage",
                            Args::new([authority.get(), ref_.get(), live.get()]),
                        )
                        .await?,
                        call(
                            world,
                            "gateway.session_ancillary:physical_target",
                            Args::new([authority.get(), ref_.get()]),
                        )
                        .await?,
                    ]),
                )
                .await?,
            ]),
        )
        .await?)
    })
}

/// `gateway.session_ancillary:kill_process`
fn kill_process(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let ref_ = locals.take("ref");
        let params = locals.shared("params");
        if world
            .is_true(
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([params.get()])).await?,
                    &set(
                        world,
                        vec![text("session_id"), text("process_id"), text("profile")],
                    )
                    .await?,
                )
                .await?,
            )
            .await?
            || !(world
                .is_true(&world.get(&ref_, "session_id").await?)
                .await?)
            || !(world
                .is_instance(
                    &world
                        .call(&params.get(), "get", Args::new([text("process_id")]))
                        .await?,
                    &world.name("builtins:str")?,
                )
                .await?)
            || !(world
                .is_true(&item(world, &params.get(), &text("process_id")).await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let [part_1, part_2] = unpack(
            world,
            &world
                .wait(
                    call(
                        world,
                        "gateway.session_ancillary:_owned_targets",
                        Args::new([connection.clone(), ref_.clone(), params.get()]).with(
                            "select",
                            world.closure(
                                "gateway.session_ancillary:kill_process.<locals>.<lambda>",
                                &[],
                                kill_process_lambda,
                                vec![Param {
                                    name: "p",
                                    kind: "",
                                    default: None,
                                }],
                                &[("params", &params)],
                            ),
                        ),
                    )
                    .await?,
                )
                .await?,
        )
        .await?;
        let registry = part_1;
        let ids = part_2;
        if !world.is_true(&ids).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("process_not_found")]),
                )
                .await?,
            )
            .await);
        }
        world
            .wait(
                call(
                    world,
                    "asyncio:to_thread",
                    Args::new([
                        world.get(&registry, "kill_process").await?,
                        item(world, &ids, &Val::Int(0)).await?,
                    ]),
                )
                .await?,
            )
            .await
    })
}

/// `gateway.session_ancillary:kill_process.<locals>.<lambda>`
fn kill_process_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let p = locals.take("p");
        let params = locals.shared("params");
        Ok(Val::Bool(
            equal(
                world,
                &world.get(&p, "id").await?,
                &item(world, &params.get(), &text("process_id")).await?,
            )
            .await?,
        ))
    })
}

/// `gateway.session_ancillary:reload_mcp`
fn reload_mcp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let ref_ = locals.take("ref");
        let params = locals.shared("params");
        if world
            .is_true(
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([params.get()])).await?,
                    &set(
                        world,
                        vec![
                            text("session_id"),
                            text("confirm"),
                            text("always"),
                            text("answer"),
                            text("rev"),
                            text("profile"),
                        ],
                    )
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
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        if !contains(
            world,
            &world.get(&connection, "actor.capabilities").await?,
            &text("session:control"),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        let mcp_reload_choice = Shared::of(
            world
                .look_up("approval.slash_confirm:mcp_reload_choice")
                .await?,
        );
        let mcp_reload_opt_out = Shared::of(
            world
                .look_up("approval.slash_confirm:mcp_reload_opt_out")
                .await?,
        );
        let mcp_reload_refusal = Shared::of(
            world
                .look_up("approval.slash_confirm:mcp_reload_refusal")
                .await?,
        );
        let home = call(
            world,
            "gateway.session_ancillary:Path",
            Args::new([world.get(&connection, "authority.profile_id").await?]),
        )
        .await?;
        let decide = world.closure(
            "gateway.session_ancillary:reload_mcp.<locals>.decide",
            &[],
            reload_mcp_decide,
            vec![],
            &[
                ("mcp_reload_choice", &mcp_reload_choice),
                ("mcp_reload_refusal", &mcp_reload_refusal),
                ("params", &params),
            ],
        );
        let [part_1, part_2] = unpack(
            world,
            &world
                .wait(
                    call(
                        world,
                        "asyncio:to_thread",
                        Args::new([
                            world
                                .look_up("gateway.session_ancillary:_in_profile_scope")
                                .await?,
                            home.clone(),
                            decide.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?,
        )
        .await?;
        let consent = Shared::of(part_1);
        let refusal = part_2;
        if !refusal.is_none() {
            return Ok(refusal.clone());
        }
        let suppress_interactive_oauth = Shared::of(
            world
                .look_up("tools.mcp.auth:suppress_interactive_oauth")
                .await?,
        );
        let discovery = Shared::of(world.look_up("tools.mcp.manager").await?);
        let reconcile = world.closure(
            "gateway.session_ancillary:reload_mcp.<locals>.reconcile",
            &[],
            reload_mcp_reconcile,
            vec![],
            &[
                ("discovery", &discovery),
                ("params", &params),
                ("suppress_interactive_oauth", &suppress_interactive_oauth),
            ],
        );
        let [part_3, part_4, part_5] = unpack(
            world,
            &world
                .wait(call(world, "asyncio:to_thread", Args::new([reconcile.clone()])).await?)
                .await?,
        )
        .await?;
        let mut result = part_3;
        let ready = Shared::of(part_4);
        let failed = Shared::of(part_5);
        let settle = world.closure(
            "gateway.session_ancillary:reload_mcp.<locals>.settle",
            &[],
            reload_mcp_settle,
            vec![],
            &[
                ("consent", &consent),
                ("discovery", &discovery),
                ("failed", &failed),
                ("mcp_reload_opt_out", &mcp_reload_opt_out),
                ("ready", &ready),
            ],
        );
        let [part_6, part_7] = unpack(
            world,
            &world
                .wait(
                    call(
                        world,
                        "asyncio:to_thread",
                        Args::new([
                            world
                                .look_up("gateway.session_ancillary:_in_profile_scope")
                                .await?,
                            home.clone(),
                            settle.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?,
        )
        .await?;
        let opted_out = part_6;
        let notes = part_7;
        result = {
            let new_8 = NewDict::default();
            new_8.all(&result, world).await?;
            new_8.put(
                text("added"),
                list({
                    let mut all_9 = Vec::new();
                    let mut each_10 = Each::of(
                        world,
                        &world
                            .call(&result, "get", Args::new([text("added"), list(vec![])]))
                            .await?,
                    )
                    .await?;
                    while let Some(thing_11) = each_10.next(world).await? {
                        let name = thing_11;
                        if !(!contains(world, &failed.get(), &name).await?) {
                            continue;
                        }
                        all_9.push(name.clone());
                    }
                    all_9
                }),
            );
            new_8.done()
        };
        let served_profile_name = world
            .look_up("gateway.session_authorities:served_profile_name")
            .await?;
        let runner = world.get(&connection, "authority.runner").await?;
        let multiplex = call(
            world,
            "builtins:bool",
            Args::new([call(
                world,
                "builtins:getattr",
                Args::new([
                    world.get(&runner, "config").await?,
                    text("multiplex_profiles"),
                    Val::Bool(false),
                ]),
            )
            .await?]),
        )
        .await?;
        world
            .call(
                &runner,
                "_mcp_reload_refresh_cached_agents",
                Args::new([
                    multiplex.clone(),
                    world
                        .call(
                            &served_profile_name,
                            "__call__",
                            Args::new([world.get(&connection, "authority.profile_id").await?]),
                        )
                        .await?,
                ]),
            )
            .await?;
        let session = world
            .wait(
                call(
                    world,
                    "gateway.session_ancillary:_commit_session_mcp",
                    Args::new([connection.clone(), ref_.clone(), params.get()]),
                )
                .await?,
            )
            .await?;
        let held_rev = if world
            .is_true(
                &world
                    .call(&params.get(), "get", Args::new([text("rev")]))
                    .await?,
            )
            .await?
        {
            world
                .wait(
                    call(
                        world,
                        "gateway.session_ancillary:_held_mcp_rev",
                        Args::new([connection.clone(), ref_.clone()]),
                    )
                    .await?,
                )
                .await?
        } else {
            text("")
        };
        if world.is_true(&failed.get()).await?
            && (!equal(world, &session, &text("applied")).await?)
            && !(world
                .is_true(
                    &world
                        .call(&result, "get", Args::new([text("removed")]))
                        .await?,
                )
                .await?
                || world
                    .is_true(&item(world, &result, &text("added")).await?)
                    .await?)
            && (!equal(
                world,
                &world
                    .call(&params.get(), "get", Args::new([text("rev")]))
                    .await?,
                &held_rev,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("mcp_servers_unavailable")])
                        .with("field", text("mcp_servers"))
                        .with("detail", {
                            let mut shown_12 = String::new();
                            shown_12 += &shown(
                                world,
                                &world
                                    .call(
                                        &world
                                            .look_up("gateway.session_ancillary:_OPT_OUT_DETAIL")
                                            .await?,
                                        "get",
                                        Args::new([
                                            Val::tuple([consent.get(), opted_out.clone()]),
                                            text(""),
                                        ]),
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_12.push_str("did not connect: ");
                            shown_12 += &shown(
                                world,
                                &world
                                    .call(&text(", "), "join", Args::new([failed.get()]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_12)
                        }),
                )
                .await?,
            )
            .await);
        }
        let changed = {
            let first_13 = world
                .call(
                    &text(", "),
                    "join",
                    Args::new([list({
                        let mut all_14 = Vec::new();
                        let mut each_15 =
                            Each::of(world, &world.call(&result, "items", Args::default()).await?)
                                .await?;
                        while let Some(thing_16) = each_15.next(world).await? {
                            let [part_17, part_18] = unpack(world, &thing_16).await?;
                            let k = part_17;
                            let v = part_18;
                            if !world.is_true(&v).await? {
                                continue;
                            }
                            all_14.push({
                                let mut shown_19 = String::new();
                                shown_19 += &shown(world, &k, ' ', "").await?;
                                shown_19.push_str(": ");
                                shown_19 += &shown(
                                    world,
                                    &world
                                        .call(&text(", "), "join", Args::new([v.clone()]))
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_19)
                            });
                        }
                        all_14
                    })]),
                )
                .await?;
            if world.is_true(&first_13).await? {
                first_13
            } else {
                text("no server changes")
            }
        };
        let note = world.call(&{ let new_20 = NewDict::default();
new_20.put(text("applied"), text("; this chat's tools changed for its next turn"));
new_20.put(text("busy"), text("; this chat is busy: its new tools apply once the turn finishes and reload runs again or the chat is reopened"));
new_20.done() }, "get", Args::new([{ let first_21 = session.clone();
if world.is_true(&first_21).await? { first_21 } else { text("") } }, text("")])).await?;
        let selected = if world.is_true(&session).await? {
            {
                let new_22 = NewDict::default();
                new_22.put(
                    text("session_servers"),
                    world
                        .wait(
                            call(
                                world,
                                "asyncio:to_thread",
                                Args::new([
                                    world
                                        .look_up("gateway.session_ancillary:_session_servers")
                                        .await?,
                                    world.get(&connection, "authority").await?,
                                    world.get(&ref_, "session_id").await?,
                                    ready.get(),
                                ]),
                            )
                            .await?,
                        )
                        .await?,
                );
                new_22.done()
            }
        } else {
            NewDict::default().done()
        };
        Ok({
            let new_23 = NewDict::default();
            new_23.put(text("status"), text("reloaded"));
            new_23.put(
                text("message"),
                world
                    .call(
                        &text("\n"),
                        "join",
                        Args::new([list({
                            let mut all_24 = Vec::new();
                            all_24.push({
                                let mut shown_25 = String::new();
                                shown_25.push_str("MCP servers reconciled (");
                                shown_25 += &shown(world, &changed, ' ', "").await?;
                                shown_25.push_str(")");
                                shown_25 += &shown(world, &note, ' ', "").await?;
                                Val::from(shown_25)
                            });
                            all_24.extend(world.items(&notes).await?);
                            all_24
                        })]),
                    )
                    .await?,
            );
            new_23
                .all(
                    &if world.is_true(&opted_out).await? {
                        {
                            let new_26 = NewDict::default();
                            new_26.put(text("opted_out"), Val::Bool(true));
                            new_26.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_23
                .all(
                    &if world.is_true(&held_rev).await? {
                        {
                            let new_27 = NewDict::default();
                            new_27.put(text("loaded_rev"), held_rev.clone());
                            new_27.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_23
                .all(
                    &if world.is_true(&session).await? {
                        {
                            let new_28 = NewDict::default();
                            new_28.put(text("session"), session.clone());
                            new_28.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_23
                .all(
                    &if world.is_true(&failed.get()).await? {
                        {
                            let new_29 = NewDict::default();
                            new_29.put(text("unavailable"), failed.get());
                            new_29.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_23.all(&selected, world).await?;
            new_23.done()
        })
    })
}

/// `gateway.session_ancillary:reload_mcp.<locals>.decide`
fn reload_mcp_decide(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mcp_reload_choice = locals.shared("mcp_reload_choice");
        let mcp_reload_refusal = locals.shared("mcp_reload_refusal");
        let params = locals.shared("params");
        let consent = world
            .call(
                &mcp_reload_choice.get(),
                "__call__",
                Args::new([params.get()]),
            )
            .await?;
        Ok(Val::tuple([
            consent.clone(),
            world
                .call(
                    &mcp_reload_refusal.get(),
                    "__call__",
                    Args::new([consent.clone()]),
                )
                .await?,
        ]))
    })
}

/// `gateway.session_ancillary:reload_mcp.<locals>.reconcile`
fn reload_mcp_reconcile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let discovery = locals.shared("discovery");
        let params = locals.shared("params");
        let suppress_interactive_oauth = locals.shared("suppress_interactive_oauth");
        let scope_1 = world
            .call(
                &suppress_interactive_oauth.get(),
                "__call__",
                Args::default(),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !contains(world, &params.get(), &text("rev")).await? {
                world
                    .call(
                        &discovery.get(),
                        "retry_mcp_connections_now",
                        Args::default(),
                    )
                    .await?;
            }
            let reconciled = world
                .call(
                    &discovery.get(),
                    "reconcile_mcp_servers_with_config",
                    Args::default(),
                )
                .await?;
            if !contains(world, &params.get(), &text("rev")).await? {
                let wake_disconnected_mcp_servers = world
                    .look_up("tools.mcp.runtime:wake_disconnected_mcp_servers")
                    .await?;
                world
                    .call(&wake_disconnected_mcp_servers, "__call__", Args::default())
                    .await?;
            }
            return Ok(Flow::Return(Val::tuple({
                let mut all_3 = Vec::new();
                all_3.push(reconciled.clone());
                all_3.extend(
                    world
                        .items(
                            &world
                                .call(&discovery.get(), "mcp_reload_outcome", Args::default())
                                .await?,
                        )
                        .await?,
                );
                all_3
            })));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ancillary:reload_mcp.<locals>.settle`
fn reload_mcp_settle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let consent = locals.shared("consent");
        let discovery = locals.shared("discovery");
        let failed = locals.shared("failed");
        let mcp_reload_opt_out = locals.shared("mcp_reload_opt_out");
        let ready = locals.shared("ready");
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &mcp_reload_opt_out.get(),
                    "__call__",
                    Args::new([consent.get()]),
                )
                .await?,
        )
        .await?;
        let opted = part_1;
        let line = part_2;
        Ok(Val::tuple([
            opted.clone(),
            world
                .call(
                    &discovery.get(),
                    "mcp_reload_notes",
                    Args::new([
                        call(world, "builtins:bool", Args::new([ready.get()])).await?,
                        failed.get(),
                        if world.is_true(&opted).await? {
                            text("")
                        } else {
                            line.clone()
                        },
                    ]),
                )
                .await?,
        ]))
    })
}

/// `gateway.session_ancillary:stop_processes`
fn stop_processes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let ref_ = locals.take("ref");
        let params = locals.take("params");
        if world
            .is_true(
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([params.clone()])).await?,
                    &set(world, vec![text("session_id"), text("profile")]).await?,
                )
                .await?,
            )
            .await?
            || !(world
                .is_instance(
                    &world.get(&ref_, "session_id").await?,
                    &world.name("builtins:str")?,
                )
                .await?)
            || !(world
                .is_true(&world.get(&ref_, "session_id").await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let [part_1, part_2] = unpack(
            world,
            &world
                .wait(
                    call(
                        world,
                        "gateway.session_ancillary:_owned_targets",
                        Args::new([connection.clone(), ref_.clone(), params.clone()]).with(
                            "select",
                            world.closure(
                                "gateway.session_ancillary:stop_processes.<locals>.<lambda>",
                                &[],
                                stop_processes_lambda,
                                vec![Param {
                                    name: "p",
                                    kind: "",
                                    default: None,
                                }],
                                &[],
                            ),
                        ),
                    )
                    .await?,
                )
                .await?,
        )
        .await?;
        let registry = Shared::of(part_1);
        let targets = Shared::of(part_2);
        let kill = world.closure(
            "gateway.session_ancillary:stop_processes.<locals>.kill",
            &[],
            stop_processes_kill,
            vec![],
            &[("registry", &registry), ("targets", &targets)],
        );
        let killed = if world.is_true(&targets.get()).await? {
            world
                .wait(call(world, "asyncio:to_thread", Args::new([kill.clone()])).await?)
                .await?
        } else {
            Val::Int(0)
        };
        Ok({
            let new_3 = NewDict::default();
            new_3.put(text("killed"), killed.clone());
            new_3.put(
                text("delegations"),
                world
                    .wait(
                        call(
                            world,
                            "asyncio:to_thread",
                            Args::new([
                                world
                                    .look_up("gateway.session_ancillary:_interrupt_delegations")
                                    .await?,
                                world.get(&connection, "authority").await?,
                                ref_.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?,
            );
            new_3.done()
        })
    })
}

/// `gateway.session_ancillary:stop_processes.<locals>.<lambda>`
fn stop_processes_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let p = locals.take("p");
        Ok({
            let first_1 = Val::Bool(!(world.is_true(&world.get(&p, "exited").await?).await?));
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world.get(&p, "_scope_stop_pending").await?
            }
        })
    })
}

/// `gateway.session_ancillary:stop_processes.<locals>.kill`
fn stop_processes_kill(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let registry = locals.shared("registry");
        let targets = locals.shared("targets");
        let results = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &targets.get()).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let pid = thing_3;
                all_1.push(
                    world
                        .call(
                            &registry.get(),
                            "kill_process",
                            Args::new([pid.clone()])
                                .with("source", text("process.stop"))
                                .with("consume_output", Val::Bool(false)),
                        )
                        .await?,
                );
            }
            all_1
        });
        call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &results).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let r = thing_6;
                    all_4.push(Val::Bool(
                        (contains(
                            world,
                            &set(world, vec![text("killed"), text("already_exited")]).await?,
                            &world.call(&r, "get", Args::new([text("status")])).await?,
                        )
                        .await?)
                            && (!contains(world, &r, &text("scope_stop_failed")).await?),
                    ));
                }
                all_4
            })]),
        )
        .await
    })
}

/// `gateway.session_ancillary:_interrupt_delegations`
fn interrupt_delegations(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let ref_ = locals.take("ref");
        let module = call(
            world,
            "sys:modules.get",
            Args::new([text("agent.subagents.background")]),
        )
        .await?;
        if module.is_none() {
            return Ok(Val::Int(0));
        }
        world
            .call(
                &module,
                "interrupt_for_session",
                Args::default()
                    .with(
                        "session_key",
                        world
                            .get(
                                &item(
                                    world,
                                    &world.get(&authority, "sessions").await?,
                                    &world.get(&ref_, "session_id").await?,
                                )
                                .await?,
                                "route",
                            )
                            .await?,
                    )
                    .with(
                        "parent_session_id",
                        call(
                            world,
                            "gateway.session_ancillary:physical_target",
                            Args::new([authority.clone(), ref_.clone()]),
                        )
                        .await?,
                    )
                    .with("reason", text("/stop")),
            )
            .await
    })
}

/// `gateway.session_ancillary:_require_current_route`
fn require_current_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let ref_ = locals.take("ref");
        let mut target = locals.take("target");
        let live = item(
            world,
            &world.get(&authority, "sessions").await?,
            &world.get(&ref_, "session_id").await?,
        )
        .await?;
        target = if target.is_none() {
            call(
                world,
                "gateway.session_ancillary:physical_target",
                Args::new([authority.clone(), ref_.clone()]),
            )
            .await?
        } else {
            target.clone()
        };
        let store = world.get(&authority, "runner.session_store").await?;
        let scope_1 = world.get(&store, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let entry = world
                .call(
                    &world.get(&store, "_entries").await?,
                    "get",
                    Args::new([world.get(&live, "route").await?]),
                )
                .await?;
            if entry.is_none()
                || (!equal(world, &world.get(&entry, "session_id").await?, &target).await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_ancillary:AuthorityRefusal",
                        Args::new([text("stale_generation")]),
                    )
                    .await?,
                )
                .await);
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ancillary:_owner_objects`
fn owner_objects(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let ref_ = locals.take("ref");
        let include_fallback_evicted = locals.take("include_fallback_evicted");
        let stored = locals.take("stored");
        let managed_policy = world
            .look_up("gateway.session_managed_worker:managed_policy")
            .await?;
        if !world
            .call(
                &managed_policy,
                "__call__",
                Args::new([authority.clone(), ref_.clone()]),
            )
            .await?
            .is_none()
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_ancillary:AuthorityRefusal",
                    Args::new([text("unsupported_projection")]),
                )
                .await?,
            )
            .await);
        }
        let agent = world
            .call(&authority, "agent", Args::new([ref_.clone()]))
            .await?;
        let session_id = if world.is_true(&include_fallback_evicted).await? {
            if !stored.is_none() {
                world.get(&ref_, "session_id").await?
            } else {
                call(
                    world,
                    "gateway.session_ancillary:physical_target",
                    Args::new([authority.clone(), ref_.clone()]),
                )
                .await?
            }
        } else {
            Val::None
        };
        let route = if world.is_true(&include_fallback_evicted).await? {
            world
                .get(
                    &item(
                        world,
                        &world.get(&authority, "sessions").await?,
                        &world.get(&ref_, "session_id").await?,
                    )
                    .await?,
                    "route",
                )
                .await?
        } else {
            Val::None
        };
        let session_db = if world.is_true(&include_fallback_evicted).await? {
            call(
                world,
                "builtins:getattr",
                Args::new([authority.clone(), text("persistence"), Val::None]),
            )
            .await?
        } else {
            Val::None
        };
        Ok(Val::tuple([
            agent.clone(),
            call(
                world,
                "gateway.session_ancillary:subagent_records",
                Args::new([agent.clone()])
                    .with("session_id", session_id.clone())
                    .with("session_db", session_db.clone())
                    .with("route", route.clone())
                    .with("target_sids", stored.clone())
                    .with("include_fallback_evicted", include_fallback_evicted.clone()),
            )
            .await?,
        ]))
    })
}

/// `gateway.session_ancillary:_has_fallback_evicted_ancestor`
fn has_fallback_evicted_ancestor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let target_sids = locals.take("target_sids");
        let expected_db = locals.take("expected_db");
        let route = locals.take("route");
        let registry = locals.take("registry");
        if !world.is_true(&target_sids).await? {
            return Ok(Val::Bool(false));
        }
        let mut each_1 = Each::of(
            world,
            &world
                .call(&registry, "ancestors", Args::new([agent.clone()]))
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let current = thing_2;
            let marker = call(
                world,
                "builtins:getattr",
                Args::new([
                    current.clone(),
                    text("_evicted_on_fallback"),
                    Val::Bool(false),
                ]),
            )
            .await?;
            if !matches!(marker.clone(), Val::Bool(true))
                || (world
                    .is_instance(&marker, &world.name("builtins:str")?)
                    .await?
                    && world
                        .is_true(&call(world, "builtins:bool", Args::new([marker.clone()])).await?)
                        .await?)
            {
                continue;
            }
            if !contains(
                world,
                &target_sids,
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([current.clone(), text("session_id"), Val::None]),
                )
                .await?,
            )
            .await?
            {
                continue;
            }
            if (!expected_db.is_none()
                || (!call(
                    world,
                    "builtins:getattr",
                    Args::new([current.clone(), text("_session_db"), Val::None]),
                )
                .await?
                .is_none()))
                && (!is_same(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([current.clone(), text("_session_db"), Val::None]),
                    )
                    .await?,
                    &expected_db,
                ))
            {
                continue;
            }
            if !route.is_none() && (!equal(world, &marker, &route).await?) {
                continue;
            }
            if route.is_none()
                && world
                    .is_instance(&marker, &world.name("builtins:str")?)
                    .await?
                && (!contains(
                    world,
                    &Val::tuple([Val::None, marker.clone()]),
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([current.clone(), text("gateway_session_key"), Val::None]),
                    )
                    .await?,
                )
                .await?)
            {
                continue;
            }
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(false))
    })
}

/// `gateway.session_ancillary:subagent_records`
fn subagent_records(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parent = locals.take("parent");
        let session_id = locals.take("session_id");
        let session_db = locals.take("session_db");
        let route = locals.take("route");
        let include_fallback_evicted = locals.take("include_fallback_evicted");
        let mut target_sids = locals.take("target_sids");
        let registry = call(
            world,
            "sys:modules.get",
            Args::new([text("agent.subagents.registry")]),
        )
        .await?;
        let target_sid = if world.is_true(&include_fallback_evicted).await? {
            {
                let first_1 = session_id.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([parent.clone(), text("session_id"), Val::None]),
                    )
                    .await?
                }
            }
        } else {
            Val::None
        };
        if registry.is_none() || (parent.is_none() && !world.is_true(&target_sid).await?) {
            return Ok(list(vec![]));
        }
        let expected_db = if !session_db.is_none() {
            session_db.clone()
        } else {
            call(
                world,
                "builtins:getattr",
                Args::new([parent.clone(), text("_session_db"), Val::None]),
            )
            .await?
        };
        let effective_route = if !route.is_none() {
            route.clone()
        } else {
            call(
                world,
                "builtins:getattr",
                Args::new([parent.clone(), text("gateway_session_key"), Val::None]),
            )
            .await?
        };
        target_sids = if target_sids.is_none() {
            call(
                world,
                "gateway.session_ancillary:_compression_lineage",
                Args::new([expected_db.clone(), target_sid.clone()]),
            )
            .await?
        } else {
            target_sids.clone()
        };
        let scope_2 = world.get(&registry, "_active_subagents_lock").await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            let records = call(
                world,
                "builtins:list",
                Args::new([world
                    .call(
                        &world.get(&registry, "_active_subagents").await?,
                        "values",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
            let owned = {
                let new_4 = NewDict::default();
                let mut each_5 = Each::of(world, &records).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let record = thing_6;
                    if !((!parent.is_none()
                        && world
                            .is_true(
                                &world
                                    .call(
                                        &registry,
                                        "_is_descendant_of",
                                        Args::new([
                                            world
                                                .call(&record, "get", Args::new([text("agent")]))
                                                .await?,
                                            parent.clone(),
                                        ]),
                                    )
                                    .await?,
                            )
                            .await?)
                        || world
                            .is_true(
                                &call(
                                    world,
                                    "gateway.session_ancillary:_has_fallback_evicted_ancestor",
                                    Args::new([
                                        world
                                            .call(&record, "get", Args::new([text("agent")]))
                                            .await?,
                                        target_sids.clone(),
                                        expected_db.clone(),
                                        effective_route.clone(),
                                        registry.clone(),
                                    ]),
                                )
                                .await?,
                            )
                            .await?
                        || world
                            .is_true(
                                &call(
                                    world,
                                    "gateway.session_ancillary:_owned_by_lineage",
                                    Args::new([
                                        record.clone(),
                                        target_sids.clone(),
                                        expected_db.clone(),
                                    ]),
                                )
                                .await?,
                            )
                            .await?)
                    {
                        continue;
                    }
                    new_4.put(
                        call(world, "builtins:id", Args::new([record.clone()])).await?,
                        record.clone(),
                    );
                }
                new_4.done()
            };
            return Ok(Flow::Return(list({
                let mut all_7 = Vec::new();
                let mut each_8 = Each::of(world, &records).await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let record = thing_9;
                    if !((contains(
                        world,
                        &owned,
                        &call(world, "builtins:id", Args::new([record.clone()])).await?,
                    )
                    .await?)
                        || world
                            .is_true(
                                &call(
                                    world,
                                    "gateway.session_ancillary:_below_owned",
                                    Args::new([
                                        record.clone(),
                                        world.call(&owned, "values", Args::default()).await?,
                                        expected_db.clone(),
                                        registry.clone(),
                                    ]),
                                )
                                .await?,
                            )
                            .await?)
                    {
                        continue;
                    }
                    all_7.push(call(world, "builtins:dict", Args::new([record.clone()])).await?);
                }
                all_7
            })));
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ancillary:_below_owned`
fn below_owned(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let owned = locals.take("owned");
        let expected_db = locals.take("expected_db");
        let registry = locals.take("registry");
        let store_home_key = world.look_up("persistence_assembly:store_home_key").await?;
        let expected = world
            .call(
                &store_home_key,
                "__call__",
                Args::new([expected_db.clone()]),
            )
            .await?;
        if expected.is_none()
            || (!equal(
                world,
                &world
                    .call(
                        &store_home_key,
                        "__call__",
                        Args::new([call(
                            world,
                            "builtins:getattr",
                            Args::new([
                                world
                                    .call(&record, "get", Args::new([text("agent")]))
                                    .await?,
                                text("_session_db"),
                                Val::None,
                            ]),
                        )
                        .await?]),
                    )
                    .await?,
                &expected,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &owned).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let r = thing_4;
                if (world
                    .is_true(
                        &world
                            .call(
                                &registry,
                                "_is_descendant_of",
                                Args::new([
                                    world
                                        .call(&record, "get", Args::new([text("agent")]))
                                        .await?,
                                    world.call(&r, "get", Args::new([text("agent")])).await?,
                                ]),
                            )
                            .await?,
                    )
                    .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `gateway.session_ancillary:_owned_by_lineage`
fn owned_by_lineage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let target_sids = locals.take("target_sids");
        let expected_db = locals.take("expected_db");
        if !world.is_true(&target_sids).await?
            || (!contains(
                world,
                &target_sids,
                &world
                    .call(&record, "get", Args::new([text("owner_agent_session_id")]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let store_home_key = world.look_up("persistence_assembly:store_home_key").await?;
        let expected = world
            .call(
                &store_home_key,
                "__call__",
                Args::new([expected_db.clone()]),
            )
            .await?;
        Ok(Val::Bool(
            !expected.is_none()
                && (equal(
                    world,
                    &world
                        .call(
                            &store_home_key,
                            "__call__",
                            Args::new([call(
                                world,
                                "builtins:getattr",
                                Args::new([
                                    world
                                        .call(&record, "get", Args::new([text("agent")]))
                                        .await?,
                                    text("_session_db"),
                                    Val::None,
                                ]),
                            )
                            .await?]),
                        )
                        .await?,
                    &expected,
                )
                .await?),
        ))
    })
}

/// `gateway.session_ancillary:_compression_lineage`
fn compression_lineage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let session_id = locals.take("session_id");
        if !world.is_true(&session_id).await? {
            return call(world, "builtins:frozenset", Args::default()).await;
        }
        let persistence = world.look_up("persistence_assembly:Persistence").await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                set(world, vec![session_id.clone()]).await?,
                session_id.clone(),
            ]),
        )
        .await?;
        let ids = part_1;
        let mut current = part_2;
        let mut row = Val::None;
        if world.is_instance(&db, &persistence).await? {
            row = world
                .call(
                    &world.get(&db, "sessions").await?,
                    "get",
                    Args::new([current.clone()]),
                )
                .await?;
            while world.is_true(&row).await?
                && world
                    .is_true(
                        &world
                            .call(
                                &world.get(&db, "lineage").await?,
                                "is_compression_child",
                                Args::new([row.clone()]),
                            )
                            .await?,
                    )
                    .await?
                && (!contains(world, &ids, &world.get(&row, "parent_session_id").await?).await?)
                && (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([ids.clone()])).await?,
                    &Val::Int(200),
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                current = world.get(&row, "parent_session_id").await?;
                world
                    .call(&ids, "add", Args::new([current.clone()]))
                    .await?;
                row = world
                    .call(
                        &world.get(&db, "sessions").await?,
                        "get",
                        Args::new([current.clone()]),
                    )
                    .await?;
            }
            return call(world, "builtins:frozenset", Args::new([ids.clone()])).await;
        }
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "builtins:getattr",
                    Args::new([db.clone(), text("_is_compression_child_row"), Val::None]),
                )
                .await?,
                call(
                    world,
                    "builtins:getattr",
                    Args::new([db.clone(), text("get_session"), Val::None]),
                )
                .await?,
            ]),
        )
        .await?;
        let is_child = part_3;
        let get = part_4;
        if world
            .is_true(&call(world, "builtins:callable", Args::new([is_child.clone()])).await?)
            .await?
            && world
                .is_true(&call(world, "builtins:callable", Args::new([get.clone()])).await?)
                .await?
        {
            row = world
                .call(&get, "__call__", Args::new([current.clone()]))
                .await?;
            while world.is_true(&row).await?
                && world
                    .is_true(
                        &world
                            .call(&is_child, "__call__", Args::new([row.clone()]))
                            .await?,
                    )
                    .await?
                && (!contains(
                    world,
                    &ids,
                    &item(world, &row, &text("parent_session_id")).await?,
                )
                .await?)
                && (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([ids.clone()])).await?,
                    &Val::Int(200),
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                current = item(world, &row, &text("parent_session_id")).await?;
                world
                    .call(&ids, "add", Args::new([current.clone()]))
                    .await?;
                row = world
                    .call(&get, "__call__", Args::new([current.clone()]))
                    .await?;
            }
            return call(world, "builtins:frozenset", Args::new([ids.clone()])).await;
        }
        let lineage = call(
            world,
            "builtins:getattr",
            Args::new([db.clone(), text("get_compression_lineage"), Val::None]),
        )
        .await?;
        let found = if world
            .is_true(&call(world, "builtins:callable", Args::new([lineage.clone()])).await?)
            .await?
        {
            world
                .call(&lineage, "__call__", Args::new([session_id.clone()]))
                .await?
        } else {
            Val::None
        };
        op(
            world,
            Op::Or,
            &call(
                world,
                "builtins:frozenset",
                Args::new([
                    if world
                        .is_instance(
                            &found,
                            &Val::tuple([
                                world.name("builtins:list")?,
                                world.name("builtins:tuple")?,
                            ]),
                        )
                        .await?
                    {
                        found.clone()
                    } else {
                        Val::tuple([])
                    },
                ]),
            )
            .await?,
            &ids,
        )
        .await
    })
}

/// `gateway.session_ancillary:subagent_row`
fn subagent_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let child = call(
            world,
            "builtins:getattr",
            Args::new([
                world
                    .call(&record, "get", Args::new([text("agent")]))
                    .await?,
                text("session_id"),
                Val::None,
            ]),
        )
        .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1
                .all(
                    &{
                        let new_2 = NewDict::default();
                        let mut each_3 = Each::of(
                            world,
                            &world
                                .look_up("gateway.session_ancillary:_SUBAGENT_FIELDS")
                                .await?,
                        )
                        .await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let key = thing_4;
                            new_2.put(
                                key.clone(),
                                world.call(&record, "get", Args::new([key.clone()])).await?,
                            );
                        }
                        new_2.done()
                    },
                    world,
                )
                .await?;
            new_1.put(
                text("child_session_id"),
                if world
                    .is_instance(&child, &world.name("builtins:str")?)
                    .await?
                    && world.is_true(&child).await?
                {
                    child.clone()
                } else {
                    Val::None
                },
            );
            new_1.done()
        })
    })
}

/// `gateway.session_ancillary:_read_tail_file`
fn read_tail_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let subagent_id = locals.take("subagent_id");
        let path = locals.take("path");
        let result = {
            let new_1 = NewDict::default();
            new_1.put(text("subagent_id"), subagent_id.clone());
            new_1.put(text("available"), Val::Bool(false));
            new_1.put(text("text"), text(""));
            new_1.put(text("truncated"), Val::Bool(false));
            new_1.done()
        };
        if !world.is_true(&path).await? {
            return Ok(result.clone());
        }
        let mut size = Val::None;
        let mut text_ = Val::None;
        let mut done_2 = block(async {
            let scope_3 = call(
                world,
                "builtins:open",
                Args::new([path.clone(), text("rb")]),
            )
            .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let stream = entered_5;
                size = world
                    .call(&stream, "seek", Args::new([Val::Int(0), Val::Int(2)]))
                    .await?;
                world
                    .call(
                        &stream,
                        "seek",
                        Args::new([call(
                            world,
                            "builtins:max",
                            Args::new([
                                Val::Int(0),
                                op(
                                    world,
                                    Op::Sub,
                                    &size,
                                    &world
                                        .look_up("gateway.session_ancillary:_TAIL_BYTES")
                                        .await?,
                                )
                                .await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?;
                text_ = world
                    .call(
                        &world
                            .call(
                                &stream,
                                "read",
                                Args::new([world
                                    .look_up("gateway.session_ancillary:_TAIL_BYTES")
                                    .await?]),
                            )
                            .await?,
                        "decode",
                        Args::new([text("utf-8")]).with("errors", text("ignore")),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_2 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
                done_2 = block(async {
                    return Ok(Flow::Return(result.clone()));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok({
            let new_7 = NewDict::default();
            new_7.all(&result, world).await?;
            new_7.put(text("available"), Val::Bool(true));
            new_7.put(text("text"), text_.clone());
            new_7.put(
                text("truncated"),
                Val::Bool(
                    ordered(
                        world,
                        &size,
                        &world
                            .look_up("gateway.session_ancillary:_TAIL_BYTES")
                            .await?,
                        std::cmp::Ordering::is_gt,
                    )
                    .await?,
                ),
            );
            new_7.done()
        })
    })
}

/// `gateway.session_ancillary:_process_lineage`
fn process_lineage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let ref_ = locals.take("ref");
        let live = locals.take("live");
        let authority_persistence = world
            .look_up("gateway.session_persistence:authority_persistence")
            .await?;
        let mut target = Val::None;
        let mut done_1 = block(async {
            target = call(
                world,
                "gateway.session_ancillary:physical_target",
                Args::new([authority.clone(), ref_.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:KeyError")?).await? {
                done_1 = block(async {
                    if !is_same(
                        &world
                            .call(
                                &world.get(&authority, "sessions").await?,
                                "get",
                                Args::new([world.get(&ref_, "session_id").await?]),
                            )
                            .await?,
                        &live,
                    ) {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "gateway.session_ancillary:AuthorityRefusal",
                                Args::new([text("not_found")]),
                            )
                            .await?,
                            &Val::None,
                        )
                        .await);
                    }
                    return Err(error_2.clone());
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "gateway.session_ancillary:_compression_lineage",
            Args::new([
                world
                    .call(
                        &authority_persistence,
                        "__call__",
                        Args::new([authority.clone()]),
                    )
                    .await?,
                target.clone(),
            ]),
        )
        .await
    })
}

/// `gateway.session_ancillary:_ownership`
fn ownership(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let ref_ = locals.take("ref");
        let agent = locals.take("agent");
        let records = locals.take("records");
        let lineage = locals.take("lineage");
        let [part_2, part_3] = unpack(
            world,
            &Val::tuple([
                set(world, {
                    let mut all_1 = Vec::new();
                    all_1.push(
                        world
                            .get(
                                &item(
                                    world,
                                    &world.get(&authority, "sessions").await?,
                                    &world.get(&ref_, "session_id").await?,
                                )
                                .await?,
                                "route",
                            )
                            .await?,
                    );
                    all_1.extend(world.items(&lineage).await?);
                    all_1
                })
                .await?,
                call(world, "builtins:set", Args::new([lineage.clone()])).await?,
            ]),
        )
        .await?;
        let keys = part_2;
        let owners = part_3;
        if !agent.is_none() {
            world
                .call(
                    &owners,
                    "add",
                    Args::new([call(
                        world,
                        "builtins:getattr",
                        Args::new([agent.clone(), text("session_id"), Val::None]),
                    )
                    .await?]),
                )
                .await?;
        }
        world
            .call(
                &owners,
                "update",
                Args::new([list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(world, &records).await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let r = thing_6;
                        all_4.push(
                            world
                                .call(&r, "get", Args::new([text("subagent_id")]))
                                .await?,
                        );
                    }
                    all_4
                })]),
            )
            .await?;
        world
            .call(&owners, "discard", Args::new([Val::None]))
            .await?;
        world
            .call(&owners, "discard", Args::new([text("")]))
            .await?;
        Ok(Val::tuple([keys.clone(), owners.clone()]))
    })
}

/// `gateway.session_ancillary:_owned_locked`
fn owned_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let registry = locals.take("registry");
        let keys = locals.take("keys");
        let owners = locals.take("owners");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &Val::tuple({
                    let mut all_4 = Vec::new();
                    all_4.extend(
                        world
                            .items(
                                &world
                                    .call(
                                        &world.get(&registry, "_running").await?,
                                        "values",
                                        Args::default(),
                                    )
                                    .await?,
                            )
                            .await?,
                    );
                    all_4.extend(
                        world
                            .items(
                                &world
                                    .call(
                                        &world.get(&registry, "_finished").await?,
                                        "values",
                                        Args::default(),
                                    )
                                    .await?,
                            )
                            .await?,
                    );
                    all_4
                }),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                if !((contains(world, &keys, &world.get(&p, "session_key").await?).await?)
                    && (contains(world, &owners, &{
                        let first_5 = world.get(&p, "owner_task_id").await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            world.get(&p, "task_id").await?
                        }
                    })
                    .await?))
                {
                    continue;
                }
                all_1.push(p.clone());
            }
            all_1
        }))
    })
}

/// `gateway.session_ancillary:process_snapshot`
fn process_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let ref_ = locals.take("ref");
        let agent = locals.take("agent");
        let records = locals.take("records");
        let lineage = locals.take("lineage");
        let module = call(
            world,
            "sys:modules.get",
            Args::new([text("terminal_backends.process_registry")]),
        )
        .await?;
        if module.is_none() {
            return Ok(list(vec![]));
        }
        let registry = world.get(&module, "process_registry").await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "gateway.session_ancillary:_ownership",
                Args::new([
                    authority.clone(),
                    ref_.clone(),
                    agent.clone(),
                    records.clone(),
                    lineage.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        let keys = part_1;
        let owners = part_2;
        let scope_3 = world.get(&registry, "_lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            return Ok(Flow::Return(list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(
                    world,
                    &call(
                        world,
                        "gateway.session_ancillary:_owned_locked",
                        Args::new([registry.clone(), keys.clone(), owners.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let p = thing_7;
                    all_5.push({
                        let new_8 = NewDict::default();
                        new_8.put(text("session_id"), world.get(&p, "id").await?);
                        new_8.put(
                            text("command"),
                            item(
                                world,
                                &world.get(&p, "command").await?,
                                &slice(world, Val::None, Val::Int(200), Val::None).await?,
                            )
                            .await?,
                        );
                        new_8.put(
                            text("status"),
                            if world.is_true(&world.get(&p, "exited").await?).await? {
                                text("exited")
                            } else {
                                text("running")
                            },
                        );
                        new_8.put(text("exit_code"), world.get(&p, "exit_code").await?);
                        new_8.put(text("started_epoch"), world.get(&p, "started_at").await?);
                        new_8.put(text("exited_at"), {
                            let first_9 = world.get(&p, "exited_at").await?;
                            if world.is_true(&first_9).await? {
                                first_9
                            } else {
                                Val::None
                            }
                        });
                        new_8.put(
                            text("completion_reason"),
                            if world.is_true(&world.get(&p, "exited").await?).await? {
                                world.get(&p, "completion_reason").await?
                            } else {
                                Val::None
                            },
                        );
                        new_8.put(
                            text("output_tail"),
                            item(
                                world,
                                &world.get(&p, "output_buffer").await?,
                                &slice(
                                    world,
                                    negative(
                                        world,
                                        &world
                                            .look_up(
                                                "gateway.session_ancillary:_PROCESS_TAIL_CHARS",
                                            )
                                            .await?,
                                    )
                                    .await?,
                                    Val::None,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                        );
                        new_8.done()
                    });
                }
                all_5
            })));
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_ancillary:subagent_control",
        subagent_control
    ),
    code!("gateway.session_ancillary:show_tools", show_tools),
    code!("gateway.session_ancillary:reload_skills", reload_skills),
    code!("gateway.session_ancillary:attach_file", attach_file),
    code!(
        "gateway.session_ancillary:_messaging_attachment_cwd",
        messaging_attachment_cwd
    ),
    code!(
        "gateway.session_ancillary:_reachable_upload_home",
        reachable_upload_home
    ),
    code!("gateway.session_ancillary:approvals", approvals),
    code!("gateway.session_ancillary:read", read),
    code!("gateway.session_ancillary:_while_live", while_live),
    code!(
        "gateway.session_ancillary:locked_projection",
        locked_projection
    ),
    code!("gateway.session_ancillary:_project", project),
    code!("gateway.session_ancillary:_owned_targets", owned_targets),
    code!("gateway.session_ancillary:kill_process", kill_process),
    code!("gateway.session_ancillary:reload_mcp", reload_mcp),
    code!("gateway.session_ancillary:stop_processes", stop_processes),
    code!(
        "gateway.session_ancillary:_interrupt_delegations",
        interrupt_delegations
    ),
    code!(
        "gateway.session_ancillary:_require_current_route",
        require_current_route
    ),
    code!("gateway.session_ancillary:_owner_objects", owner_objects),
    code!(
        "gateway.session_ancillary:_has_fallback_evicted_ancestor",
        has_fallback_evicted_ancestor
    ),
    code!(
        "gateway.session_ancillary:subagent_records",
        subagent_records
    ),
    code!("gateway.session_ancillary:_below_owned", below_owned),
    code!(
        "gateway.session_ancillary:_owned_by_lineage",
        owned_by_lineage
    ),
    code!(
        "gateway.session_ancillary:_compression_lineage",
        compression_lineage
    ),
    code!("gateway.session_ancillary:subagent_row", subagent_row),
    code!("gateway.session_ancillary:_read_tail_file", read_tail_file),
    code!(
        "gateway.session_ancillary:_process_lineage",
        process_lineage
    ),
    code!("gateway.session_ancillary:_ownership", ownership),
    code!("gateway.session_ancillary:_owned_locked", owned_locked),
    code!(
        "gateway.session_ancillary:process_snapshot",
        process_snapshot
    ),
];
