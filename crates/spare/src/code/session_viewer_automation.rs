//! `gateway.session_viewer_automation` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_viewer_automation:_wire`
fn wire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if value.is_none()
            || world
                .is_instance(
                    &value,
                    &Val::tuple([
                        world.name("builtins:str")?,
                        world.name("builtins:int")?,
                        world.name("builtins:float")?,
                        world.name("builtins:bool")?,
                    ]),
                )
                .await?
        {
            return Ok(value.clone());
        }
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([value.clone(), text("to_json")]),
                )
                .await?,
            )
            .await?
        {
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(
                    text("__state__"),
                    world.call(&value, "to_json", Args::default()).await?,
                );
                new_1.done()
            });
        }
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([value.clone(), text("to_dict")]),
                )
                .await?,
            )
            .await?
        {
            return Ok({
                let new_2 = NewDict::default();
                new_2.put(
                    text("__gate__"),
                    world.call(&value, "to_dict", Args::default()).await?,
                );
                new_2.done()
            });
        }
        if world
            .is_true(
                &call(
                    world,
                    "dataclasses:is_dataclass",
                    Args::new([value.clone()]),
                )
                .await?,
            )
            .await?
            && !(world
                .is_instance(&value, &world.name("builtins:type")?)
                .await?)
        {
            return call(world, "dataclasses:asdict", Args::new([value.clone()])).await;
        }
        if world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?
        {
            return Ok({
                let new_3 = NewDict::default();
                let mut each_4 =
                    Each::of(world, &world.call(&value, "items", Args::default()).await?).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7] = unpack(world, &thing_5).await?;
                    let k = part_6;
                    let v = part_7;
                    new_3.put(
                        call(world, "builtins:str", Args::new([k.clone()])).await?,
                        call(
                            world,
                            "gateway.session_viewer_automation:_wire",
                            Args::new([v.clone()]),
                        )
                        .await?,
                    );
                }
                new_3.done()
            });
        }
        if world
            .is_instance(
                &value,
                &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
            )
            .await?
        {
            return Ok(list({
                let mut all_8 = Vec::new();
                let mut each_9 = Each::of(world, &value).await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let v = thing_10;
                    all_8.push(
                        call(
                            world,
                            "gateway.session_viewer_automation:_wire",
                            Args::new([v.clone()]),
                        )
                        .await?,
                    );
                }
                all_8
            }));
        }
        call(world, "builtins:str", Args::new([value.clone()])).await
    })
}

/// `gateway.session_viewer_automation:_special`
fn special(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mgr = locals.take("mgr");
        let kind = locals.take("kind");
        let target = locals.take("target");
        let call_ = locals.take("call");
        let args_ = locals.take("args");
        let mut kwargs = locals.take("kwargs");
        if (equal(world, &kind, &text("goal")).await?)
            && (equal(world, &call_, &text("command")).await?)
        {
            let dispatch_goal_command = world
                .look_up("hermes_cli.goal_command:dispatch_goal_command")
                .await?;
            let [part_1, part_2] = unpack(
                world,
                &item(
                    world,
                    &op(
                        world,
                        Op::Add,
                        &call(world, "builtins:list", Args::new([args_.clone()])).await?,
                        &list(vec![text(""), Val::None]),
                    )
                    .await?,
                    &slice(world, Val::None, Val::Int(2), Val::None).await?,
                )
                .await?,
            )
            .await?;
            let arg = part_1;
            let last_user = part_2;
            return world
                .call(
                    &dispatch_goal_command,
                    "__call__",
                    Args::new([
                        mgr.clone(),
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_3 = arg.clone();
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                    ])
                    .with(
                        "authorize_gate",
                        world.closure(
                            "gateway.session_viewer_automation:_special.<locals>.<lambda>",
                            &[],
                            special_lambda,
                            vec![],
                            &[],
                        ),
                    )
                    .with("last_user_message", last_user.clone()),
                )
                .await;
        }
        if (equal(world, &kind, &text("goal")).await?)
            && (equal(world, &call_, &text("evaluate_after_turn")).await?)
        {
            let mut reply = {
                let first_4 = world
                    .call(&kwargs, "get", Args::new([text("user_message")]))
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    text("")
                }
            };
            if world
                .is_true(&world.call(&mgr, "awaiting_user", Args::default()).await?)
                .await?
                && !(world
                    .is_true(
                        &world
                            .call(
                                &world.get(&mgr, "state").await?,
                                "accepts_reply_at",
                                Args::new([world
                                    .call(&kwargs, "get", Args::new([text("submitted_at")]))
                                    .await?]),
                            )
                            .await?,
                    )
                    .await?)
            {
                reply = text("");
            }
            let mut decision = Val::None;
            let scope_5 = world.call(&mgr, "unless_replaced", Args::default()).await?;
            enter(world, &scope_5).await?;
            let done_6 = block(async {
                decision = world
                    .call(
                        &mgr,
                        "evaluate_after_turn",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_7 = item(
                                    world,
                                    &{
                                        let first_8 = args_.clone();
                                        if world.is_true(&first_8).await? {
                                            first_8
                                        } else {
                                            list(vec![text("")])
                                        }
                                    },
                                    &Val::Int(0),
                                )
                                .await?;
                                if world.is_true(&first_7).await? {
                                    first_7
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?])
                        .with(
                            "user_initiated",
                            Val::Bool(matches!(
                                world
                                    .call(&kwargs, "get", Args::new([text("user_initiated")]))
                                    .await?,
                                Val::Bool(true)
                            )),
                        )
                        .with("user_message", reply.clone())
                        .with("verify_at", {
                            let first_9 = world
                                .call(&kwargs, "get", Args::new([text("verify_at")]))
                                .await?;
                            if world.is_true(&first_9).await? {
                                first_9
                            } else {
                                Val::Float(0.0)
                            }
                        })
                        .with(
                            "count_reply_misses",
                            call(
                                world,
                                "builtins:bool",
                                Args::new([world
                                    .call(
                                        &kwargs,
                                        "get",
                                        Args::new([text("count_reply_misses"), Val::Bool(true)]),
                                    )
                                    .await?]),
                            )
                            .await?,
                        ),
                    )
                    .await?;
                if world.is_true(&world.get(&mgr, "superseded").await?).await? {
                    decision = {
                        let first_10 = world
                            .call(&mgr, "continue_after_edit", Args::new([decision.clone()]))
                            .await?;
                        if world.is_true(&first_10).await? {
                            first_10
                        } else {
                            decision.clone()
                        }
                    };
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_5, done_6).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if world.is_true(&world.get(&mgr, "superseded").await?).await? {
                world.call(&mgr, "refresh", Args::default()).await?;
                return Ok({
                    let new_11 = NewDict::default();
                    new_11.put(text("should_continue"), Val::Bool(false));
                    new_11.put(text("message"), text(""));
                    new_11.put(text("verdict"), text("superseded"));
                    new_11.done()
                });
            }
            return Ok(decision.clone());
        }
        if (equal(world, &kind, &text("goal")).await?)
            && (equal(world, &call_, &text("set")).await?)
            && world
                .is_instance(
                    &world
                        .call(&kwargs, "get", Args::new([text("contract")]))
                        .await?,
                    &world.name("builtins:dict")?,
                )
                .await?
        {
            let goalcontract = world.look_up("hermes_cli.goals:GoalContract").await?;
            kwargs = {
                let new_12 = NewDict::default();
                new_12.all(&kwargs, world).await?;
                new_12.put(
                    text("contract"),
                    world
                        .call(
                            &goalcontract,
                            "from_dict",
                            Args::new([item(world, &kwargs, &text("contract")).await?]),
                        )
                        .await?,
                );
                new_12.done()
            };
            return world
                .call(
                    &mgr,
                    "set",
                    Args::default()
                        .all(&args_, world)
                        .await?
                        .all_named(&kwargs, world)
                        .await?,
                )
                .await;
        }
        if (equal(world, &kind, &text("loop")).await?)
            && (equal(world, &call_, &text("goal_blocks_tick")).await?)
        {
            let goal_blocks_loop_tick = world
                .look_up("hermes_cli.loops:goal_blocks_loop_tick")
                .await?;
            return world
                .call(
                    &goal_blocks_loop_tick,
                    "__call__",
                    Args::new([target.clone()]),
                )
                .await;
        }
        if equal(world, &call_, &text("state")).await? {
            return Ok(Val::None);
        }
        world
            .look_up("gateway.session_viewer_automation:_NOT_SPECIAL")
            .await
    })
}

/// `gateway.session_viewer_automation:_special.<locals>.<lambda>`
fn special_lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `gateway.session_viewer_automation:invoke`
fn invoke(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runner = locals.take("runner");
        let kind = locals.take("kind");
        let target = locals.take("target");
        let call_ = locals.take("call");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let mgr = call(
            world,
            "gateway.session_viewer_automation:_manager",
            Args::new([runner.clone(), kind.clone(), target.clone()]),
        )
        .await?;
        let mut out = Val::None;
        let mut done_1 = block(async {
            let mut value = call(
                world,
                "gateway.session_viewer_automation:_special",
                Args::new([
                    mgr.clone(),
                    kind.clone(),
                    target.clone(),
                    call_.clone(),
                    args_.clone(),
                    kwargs.clone(),
                ]),
            )
            .await?;
            if is_same(
                &value,
                &world
                    .look_up("gateway.session_viewer_automation:_NOT_SPECIAL")
                    .await?,
            ) {
                value = world
                    .call(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([mgr.clone(), call_.clone()]),
                        )
                        .await?,
                        "__call__",
                        Args::default()
                            .all(&args_, world)
                            .await?
                            .all_named(&kwargs, world)
                            .await?,
                    )
                    .await?;
            }
            out = {
                let new_2 = NewDict::default();
                new_2.put(
                    text("value"),
                    call(
                        world,
                        "gateway.session_viewer_automation:_wire",
                        Args::new([value.clone()]),
                    )
                    .await?,
                );
                new_2.done()
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &world
                    .look_up("gateway.session_viewer_automation:_ERRORS")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_3.clone());
                done_1 = block(async {
                    out = {
                        let new_4 = NewDict::default();
                        new_4.put(text("error"), {
                            let new_5 = NewDict::default();
                            new_5.put(
                                text("type"),
                                call(
                                    world,
                                    "gateway.session_viewer_automation:error_type_name",
                                    Args::new([exc.clone()]),
                                )
                                .await?,
                            );
                            new_5.put(
                                text("message"),
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            );
                            new_5.done()
                        });
                        new_4.done()
                    };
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
        let state = world.get(&mgr, "state").await?;
        put_item(
            world,
            &out,
            &text("state"),
            if !state.is_none() {
                world.call(&state, "to_json", Args::default()).await?
            } else {
                Val::None
            },
        )
        .await?;
        Ok(out.clone())
    })
}

/// `gateway.session_viewer_automation:_parse`
fn parse(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let params = locals.take("params");
        if world
            .is_true(
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([params.clone()])).await?,
                    &world
                        .look_up("gateway.session_viewer_automation:_FIELDS")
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
                    "gateway.session_viewer_automation:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&params, "get", Args::new([text("kind")]))
                    .await?,
                world
                    .call(&params, "get", Args::new([text("call")]))
                    .await?,
            ]),
        )
        .await?;
        let kind = part_1;
        let call_ = part_2;
        let [part_5, part_6] = unpack(
            world,
            &Val::tuple([
                {
                    let first_3 = world
                        .call(&params, "get", Args::new([text("args")]))
                        .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        list(vec![])
                    }
                },
                {
                    let first_4 = world
                        .call(&params, "get", Args::new([text("kwargs")]))
                        .await?;
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        NewDict::default().done()
                    }
                },
            ]),
        )
        .await?;
        let args_ = part_5;
        let kwargs = part_6;
        if (!contains(
            world,
            &world
                .look_up("gateway.session_viewer_automation:_CALLS")
                .await?,
            &kind,
        )
        .await?)
            || (!contains(
                world,
                &item(
                    world,
                    &world
                        .look_up("gateway.session_viewer_automation:_CALLS")
                        .await?,
                    &kind,
                )
                .await?,
                &call_,
            )
            .await?)
            || !(world
                .is_instance(&args_, &world.name("builtins:list")?)
                .await?)
            || !(world
                .is_instance(&kwargs, &world.name("builtins:dict")?)
                .await?)
            || !({
                let mut found_7 = true;
                let mut each_9 = Each::of(world, &kwargs).await?;
                'search_8: while let Some(thing_10) = each_9.next(world).await? {
                    let k = thing_10;
                    if !(world.is_instance(&k, &world.name("builtins:str")?).await?
                        && !(world
                            .is_true(&world.call(&k, "startswith", Args::new([text("_")])).await?)
                            .await?))
                    {
                        found_7 = false;
                        break 'search_8;
                    }
                }
                found_7
            })
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_viewer_automation:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::tuple([
            kind.clone(),
            call_.clone(),
            args_.clone(),
            kwargs.clone(),
        ]))
    })
}

pub(super) static NAMES: Names = &[
    code!("gateway.session_viewer_automation:_wire", wire),
    code!("gateway.session_viewer_automation:_special", special),
    code!("gateway.session_viewer_automation:invoke", invoke),
    code!("gateway.session_viewer_automation:_parse", parse),
];
