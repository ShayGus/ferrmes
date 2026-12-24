//! `session_rules.automation` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.automation:goal_round_key`
fn goal_round_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state = locals.take("state");
        let hashlib = world.look_up("hashlib").await?;
        let mut key = Val::None;
        if world
            .is_true(&{
                key = call(
                    world,
                    "builtins:getattr",
                    Args::new([state.clone(), text("edited_round_key"), text("")]),
                )
                .await?;
                key.clone()
            })
            .await?
        {
            return Ok(key.clone());
        }
        let ident = list(vec![
            call(
                world,
                "builtins:getattr",
                Args::new([state.clone(), text("created_at"), Val::None]),
            )
            .await?,
            call(
                world,
                "builtins:getattr",
                Args::new([state.clone(), text("goal"), Val::None]),
            )
            .await?,
            call(
                world,
                "builtins:getattr",
                Args::new([state.clone(), text("round"), Val::None]),
            )
            .await?,
        ]);
        item(
            world,
            &world
                .call(
                    &world
                        .call(
                            &hashlib,
                            "sha256",
                            Args::new([world
                                .call(
                                    &call(
                                        world,
                                        "json:dumps",
                                        Args::new([ident.clone()])
                                            .with("default", world.name("builtins:str")?),
                                    )
                                    .await?,
                                    "encode",
                                    Args::default(),
                                )
                                .await?]),
                        )
                        .await?,
                    "hexdigest",
                    Args::default(),
                )
                .await?,
            &slice(world, Val::None, Val::Int(16), Val::None).await?,
        )
        .await
    })
}

/// `session_rules.automation:GoalContract.is_empty`
fn goal_contract_is_empty(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::Bool(
            !({
                let mut found_1 = false;
                let mut each_3 = Each::of(
                    world,
                    &world
                        .look_up("session_rules.automation:_CONTRACT_FIELDS")
                        .await?,
                )
                .await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let f = thing_4;
                    if (world
                        .is_true(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([this.clone(), f.clone()]),
                                    )
                                    .await?,
                                    "strip",
                                    Args::default(),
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
            }),
        ))
    })
}

/// `session_rules.automation:GoalContract.to_dict`
fn goal_contract_to_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .look_up("session_rules.automation:_CONTRACT_FIELDS")
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let f = thing_3;
                new_1.put(
                    f.clone(),
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([this.clone(), f.clone()]),
                    )
                    .await?,
                );
            }
            new_1.done()
        })
    })
}

/// `session_rules.automation:GoalContract.from_dict`
fn goal_contract_from_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let data = locals.take("data");
        if !(world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?)
        {
            return world.call(&cls, "__call__", Args::default()).await;
        }
        world
            .call(
                &cls,
                "__call__",
                Args::default()
                    .all_named(
                        &{
                            let new_1 = NewDict::default();
                            let mut each_2 = Each::of(
                                world,
                                &world
                                    .look_up("session_rules.automation:_CONTRACT_FIELDS")
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_3) = each_2.next(world).await? {
                                let f = thing_3;
                                new_1.put(
                                    f.clone(),
                                    world
                                        .call(
                                            &call(
                                                world,
                                                "builtins:str",
                                                Args::new([{
                                                    let first_4 = world
                                                        .call(&data, "get", Args::new([f.clone()]))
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
                                );
                            }
                            new_1.done()
                        },
                        world,
                    )
                    .await?,
            )
            .await
    })
}

/// `session_rules.automation:GoalGate.to_dict`
fn goal_gate_to_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "session_rules.automation:asdict",
            Args::new([this.clone()]),
        )
        .await
    })
}

/// `session_rules.automation:GoalGate.from_dict`
fn goal_gate_from_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let data = locals.take("data");
        if !(world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?)
        {
            return world
                .call(&cls, "__call__", Args::default().with("command", text("")))
                .await;
        }
        let frozen = world
            .call(&data, "get", Args::new([text("frozen")]))
            .await?;
        world
            .call(
                &cls,
                "__call__",
                Args::default()
                    .with(
                        "frozen",
                        if world
                            .is_instance(&frozen, &world.name("builtins:dict")?)
                            .await?
                        {
                            {
                                let new_1 = NewDict::default();
                                let mut each_2 = Each::of(
                                    world,
                                    &world.call(&frozen, "items", Args::default()).await?,
                                )
                                .await?;
                                while let Some(thing_3) = each_2.next(world).await? {
                                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                                    let k = part_4;
                                    let v = part_5;
                                    new_1.put(
                                        call(world, "builtins:str", Args::new([k.clone()])).await?,
                                        call(world, "builtins:str", Args::new([v.clone()])).await?,
                                    );
                                }
                                new_1.done()
                            }
                        } else {
                            NewDict::default().done()
                        },
                    )
                    .with(
                        "command",
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_6 = world
                                    .call(&data, "get", Args::new([text("command")]))
                                    .await?;
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                    )
                    .with(
                        "timeout_seconds",
                        call(
                            world,
                            "builtins:int",
                            Args::new([{
                                let first_7 = world
                                    .call(&data, "get", Args::new([text("timeout_seconds")]))
                                    .await?;
                                if world.is_true(&first_7).await? {
                                    first_7
                                } else {
                                    world
                                        .look_up(
                                            "session_rules.automation:DEFAULT_GATE_TIMEOUT_SECONDS",
                                        )
                                        .await?
                                }
                            }]),
                        )
                        .await?,
                    )
                    .with(
                        "max_retries",
                        call(
                            world,
                            "builtins:int",
                            Args::new([{
                                let first_8 = world
                                    .call(&data, "get", Args::new([text("max_retries")]))
                                    .await?;
                                if world.is_true(&first_8).await? {
                                    first_8
                                } else {
                                    world
                                        .look_up(
                                            "session_rules.automation:DEFAULT_GATE_MAX_RETRIES",
                                        )
                                        .await?
                                }
                            }]),
                        )
                        .await?,
                    )
                    .with(
                        "attempts",
                        call(
                            world,
                            "builtins:int",
                            Args::new([{
                                let first_9 = world
                                    .call(&data, "get", Args::new([text("attempts")]))
                                    .await?;
                                if world.is_true(&first_9).await? {
                                    first_9
                                } else {
                                    Val::Int(0)
                                }
                            }]),
                        )
                        .await?,
                    )
                    .with(
                        "last_exit_code",
                        if !world
                            .call(&data, "get", Args::new([text("last_exit_code")]))
                            .await?
                            .is_none()
                        {
                            call(
                                world,
                                "builtins:int",
                                Args::new([item(world, &data, &text("last_exit_code")).await?]),
                            )
                            .await?
                        } else {
                            Val::None
                        },
                    )
                    .with(
                        "last_output_tail",
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_10 = world
                                    .call(&data, "get", Args::new([text("last_output_tail")]))
                                    .await?;
                                if world.is_true(&first_10).await? {
                                    first_10
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                    ),
            )
            .await
    })
}

/// `session_rules.automation:GoalState.to_json`
fn goal_state_to_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "json:dumps",
            Args::new([call(
                world,
                "session_rules.automation:asdict",
                Args::new([this.clone()]),
            )
            .await?])
            .with("ensure_ascii", Val::Bool(false)),
        )
        .await
    })
}

/// `session_rules.automation:GoalState.from_json`
fn goal_state_from_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let raw = locals.take("raw");
        let data = call(world, "json:loads", Args::new([raw.clone()])).await?;
        let raw_subgoals = {
            let first_1 = world
                .call(&data, "get", Args::new([text("subgoals")]))
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                list(vec![])
            }
        };
        let ints = {
            let new_2 = NewDict::default();
            let mut each_3 = Each::of(
                world,
                &Val::tuple([
                    text("turns_used"),
                    text("consecutive_parse_failures"),
                    text("consecutive_transport_failures"),
                    text("waiting_on_delegations"),
                ]),
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let k = thing_4;
                new_2.put(
                    k.clone(),
                    call(
                        world,
                        "builtins:int",
                        Args::new([{
                            let first_5 = world.call(&data, "get", Args::new([k.clone()])).await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                Val::Int(0)
                            }
                        }]),
                    )
                    .await?,
                );
            }
            new_2.done()
        };
        let floats = {
            let new_6 = NewDict::default();
            let mut each_7 = Each::of(
                world,
                &Val::tuple([
                    text("created_at"),
                    text("last_turn_at"),
                    text("waiting_until"),
                    text("waiting_since"),
                ]),
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let k = thing_8;
                new_6.put(
                    k.clone(),
                    call(
                        world,
                        "builtins:float",
                        Args::new([{
                            let first_9 = world.call(&data, "get", Args::new([k.clone()])).await?;
                            if world.is_true(&first_9).await? {
                                first_9
                            } else {
                                Val::Float(0.0)
                            }
                        }]),
                    )
                    .await?,
                );
            }
            new_6.done()
        };
        world
            .call(
                &cls,
                "__call__",
                Args::default()
                    .with(
                        "goal",
                        world
                            .call(&data, "get", Args::new([text("goal"), text("")]))
                            .await?,
                    )
                    .with(
                        "round",
                        call(
                            world,
                            "builtins:int",
                            Args::new([{
                                let first_10 =
                                    world.call(&data, "get", Args::new([text("round")])).await?;
                                if world.is_true(&first_10).await? {
                                    first_10
                                } else {
                                    Val::Int(0)
                                }
                            }]),
                        )
                        .await?,
                    )
                    .with(
                        "resumed_at",
                        call(
                            world,
                            "builtins:float",
                            Args::new([{
                                let first_11 = world
                                    .call(&data, "get", Args::new([text("resumed_at")]))
                                    .await?;
                                if world.is_true(&first_11).await? {
                                    first_11
                                } else {
                                    Val::Int(0)
                                }
                            }]),
                        )
                        .await?,
                    )
                    .with(
                        "edited_round_key",
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_12 = world
                                    .call(&data, "get", Args::new([text("edited_round_key")]))
                                    .await?;
                                if world.is_true(&first_12).await? {
                                    first_12
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                    )
                    .with(
                        "status",
                        world
                            .call(&data, "get", Args::new([text("status"), text("active")]))
                            .await?,
                    )
                    .with(
                        "max_turns",
                        call(
                            world,
                            "builtins:int",
                            Args::new([{
                                let first_13 = world
                                    .call(&data, "get", Args::new([text("max_turns")]))
                                    .await?;
                                if world.is_true(&first_13).await? {
                                    first_13
                                } else {
                                    world
                                        .look_up("session_rules.automation:DEFAULT_MAX_TURNS")
                                        .await?
                                }
                            }]),
                        )
                        .await?,
                    )
                    .with(
                        "last_verdict",
                        world
                            .call(&data, "get", Args::new([text("last_verdict")]))
                            .await?,
                    )
                    .with(
                        "last_reason",
                        world
                            .call(&data, "get", Args::new([text("last_reason")]))
                            .await?,
                    )
                    .with(
                        "paused_reason",
                        world
                            .call(&data, "get", Args::new([text("paused_reason")]))
                            .await?,
                    )
                    .with(
                        "subgoals",
                        if world
                            .is_instance(&raw_subgoals, &world.name("builtins:list")?)
                            .await?
                        {
                            list({
                                let mut all_14 = Vec::new();
                                let mut each_15 = Each::of(world, &raw_subgoals).await?;
                                while let Some(thing_16) = each_15.next(world).await? {
                                    let s = thing_16;
                                    if !(world
                                        .is_true(
                                            &world
                                                .call(
                                                    &call(
                                                        world,
                                                        "builtins:str",
                                                        Args::new([s.clone()]),
                                                    )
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
                                    all_14.push(
                                        world
                                            .call(
                                                &call(
                                                    world,
                                                    "builtins:str",
                                                    Args::new([s.clone()]),
                                                )
                                                .await?,
                                                "strip",
                                                Args::default(),
                                            )
                                            .await?,
                                    );
                                }
                                all_14
                            })
                        } else {
                            list(vec![])
                        },
                    )
                    .with(
                        "waiting_on_pid",
                        if world
                            .is_true(
                                &world
                                    .call(&data, "get", Args::new([text("waiting_on_pid")]))
                                    .await?,
                            )
                            .await?
                        {
                            call(
                                world,
                                "builtins:int",
                                Args::new([item(world, &data, &text("waiting_on_pid")).await?]),
                            )
                            .await?
                        } else {
                            Val::None
                        },
                    )
                    .with(
                        "waiting_on_session",
                        if world
                            .is_true(
                                &world
                                    .call(&data, "get", Args::new([text("waiting_on_session")]))
                                    .await?,
                            )
                            .await?
                        {
                            call(
                                world,
                                "builtins:str",
                                Args::new([item(world, &data, &text("waiting_on_session")).await?]),
                            )
                            .await?
                        } else {
                            Val::None
                        },
                    )
                    .with(
                        "waiting_reason",
                        world
                            .call(&data, "get", Args::new([text("waiting_reason")]))
                            .await?,
                    )
                    .with(
                        "contract",
                        world
                            .call(
                                &world
                                    .look_up("session_rules.automation:GoalContract")
                                    .await?,
                                "from_dict",
                                Args::new([world
                                    .call(&data, "get", Args::new([text("contract")]))
                                    .await?]),
                            )
                            .await?,
                    )
                    .with(
                        "gates",
                        list({
                            let mut all_17 = Vec::new();
                            let mut each_18 = Each::of(world, &{
                                let first_20 =
                                    world.call(&data, "get", Args::new([text("gates")])).await?;
                                if world.is_true(&first_20).await? {
                                    first_20
                                } else {
                                    list(vec![])
                                }
                            })
                            .await?;
                            while let Some(thing_19) = each_18.next(world).await? {
                                let g = thing_19;
                                if !(world.is_instance(&g, &world.name("builtins:dict")?).await?
                                    && world
                                        .is_true(
                                            &world
                                                .call(
                                                    &call(
                                                        world,
                                                        "builtins:str",
                                                        Args::new([{
                                                            let first_21 = world
                                                                .call(
                                                                    &g,
                                                                    "get",
                                                                    Args::new([text("command")]),
                                                                )
                                                                .await?;
                                                            if world.is_true(&first_21).await? {
                                                                first_21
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
                                        )
                                        .await?)
                                {
                                    continue;
                                }
                                all_17.push(
                                    world
                                        .call(
                                            &world
                                                .look_up("session_rules.automation:GoalGate")
                                                .await?,
                                            "from_dict",
                                            Args::new([g.clone()]),
                                        )
                                        .await?,
                                );
                            }
                            all_17
                        }),
                    )
                    .all_named(&ints, world)
                    .await?
                    .all_named(&floats, world)
                    .await?,
            )
            .await
    })
}

/// `session_rules.automation:HeartbeatState.to_json`
fn heartbeat_state_to_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "json:dumps",
            Args::new([call(
                world,
                "session_rules.automation:asdict",
                Args::new([this.clone()]),
            )
            .await?])
            .with("ensure_ascii", Val::Bool(false)),
        )
        .await
    })
}

/// `session_rules.automation:HeartbeatState.from_json`
fn heartbeat_state_from_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let raw = locals.take("raw");
        let data = call(world, "json:loads", Args::new([raw.clone()])).await?;
        world
            .call(
                &cls,
                "__call__",
                Args::default()
                    .all_named(
                        &{
                            let new_1 = NewDict::default();
                            let mut each_2 = Each::of(
                                world,
                                &world
                                    .call(
                                        &world
                                            .look_up("session_rules.automation:_STATE_FIELDS")
                                            .await?,
                                        "items",
                                        Args::default(),
                                    )
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_3) = each_2.next(world).await? {
                                let [part_4, part_5] = unpack(world, &thing_3).await?;
                                let name = part_4;
                                let [part_6, part_7] = unpack(world, &part_5).await?;
                                let coerce = part_6;
                                let default = part_7;
                                new_1.put(
                                    name.clone(),
                                    world
                                        .call(
                                            &coerce,
                                            "__call__",
                                            Args::new([{
                                                let first_8 = world
                                                    .call(&data, "get", Args::new([name.clone()]))
                                                    .await?;
                                                if world.is_true(&first_8).await? {
                                                    first_8
                                                } else {
                                                    default.clone()
                                                }
                                            }]),
                                        )
                                        .await?,
                                );
                            }
                            new_1.done()
                        },
                        world,
                    )
                    .await?,
            )
            .await
    })
}

/// `session_rules.automation:LoopState.to_json`
fn loop_state_to_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "json:dumps",
            Args::new([call(
                world,
                "session_rules.automation:asdict",
                Args::new([this.clone()]),
            )
            .await?])
            .with("ensure_ascii", Val::Bool(false)),
        )
        .await
    })
}

/// `session_rules.automation:LoopState.from_json`
fn loop_state_from_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let raw = locals.take("raw");
        let data = call(world, "json:loads", Args::new([raw.clone()])).await?;
        let route = world.call(&data, "get", Args::new([text("route")])).await?;
        let kwargs = {
            let new_1 = NewDict::default();
            new_1.put(
                text("prompt"),
                world
                    .call(&data, "get", Args::new([text("prompt"), text("")]))
                    .await?,
            );
            new_1.put(
                text("status"),
                world
                    .call(&data, "get", Args::new([text("status"), text("active")]))
                    .await?,
            );
            new_1.put(
                text("mode"),
                world
                    .call(&data, "get", Args::new([text("mode"), text("interval")]))
                    .await?,
            );
            new_1.put(
                text("paused_reason"),
                world
                    .call(&data, "get", Args::new([text("paused_reason")]))
                    .await?,
            );
            new_1.put(
                text("last_stop_reason"),
                world
                    .call(&data, "get", Args::new([text("last_stop_reason")]))
                    .await?,
            );
            new_1.put(
                text("route"),
                if world
                    .is_instance(&route, &world.name("builtins:dict")?)
                    .await?
                {
                    route.clone()
                } else {
                    NewDict::default().done()
                },
            );
            new_1.done()
        };
        let casts = {
            let new_2 = NewDict::default();
            new_2.put(text("str"), world.name("builtins:str")?);
            new_2.put(text("int"), world.name("builtins:int")?);
            new_2.put(text("float"), world.name("builtins:float")?);
            new_2.put(text("bool"), world.name("builtins:bool")?);
            new_2.done()
        };
        let mut each_3 = Each::of(
            world,
            &call(
                world,
                "session_rules.automation:fields",
                Args::new([cls.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let f = thing_4;
            if !contains(world, &kwargs, &world.get(&f, "name").await?).await? {
                let new_6 = world
                    .call(
                        &item(world, &casts, &world.get(&f, "type").await?).await?,
                        "__call__",
                        Args::new([{
                            let first_5 = world
                                .call(
                                    &data,
                                    "get",
                                    Args::new([
                                        world.get(&f, "name").await?,
                                        world.get(&f, "default").await?,
                                    ]),
                                )
                                .await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                world
                                    .call(
                                        &item(world, &casts, &world.get(&f, "type").await?).await?,
                                        "__call__",
                                        Args::default(),
                                    )
                                    .await?
                            }
                        }]),
                    )
                    .await?;
                put_item(world, &kwargs, &world.get(&f, "name").await?, new_6).await?;
            }
        }
        world
            .call(
                &cls,
                "__call__",
                Args::default().all_named(&kwargs, world).await?,
            )
            .await
    })
}

/// `session_rules.automation:automation_descriptor`
fn automation_descriptor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        if !(world
            .is_instance(
                &payload,
                &world.look_up("session_rules.automation:Mapping").await?,
            )
            .await?)
        {
            return Ok(NewDict::default().done());
        }
        let native = world
            .call(&payload, "get", Args::new([text("native_text_v1")]))
            .await?;
        Ok({
            let first_2 = world
                .call(&payload, "get", Args::new([text("local_automation_v1")]))
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = if world
                        .is_instance(
                            &native,
                            &world.look_up("session_rules.automation:Mapping").await?,
                        )
                        .await?
                    {
                        world
                            .call(&native, "get", Args::new([text("automation")]))
                            .await?
                    } else {
                        Val::None
                    };
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                }
            }
        })
    })
}

/// `session_rules.automation:process_completion_identity`
fn process_completion_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let process_id = locals.take("process_id");
        let started_at = locals.take("started_at");
        if world.is_true(&process_id).await? && !started_at.is_none() {
            return Ok(Val::tuple([
                text("completion"),
                process_id.clone(),
                started_at.clone(),
            ]));
        }
        Ok(Val::None)
    })
}

/// `session_rules.automation:encode_completion_identity`
fn encode_completion_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let identity = locals.take("identity");
        call(
            world,
            "json:dumps",
            Args::new([identity.clone()]).with("separators", Val::tuple([text(","), text(":")])),
        )
        .await
    })
}

/// `session_rules.automation:admits_identity`
fn admits_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let identity = locals.take("identity");
        let descriptor = call(
            world,
            "session_rules.automation:automation_descriptor",
            Args::new([payload.clone()]),
        )
        .await?;
        if !(world
            .is_instance(
                &descriptor,
                &world.look_up("session_rules.automation:Mapping").await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if !contains(world, &descriptor, &text("identities")).await? {
            return Ok(Val::Bool(
                equal(
                    world,
                    &world
                        .call(&descriptor, "get", Args::new([text("identity")]))
                        .await?,
                    &identity,
                )
                .await?,
            ));
        }
        let identities = item(world, &descriptor, &text("identities")).await?;
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&identities, &world.name("builtins:list")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(contains(world, &identities, &identity).await?)
            } else {
                first_1
            }
        })
    })
}

/// `session_rules.automation:folded_payload`
fn folded_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        put_item(
            world,
            &payload,
            &text("text"),
            world
                .look_up("session_rules.automation:FOLDED_COMPLETION_TEXT")
                .await?,
        )
        .await?;
        world
            .call(
                &call(
                    world,
                    "session_rules.automation:automation_descriptor",
                    Args::new([payload.clone()]),
                )
                .await?,
                "pop",
                Args::new([text("identities"), Val::None]),
            )
            .await?;
        Ok(payload.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("session_rules.automation:goal_round_key", goal_round_key),
    code!(
        "session_rules.automation:GoalContract.is_empty",
        goal_contract_is_empty
    ),
    code!(
        "session_rules.automation:GoalContract.to_dict",
        goal_contract_to_dict
    ),
    code!(
        "session_rules.automation:GoalContract.from_dict",
        goal_contract_from_dict
    ),
    code!(
        "session_rules.automation:GoalGate.to_dict",
        goal_gate_to_dict
    ),
    code!(
        "session_rules.automation:GoalGate.from_dict",
        goal_gate_from_dict
    ),
    code!(
        "session_rules.automation:GoalState.to_json",
        goal_state_to_json
    ),
    code!(
        "session_rules.automation:GoalState.from_json",
        goal_state_from_json
    ),
    code!(
        "session_rules.automation:HeartbeatState.to_json",
        heartbeat_state_to_json
    ),
    code!(
        "session_rules.automation:HeartbeatState.from_json",
        heartbeat_state_from_json
    ),
    code!(
        "session_rules.automation:LoopState.to_json",
        loop_state_to_json
    ),
    code!(
        "session_rules.automation:LoopState.from_json",
        loop_state_from_json
    ),
    code!(
        "session_rules.automation:automation_descriptor",
        automation_descriptor
    ),
    code!(
        "session_rules.automation:process_completion_identity",
        process_completion_identity
    ),
    code!(
        "session_rules.automation:encode_completion_identity",
        encode_completion_identity
    ),
    code!("session_rules.automation:admits_identity", admits_identity),
    code!("session_rules.automation:folded_payload", folded_payload),
];
