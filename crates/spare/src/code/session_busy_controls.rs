//! `gateway.session_busy_controls` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_busy_controls:authorize`
fn authorize(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let ref_ = locals.take("ref");
        let params = locals.take("params");
        let capability = locals.take("capability");
        world
            .call(
                &world.get(&connection, "authority").await?,
                "authorize",
                Args::new([
                    world.get(&connection, "actor").await?,
                    ref_.clone(),
                    capability.clone(),
                ]),
            )
            .await?;
        if !world
            .call(&params, "get", Args::new([text("profile")]))
            .await?
            .is_none()
        {
            let profile_matches_home = world
                .look_up("hermes_cli.profiles:profile_matches_home")
                .await?;
            let profile = item(world, &params, &text("profile")).await?;
            if !(world
                .is_instance(&profile, &world.name("builtins:str")?)
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_busy_controls:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
            if world.is_true(&profile).await?
                && !(world
                    .is_true(
                        &world
                            .call(
                                &profile_matches_home,
                                "__call__",
                                Args::new([
                                    profile.clone(),
                                    call(
                                        world,
                                        "gateway.session_busy_controls:Path",
                                        Args::new([world
                                            .get(&connection, "authority.profile_id")
                                            .await?]),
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
                        "gateway.session_busy_controls:AuthorityRefusal",
                        Args::new([text("profile_mismatch")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        Ok(Val::None)
    })
}

/// `gateway.session_busy_controls:busy_config`
fn busy_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let ref_ = locals.take("ref");
        let params = locals.take("params");
        let write = locals.take("write");
        if world.is_true(&write).await?
            && (equal(
                world,
                &world.call(&params, "get", Args::new([text("key")])).await?,
                &text("model"),
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_busy_controls:AuthorityRefusal",
                    Args::new([text("use_session_mutation_model")]),
                )
                .await?,
            )
            .await);
        }
        let allowed = op(
            world,
            Op::Or,
            &set(
                world,
                vec![text("session_id"), text("profile"), text("key")],
            )
            .await?,
            &if world.is_true(&write).await? {
                set(world, vec![text("value")]).await?
            } else {
                call(world, "builtins:set", Args::default()).await?
            },
        )
        .await?;
        if (equal(
            world,
            &world.call(&params, "get", Args::new([text("key")])).await?,
            &text("verbose"),
        )
        .await?)
            && !(world
                .is_true(
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:set", Args::new([params.clone()])).await?,
                        &allowed,
                    )
                    .await?,
                )
                .await?)
            && world
                .is_true(&world.get(&ref_, "session_id").await?)
                .await?
        {
            return call(
                world,
                "gateway.session_busy_controls:verbose_config",
                Args::new([
                    connection.clone(),
                    ref_.clone(),
                    params.clone(),
                    write.clone(),
                ]),
            )
            .await;
        }
        if (equal(
            world,
            &world.call(&params, "get", Args::new([text("key")])).await?,
            &text("show_reasoning"),
        )
        .await?)
            && !(world
                .is_true(
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:set", Args::new([params.clone()])).await?,
                        &allowed,
                    )
                    .await?,
                )
                .await?)
            && world
                .is_true(&world.get(&ref_, "session_id").await?)
                .await?
        {
            return call(
                world,
                "gateway.session_busy_controls:show_reasoning_config",
                Args::new([
                    connection.clone(),
                    ref_.clone(),
                    params.clone(),
                    write.clone(),
                ]),
            )
            .await;
        }
        if (equal(
            world,
            &world.call(&params, "get", Args::new([text("key")])).await?,
            &text("service_tier"),
        )
        .await?)
            && world.is_true(&write).await?
            && !(world
                .is_true(
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:set", Args::new([params.clone()])).await?,
                        &allowed,
                    )
                    .await?,
                )
                .await?)
            && world
                .is_true(&world.get(&ref_, "session_id").await?)
                .await?
        {
            return call(
                world,
                "gateway.session_busy_controls:service_tier_config",
                Args::new([connection.clone(), ref_.clone(), params.clone()]),
            )
            .await;
        }
        if (equal(
            world,
            &world.call(&params, "get", Args::new([text("key")])).await?,
            &text("yolo"),
        )
        .await?)
            && !(world
                .is_true(
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:set", Args::new([params.clone()])).await?,
                        &allowed,
                    )
                    .await?,
                )
                .await?)
            && world
                .is_true(&world.get(&ref_, "session_id").await?)
                .await?
        {
            return world
                .wait(
                    call(
                        world,
                        "gateway.session_busy_controls:yolo_config",
                        Args::new([
                            connection.clone(),
                            ref_.clone(),
                            params.clone(),
                            write.clone(),
                        ]),
                    )
                    .await?,
                )
                .await;
        }
        if world
            .is_true(
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([params.clone()])).await?,
                    &allowed,
                )
                .await?,
            )
            .await?
            || !(world
                .is_true(&world.get(&ref_, "session_id").await?)
                .await?)
            || (!equal(
                world,
                &world.call(&params, "get", Args::new([text("key")])).await?,
                &text("busy"),
            )
            .await?)
            || (world.is_true(&write).await?
                && (!contains(
                    world,
                    &Val::tuple([text("interrupt"), text("steer"), text("queue")]),
                    &world
                        .call(&params, "get", Args::new([text("value")]))
                        .await?,
                )
                .await?))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_busy_controls:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "gateway.session_busy_controls:authorize",
            Args::new([
                connection.clone(),
                ref_.clone(),
                params.clone(),
                if world.is_true(&write).await? {
                    text("session:control")
                } else {
                    text("session:read")
                },
            ]),
        )
        .await?;
        let authority = world.get(&connection, "authority").await?;
        let live = item(
            world,
            &world.get(&authority, "sessions").await?,
            &world.get(&ref_, "session_id").await?,
        )
        .await?;
        if world.is_true(&write).await? {
            world
                .set(
                    &live,
                    "busy_input_mode",
                    item(world, &params, &text("value")).await?,
                )
                .await?;
        }
        let mut value = call(
            world,
            "builtins:getattr",
            Args::new([live.clone(), text("busy_input_mode"), Val::None]),
        )
        .await?;
        if value.is_none() {
            let policy_for_source = world
                .look_up("gateway.session_policy:policy_for_source")
                .await?;
            let policy = world
                .call(
                    &policy_for_source,
                    "__call__",
                    Args::new([
                        world.get(&authority, "runner").await?,
                        world.get(&live, "source").await?,
                    ]),
                )
                .await?;
            let fallback = if !policy.is_none()
                && (equal(
                    world,
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([policy.clone(), text("source"), Val::None]),
                    )
                    .await?,
                    &text("tui"),
                )
                .await?)
            {
                text("queue")
            } else {
                text("interrupt")
            };
            let display = if world.is_true(&policy).await? {
                {
                    let first_1 = world
                        .call(
                            &world.call(&policy, "config", Args::default()).await?,
                            "get",
                            Args::new([text("display")]),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                }
            } else {
                NewDict::default().done()
            };
            value = if world.is_true(&policy).await? {
                {
                    let first_2 = world
                        .call(&display, "get", Args::new([text("busy_input_mode")]))
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        fallback.clone()
                    }
                }
            } else {
                world
                    .call(
                        &world.get(&authority, "runner").await?,
                        "_effective_busy_input_mode",
                        Args::new([world.get(&live, "source").await?]),
                    )
                    .await?
            };
            if !contains(
                world,
                &Val::tuple([text("interrupt"), text("steer"), text("queue")]),
                &value,
            )
            .await?
            {
                value = fallback.clone();
            }
        }
        Ok({
            let new_3 = NewDict::default();
            new_3.put(text("key"), text("busy"));
            new_3.put(text("value"), value.clone());
            new_3.put(text("scope"), text("session"));
            new_3.done()
        })
    })
}

/// `gateway.session_busy_controls:verbose_config`
fn verbose_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let ref_ = locals.take("ref");
        let params = locals.take("params");
        let write = locals.take("write");
        let value = world
            .call(&params, "get", Args::new([text("value")]))
            .await?;
        if world.is_true(&write).await?
            && (!contains(
                world,
                &Val::tuple({
                    let mut all_1 = Vec::new();
                    all_1.extend(
                        world
                            .items(
                                &world
                                    .look_up("gateway.session_busy_controls:_VERBOSE_CYCLE")
                                    .await?,
                            )
                            .await?,
                    );
                    all_1.push(text("cycle"));
                    all_1
                }),
                &value,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_busy_controls:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "gateway.session_busy_controls:authorize",
            Args::new([
                connection.clone(),
                ref_.clone(),
                params.clone(),
                if world.is_true(&write).await? {
                    text("session:control")
                } else {
                    text("session:read")
                },
            ]),
        )
        .await?;
        let live = item(
            world,
            &world.get(&connection, "authority.sessions").await?,
            &world.get(&ref_, "session_id").await?,
        )
        .await?;
        let mut current = {
            let first_2 = call(
                world,
                "builtins:getattr",
                Args::new([live.clone(), text("tool_progress_mode"), Val::None]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                text("all")
            }
        };
        if world.is_true(&write).await? {
            let value_3 = if equal(world, &value, &text("cycle")).await? {
                item(
                    world,
                    &world
                        .look_up("gateway.session_busy_controls:_VERBOSE_CYCLE")
                        .await?,
                    &op(
                        world,
                        Op::Mod,
                        &op(
                            world,
                            Op::Add,
                            &world
                                .call(
                                    &world
                                        .look_up("gateway.session_busy_controls:_VERBOSE_CYCLE")
                                        .await?,
                                    "index",
                                    Args::new([current.clone()]),
                                )
                                .await?,
                            &Val::Int(1),
                        )
                        .await?,
                        &Val::Int(4),
                    )
                    .await?,
                )
                .await?
            } else {
                value.clone()
            };
            world
                .set(&live, "tool_progress_mode", value_3.clone())
                .await?;
            current = value_3.clone();
        }
        Ok({
            let new_4 = NewDict::default();
            new_4.put(text("key"), text("verbose"));
            new_4.put(text("value"), current.clone());
            new_4.put(text("scope"), text("session"));
            new_4.done()
        })
    })
}

/// `gateway.session_busy_controls:show_reasoning_config`
fn show_reasoning_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let ref_ = locals.take("ref");
        let params = locals.take("params");
        let write = locals.take("write");
        let value = world
            .call(&params, "get", Args::new([text("value")]))
            .await?;
        let word = world
            .call(
                &world
                    .call(
                        &call(world, "builtins:str", Args::new([value.clone()])).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if world.is_true(&write).await?
            && (!contains(
                world,
                &world
                    .look_up("gateway.session_busy_controls:_YOLO_WORDS")
                    .await?,
                &word,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_busy_controls:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "gateway.session_busy_controls:authorize",
            Args::new([
                connection.clone(),
                ref_.clone(),
                params.clone(),
                if world.is_true(&write).await? {
                    text("session:control")
                } else {
                    text("session:read")
                },
            ]),
        )
        .await?;
        let live = item(
            world,
            &world.get(&connection, "authority.sessions").await?,
            &world.get(&ref_, "session_id").await?,
        )
        .await?;
        if world.is_true(&write).await? {
            world
                .set(
                    &live,
                    "show_reasoning",
                    item(
                        world,
                        &world
                            .look_up("gateway.session_busy_controls:_YOLO_WORDS")
                            .await?,
                        &word,
                    )
                    .await?,
                )
                .await?;
        }
        let mut shown_ = call(
            world,
            "builtins:getattr",
            Args::new([live.clone(), text("show_reasoning"), Val::None]),
        )
        .await?;
        if shown_.is_none() {
            let launch_shows_reasoning = world
                .look_up("gateway.local_viewer_events:launch_shows_reasoning")
                .await?;
            let policy_for_source = world
                .look_up("gateway.session_policy:policy_for_source")
                .await?;
            shown_ = world
                .call(
                    &launch_shows_reasoning,
                    "__call__",
                    Args::new([
                        world
                            .call(
                                &policy_for_source,
                                "__call__",
                                Args::new([
                                    world.get(&connection, "authority.runner").await?,
                                    world.get(&live, "source").await?,
                                ]),
                            )
                            .await?,
                        world.get(&connection, "authority").await?,
                    ]),
                )
                .await?;
        }
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("key"), text("show_reasoning"));
            new_1.put(
                text("value"),
                if matches!(shown_.clone(), Val::Bool(true)) {
                    text("1")
                } else {
                    text("0")
                },
            );
            new_1.put(text("scope"), text("session"));
            new_1.done()
        })
    })
}

/// `gateway.session_busy_controls:service_tier_config`
fn service_tier_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let ref_ = locals.take("ref");
        let params = locals.take("params");
        let parse_exact_service_tier = world
            .look_up("agent.fast_mode:parse_exact_service_tier")
            .await?;
        let mut tier = Val::None;
        let mut done_1 = block(async {
            tier = if world
                .is_instance(
                    &world
                        .call(&params, "get", Args::new([text("value")]))
                        .await?,
                    &world.name("builtins:str")?,
                )
                .await?
            {
                world
                    .call(
                        &parse_exact_service_tier,
                        "__call__",
                        Args::new([world
                            .call(&params, "get", Args::new([text("value")]))
                            .await?]),
                    )
                    .await?
            } else {
                Val::None
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    tier = Val::None;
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
        if tier.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_busy_controls:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "gateway.session_busy_controls:authorize",
            Args::new([
                connection.clone(),
                ref_.clone(),
                params.clone(),
                text("session:control"),
            ]),
        )
        .await?;
        let live = item(
            world,
            &world.get(&connection, "authority.sessions").await?,
            &world.get(&ref_, "session_id").await?,
        )
        .await?;
        world
            .call(
                &world.get(&connection, "authority.runner").await?,
                "_set_session_service_tier_override",
                Args::new([world.get(&live, "route").await?, {
                    let first_3 = tier.clone();
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        Val::None
                    }
                }]),
            )
            .await?;
        let publish_local_session_info = world
            .look_up("gateway.session_local:publish_local_session_info")
            .await?;
        let service_tier_fast = world
            .look_up("gateway.session_local:service_tier_fast")
            .await?;
        world
            .call(
                &publish_local_session_info,
                "__call__",
                Args::new([world.get(&connection, "authority").await?, ref_.clone(), {
                    let new_4 = NewDict::default();
                    new_4.put(text("service_tier"), {
                        let first_5 = tier.clone();
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            text("")
                        }
                    });
                    new_4.put(
                        text("fast"),
                        world
                            .call(
                                &service_tier_fast,
                                "__call__",
                                Args::new([
                                    world.get(&connection, "authority").await?,
                                    ref_.clone(),
                                    {
                                        let first_6 = tier.clone();
                                        if world.is_true(&first_6).await? {
                                            first_6
                                        } else {
                                            text("")
                                        }
                                    },
                                ]),
                            )
                            .await?,
                    );
                    new_4.done()
                }]),
            )
            .await?;
        Ok({
            let new_7 = NewDict::default();
            new_7.put(text("key"), text("service_tier"));
            new_7.put(text("value"), {
                let first_8 = tier.clone();
                if world.is_true(&first_8).await? {
                    first_8
                } else {
                    text("normal")
                }
            });
            new_7.put(text("scope"), text("session"));
            new_7.done()
        })
    })
}

/// `gateway.session_busy_controls:yolo_config`
fn yolo_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let ref_ = locals.take("ref");
        let params = locals.take("params");
        let write = locals.take("write");
        let value = world
            .call(&params, "get", Args::new([text("value")]))
            .await?;
        if world.is_true(&write).await?
            && !value.is_none()
            && (!contains(
                world,
                &world
                    .look_up("gateway.session_busy_controls:_YOLO_WORDS")
                    .await?,
                &world
                    .call(
                        &world
                            .call(
                                &call(world, "builtins:str", Args::new([value.clone()])).await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_busy_controls:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "gateway.session_busy_controls:authorize",
            Args::new([
                connection.clone(),
                ref_.clone(),
                params.clone(),
                if world.is_true(&write).await? {
                    text("session:control")
                } else {
                    text("session:read")
                },
            ]),
        )
        .await?;
        let policy_for_source = world
            .look_up("gateway.session_policy:policy_for_source")
            .await?;
        let is_session_yolo_enabled = world
            .look_up("approval.gate:is_session_yolo_enabled")
            .await?;
        let restore_gateway_yolo = world.look_up("approval.yolo:restore_gateway_yolo").await?;
        let toggle_session_yolo = world.look_up("approval.yolo:toggle_session_yolo").await?;
        let live = Shared::of(
            item(
                world,
                &world.get(&connection, "authority.sessions").await?,
                &world.get(&ref_, "session_id").await?,
            )
            .await?,
        );
        let runner = world.get(&connection, "authority.runner").await?;
        let policy = world
            .call(
                &policy_for_source,
                "__call__",
                Args::new([runner.clone(), world.get(&live.get(), "source").await?]),
            )
            .await?;
        let store = Shared::of(
            call(
                world,
                "builtins:getattr",
                Args::new([runner.clone(), text("session_store"), Val::None]),
            )
            .await?,
        );
        let entry = if !store.get().is_none() {
            world
                .wait(
                    world
                        .call(
                            &world.get(&runner, "async_session_store").await?,
                            "lookup_by_session_key",
                            Args::new([world.get(&live.get(), "route").await?]),
                        )
                        .await?,
                )
                .await?
        } else {
            Val::None
        };
        world
            .call(
                &restore_gateway_yolo,
                "__call__",
                Args::new([
                    world.get(&live.get(), "route").await?,
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([entry.clone(), text("yolo"), Val::None]),
                    )
                    .await?,
                ])
                .with(
                    "launch",
                    call(
                        world,
                        "builtins:bool",
                        Args::new([{
                            let first_1 = Val::Bool(!policy.is_none());
                            if world.is_true(&first_1).await? {
                                world.get(&policy, "yolo").await?
                            } else {
                                first_1
                            }
                        }]),
                    )
                    .await?,
                ),
            )
            .await?;
        let persisted = Val::Bool(matches!(
            call(
                world,
                "builtins:getattr",
                Args::new([entry.clone(), text("yolo"), Val::Bool(false)])
            )
            .await?,
            Val::Bool(true)
        ));
        let mut enabled = {
            let first_2 = world
                .call(
                    &is_session_yolo_enabled,
                    "__call__",
                    Args::new([world.get(&live.get(), "route").await?]),
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                persisted.clone()
            }
        };
        if world.is_true(&write).await? {
            let persist = if !store.get().is_none() {
                world.closure(
                    "gateway.session_busy_controls:yolo_config.<locals>.<lambda>",
                    &[],
                    yolo_config_lambda,
                    vec![Param {
                        name: "on",
                        kind: "",
                        default: None,
                    }],
                    &[("live", &live), ("store", &store)],
                )
            } else {
                Val::None
            };
            enabled = world
                .wait(
                    call(
                        world,
                        "asyncio:to_thread",
                        Args::new([
                            toggle_session_yolo.clone(),
                            world.get(&live.get(), "route").await?,
                            if value.is_none() {
                                Val::None
                            } else {
                                item(
                                    world,
                                    &world
                                        .look_up("gateway.session_busy_controls:_YOLO_WORDS")
                                        .await?,
                                    &world
                                        .call(
                                            &world
                                                .call(
                                                    &call(
                                                        world,
                                                        "builtins:str",
                                                        Args::new([value.clone()]),
                                                    )
                                                    .await?,
                                                    "strip",
                                                    Args::default(),
                                                )
                                                .await?,
                                            "lower",
                                            Args::default(),
                                        )
                                        .await?,
                                )
                                .await?
                            },
                        ])
                        .with("persisted", persisted.clone())
                        .with("persist", persist.clone()),
                    )
                    .await?,
                )
                .await?;
        }
        Ok({
            let new_3 = NewDict::default();
            new_3.put(text("key"), text("yolo"));
            new_3.put(
                text("value"),
                if world.is_true(&enabled).await? {
                    text("1")
                } else {
                    text("0")
                },
            );
            new_3.put(text("scope"), text("session"));
            new_3.done()
        })
    })
}

/// `gateway.session_busy_controls:yolo_config.<locals>.<lambda>`
fn yolo_config_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let on = locals.take("on");
        let live = locals.shared("live");
        let store = locals.shared("store");
        Ok(world
            .call(
                &store.get(),
                "set_session_yolo",
                Args::new([world.get(&live.get(), "route").await?, on.clone()]),
            )
            .await?)
    })
}

/// `gateway.session_busy_controls:steer_media_text`
fn steer_media_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let paths = locals.take("paths");
        let mimes = locals.take("mimes");
        let gatewayinboundmixin = world
            .look_up("gateway.run_inbound:GatewayInboundMixin")
            .await?;
        let images = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:zip",
                    Args::new([paths.clone(), mimes.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let path = part_4;
                let mime = part_5;
                if !(world
                    .is_true(
                        &world
                            .call(&mime, "startswith", Args::new([text("image/")]))
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_1.push(path.clone());
            }
            all_1
        });
        let audio = list({
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(
                world,
                &call(
                    world,
                    "builtins:zip",
                    Args::new([paths.clone(), mimes.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                let path = part_9;
                let mime = part_10;
                if !(world
                    .is_true(
                        &world
                            .call(&mime, "startswith", Args::new([text("audio/")]))
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_6.push(path.clone());
            }
            all_6
        });
        let video = list({
            let mut all_11 = Vec::new();
            let mut each_12 = Each::of(
                world,
                &call(
                    world,
                    "builtins:zip",
                    Args::new([paths.clone(), mimes.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_13) = each_12.next(world).await? {
                let [part_14, part_15] = unpack(world, &thing_13).await?;
                let path = part_14;
                let mime = part_15;
                if !(world
                    .is_true(
                        &world
                            .call(&mime, "startswith", Args::new([text("video/")]))
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_11.push(path.clone());
            }
            all_11
        });
        let notes = world
            .call(
                &world
                    .call(
                        &gatewayinboundmixin,
                        "_prepend_inbound_media_file_notes",
                        Args::new([text(""), audio.clone(), video.clone()]),
                    )
                    .await?,
                "strip",
                Args::default(),
            )
            .await?;
        let image_notes = world.call(&text("\n\n"), "join", Args::new([list({ let mut all_16 = Vec::new();
let mut each_17 = Each::of(world, &images).await?;
while let Some(thing_18) = each_17.next(world).await? {
let path = thing_18;
all_16.push({ let mut shown_19 = String::new();
shown_19.push_str("[The user attached an image with this message. It is saved at: ");
shown_19 += &shown(world, &path, ' ', "").await?;
shown_19.push_str(". Its content is not inlined here: look at it yourself with vision_analyze using image_url: ");
shown_19 += &shown(world, &path, ' ', "").await?;
shown_19.push_str(" instead of asking the user to describe it.]");
Val::from(shown_19) });
}
all_16 })])).await?;
        world
            .call(
                &text("\n\n"),
                "join",
                Args::new([list({
                    let mut all_20 = Vec::new();
                    let mut each_21 = Each::of(
                        world,
                        &Val::tuple([
                            image_notes.clone(),
                            notes.clone(),
                            world.call(&text_, "strip", Args::default()).await?,
                        ]),
                    )
                    .await?;
                    while let Some(thing_22) = each_21.next(world).await? {
                        let part = thing_22;
                        if !world.is_true(&part).await? {
                            continue;
                        }
                        all_20.push(part.clone());
                    }
                    all_20
                })]),
            )
            .await
    })
}

/// `gateway.session_busy_controls:correct`
fn correct(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.shared("connection");
        let ref_ = locals.shared("ref");
        let params = locals.shared("params");
        let verb = locals.shared("verb");
        let interrupted_at = call(world, "time:time", Args::default()).await?;
        let attachments = world
            .call(&params.get(), "get", Args::new([text("attachments")]))
            .await?;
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
                            text("text"),
                            text("execution_generation"),
                            text("voice_aside"),
                            text("attachments"),
                        ],
                    )
                    .await?,
                )
                .await?,
            )
            .await?
            || !(world
                .is_instance(
                    &world
                        .call(&params.get(), "get", Args::new([text("text")]))
                        .await?,
                    &world.name("builtins:str")?,
                )
                .await?)
            || (!(world
                .is_true(
                    &world
                        .call(
                            &item(world, &params.get(), &text("text")).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
                && !world.is_true(&attachments).await?)
            || (!attachments.is_none() && (!equal(world, &verb.get(), &text("steer")).await?))
            || (!is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([world
                        .call(
                            &params.get(),
                            "get",
                            Args::new([text("execution_generation")]),
                        )
                        .await?]),
                )
                .await?,
                &world.name("builtins:int")?,
            ))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_busy_controls:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let parse_voice_aside = world
            .look_up("agent.voice_turn_route:parse_voice_aside")
            .await?;
        let voice = Shared::of(Val::None);
        let mut done_1 = block(async {
            voice.set(
                world
                    .call(
                        &parse_voice_aside,
                        "__call__",
                        Args::new([world
                            .call(&params.get(), "get", Args::new([text("voice_aside")]))
                            .await?]),
                    )
                    .await?,
            );
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "gateway.session_busy_controls:AuthorityRefusal",
                            Args::new([text("invalid_params")]),
                        )
                        .await?,
                        &Val::None,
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
        let spoken = Shared::of(if world.is_true(&voice.get()).await? {
            {
                let new_3 = NewDict::default();
                new_3.put(text("voice"), voice.get());
                new_3.done()
            }
        } else {
            NewDict::default().done()
        });
        call(
            world,
            "gateway.session_busy_controls:authorize",
            Args::new([
                connection.get(),
                ref_.get(),
                params.get(),
                text("session:control"),
            ]),
        )
        .await?;
        let voice_stop = call(
            world,
            "builtins:getattr",
            Args::new([connection.get(), text("_typed_voice_stop"), Val::None]),
        )
        .await?;
        if !voice_stop.is_none()
            && world
                .is_true(
                    &world
                        .wait(
                            world
                                .call(
                                    &voice_stop,
                                    "__call__",
                                    Args::new([ref_.get(), params.get()]),
                                )
                                .await?,
                        )
                        .await?,
                )
                .await?
        {
            return Ok({
                let new_4 = NewDict::default();
                new_4.put(text("voice_stopped"), Val::Bool(true));
                new_4.done()
            });
        }
        let authority = Shared::of(world.get(&connection.get(), "authority").await?);
        let generation =
            Shared::of(item(world, &params.get(), &text("execution_generation")).await?);
        let has_running_goal = world
            .look_up("gateway.session_control_actions:has_running_goal")
            .await?;
        let pause_interrupted_goal = world
            .look_up("gateway.session_control_actions:pause_interrupted_goal")
            .await?;
        let yield_goal = Shared::of({
            let first_6 = Val::Bool(equal(world, &verb.get(), &text("steer")).await?);
            if world.is_true(&first_6).await? {
                {
                    let first_5 = Val::Bool(!world.is_true(&voice.get()).await?);
                    if world.is_true(&first_5).await? {
                        world
                            .wait(
                                call(
                                    world,
                                    "asyncio:to_thread",
                                    Args::new([
                                        has_running_goal.clone(),
                                        authority.get(),
                                        ref_.get(),
                                    ]),
                                )
                                .await?,
                            )
                            .await?
                    } else {
                        first_5
                    }
                }
            } else {
                first_6
            }
        });
        let delivered_text = Shared::of(item(world, &params.get(), &text("text")).await?);
        if !attachments.is_none() {
            delivered_text.set(
                call(
                    world,
                    "gateway.session_busy_controls:steer_media_text",
                    Args::new([item(world, &params.get(), &text("text")).await?])
                        .all(
                            &world
                                .wait(
                                    call(
                                        world,
                                        "gateway.session_busy_controls:steer_attachments",
                                        Args::new([authority.get(), attachments.clone()]),
                                    )
                                    .await?,
                                )
                                .await?,
                            world,
                        )
                        .await?,
                )
                .await?,
            );
        }
        let apply = world.closure(
            "gateway.session_busy_controls:correct.<locals>.apply",
            &[],
            correct_apply,
            vec![],
            &[
                ("authority", &authority),
                ("connection", &connection),
                ("delivered_text", &delivered_text),
                ("generation", &generation),
                ("params", &params),
                ("ref", &ref_),
                ("spoken", &spoken),
                ("verb", &verb),
                ("voice", &voice),
                ("yield_goal", &yield_goal),
            ],
        );
        let result = world
            .wait(
                world
                    .call(
                        &authority.get(),
                        "with_running_generation_async",
                        Args::new([
                            world.get(&ref_.get(), "session_id").await?,
                            generation.get(),
                            apply.clone(),
                        ]),
                    )
                    .await?,
            )
            .await?;
        if (contains(
            world,
            &Val::tuple([text("queued"), text("redirected")]),
            &item(world, &result, &text("status")).await?,
        )
        .await?)
            && !world.is_true(&voice.get()).await?
        {
            world
                .wait(
                    world
                        .call(
                            &pause_interrupted_goal,
                            "__call__",
                            Args::new([authority.get(), ref_.get(), interrupted_at.clone()]),
                        )
                        .await?,
                )
                .await?;
        }
        Ok(result.clone())
    })
}

/// `gateway.session_busy_controls:correct.<locals>.apply`
fn correct_apply(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.shared("authority");
        let connection = locals.shared("connection");
        let delivered_text = locals.shared("delivered_text");
        let generation = locals.shared("generation");
        let params = locals.shared("params");
        let ref_ = locals.shared("ref");
        let spoken = locals.shared("spoken");
        let verb = locals.shared("verb");
        let voice = locals.shared("voice");
        let yield_goal = locals.shared("yield_goal");
        if contains(
            world,
            &call(
                world,
                "builtins:getattr",
                Args::new([
                    authority.get(),
                    text("_managed_workers"),
                    NewDict::default().done(),
                ]),
            )
            .await?,
            &world.get(&ref_.get(), "session_id").await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_busy_controls:AuthorityRefusal",
                    Args::new([text("unsupported_control")]),
                )
                .await?,
            )
            .await);
        }
        let client = if equal(world, &verb.get(), &text("steer")).await? {
            call(
                world,
                "builtins:getattr",
                Args::new([connection.get(), text("client"), Val::None]),
            )
            .await?
        } else {
            Val::None
        };
        let [part_2, part_3] = unpack(
            world,
            &world
                .call(
                    &authority.get(),
                    "steer_agent",
                    Args::new([
                        ref_.get(),
                        generation.get(),
                        if equal(world, &verb.get(), &text("steer")).await? {
                            delivered_text.get()
                        } else {
                            Val::None
                        },
                        voice.get(),
                    ])
                    .all_named(
                        &if !client.is_none() {
                            {
                                let new_1 = NewDict::default();
                                new_1.put(text("client"), client.clone());
                                new_1.done()
                            }
                        } else {
                            NewDict::default().done()
                        },
                        world,
                    )
                    .await?,
                )
                .await?,
        )
        .await?;
        let agent = part_2;
        let latched = part_3;
        if world.is_true(&latched).await? {
            call(
                world,
                "gateway.session_busy_controls:notify_person_joined",
                Args::new([authority.get(), ref_.get(), connection.get()]),
            )
            .await?;
            return Ok({
                let new_4 = NewDict::default();
                new_4.put(text("status"), text("queued"));
                new_4.put(
                    text("text"),
                    item(world, &params.get(), &text("text")).await?,
                );
                new_4.put(text("execution_generation"), generation.get());
                new_4.put(
                    text("authority_epoch"),
                    world.get(&authority.get(), "epoch").await?,
                );
                new_4.done()
            });
        }
        if agent.is_none() {
            return Ok({
                let new_5 = NewDict::default();
                new_5.put(text("status"), text("rejected"));
                new_5.put(
                    text("text"),
                    item(world, &params.get(), &text("text")).await?,
                );
                new_5.put(text("execution_generation"), generation.get());
                new_5.put(
                    text("authority_epoch"),
                    world.get(&authority.get(), "epoch").await?,
                );
                new_5.put(text("delivered"), Val::Bool(false));
                new_5.done()
            });
        }
        let method = call(
            world,
            "builtins:getattr",
            Args::new([agent.clone(), verb.get(), Val::None]),
        )
        .await?;
        if !(world
            .is_true(&call(world, "builtins:callable", Args::new([method.clone()])).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_busy_controls:AuthorityRefusal",
                    Args::new([text("execution_not_ready")]),
                )
                .await?,
            )
            .await);
        }
        let redirect = if world.is_true(&yield_goal.get()).await? {
            call(
                world,
                "builtins:getattr",
                Args::new([agent.clone(), text("redirect"), Val::None]),
            )
            .await?
        } else {
            Val::None
        };
        let accepted = {
            let first_6 = {
                let first_7 =
                    call(world, "builtins:callable", Args::new([redirect.clone()])).await?;
                if world.is_true(&first_7).await? {
                    world
                        .call(&redirect, "__call__", Args::new([delivered_text.get()]))
                        .await?
                } else {
                    first_7
                }
            };
            if world.is_true(&first_6).await? {
                first_6
            } else {
                world
                    .call(
                        &method,
                        "__call__",
                        Args::new([delivered_text.get()])
                            .all_named(&spoken.get(), world)
                            .await?,
                    )
                    .await?
            }
        };
        if world.is_true(&accepted).await? {
            call(
                world,
                "gateway.session_busy_controls:notify_person_joined",
                Args::new([authority.get(), ref_.get(), connection.get()]),
            )
            .await?;
        }
        Ok({
            let new_8 = NewDict::default();
            new_8.put(
                text("status"),
                if world.is_true(&accepted).await? {
                    item(
                        world,
                        &{
                            let new_9 = NewDict::default();
                            new_9.put(text("steer"), text("queued"));
                            new_9.put(text("redirect"), text("redirected"));
                            new_9.done()
                        },
                        &verb.get(),
                    )
                    .await?
                } else {
                    text("rejected")
                },
            );
            new_8.put(
                text("text"),
                item(world, &params.get(), &text("text")).await?,
            );
            new_8.put(text("execution_generation"), generation.get());
            new_8.put(
                text("authority_epoch"),
                world.get(&authority.get(), "epoch").await?,
            );
            new_8.done()
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("gateway.session_busy_controls:authorize", authorize),
    code!("gateway.session_busy_controls:busy_config", busy_config),
    code!(
        "gateway.session_busy_controls:verbose_config",
        verbose_config
    ),
    code!(
        "gateway.session_busy_controls:show_reasoning_config",
        show_reasoning_config
    ),
    code!(
        "gateway.session_busy_controls:service_tier_config",
        service_tier_config
    ),
    code!("gateway.session_busy_controls:yolo_config", yolo_config),
    code!(
        "gateway.session_busy_controls:steer_media_text",
        steer_media_text
    ),
    code!("gateway.session_busy_controls:correct", correct),
];
