//! `agent.shell_hooks.wire` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.shell_hooks.wire:_utc_now_iso`
fn utc_now_iso(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world
                    .call(
                        &world
                            .call(
                                &world.look_up("agent.shell_hooks.wire:datetime").await?,
                                "now",
                                Args::default()
                                    .with("tz", world.look_up("agent.shell_hooks.wire:UTC").await?),
                            )
                            .await?,
                        "isoformat",
                        Args::default(),
                    )
                    .await?,
                "replace",
                Args::new([text("+00:00"), text("Z")]),
            )
            .await
    })
}

/// `agent.shell_hooks.wire:_payload_fields`
fn payload_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kwargs = locals.take("kwargs");
        let mut cwd = Val::None;
        let mut done_1 = block(async {
            cwd = call(
                world,
                "builtins:str",
                Args::new([world
                    .call(
                        &world.look_up("agent.shell_hooks.wire:Path").await?,
                        "cwd",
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
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    cwd = text("");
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
        let get_active_profile_name = world
            .look_up("hermes_cli.profiles:get_active_profile_name")
            .await?;
        let owned_kanban_task = world
            .look_up("agent.delegation_context:owned_kanban_task")
            .await?;
        let extra = {
            let new_3 = NewDict::default();
            let mut each_4 =
                Each::of(world, &world.call(&kwargs, "items", Args::default()).await?).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let k = part_6;
                let v = part_7;
                if !(!contains(
                    world,
                    &world
                        .look_up("agent.shell_hooks.wire:_TOP_LEVEL_PAYLOAD_KEYS")
                        .await?,
                    &k,
                )
                .await?)
                {
                    continue;
                }
                new_3.put(k.clone(), v.clone());
            }
            new_3.done()
        };
        put_item(
            world,
            &extra,
            &text("kanban_task_id"),
            world
                .call(&owned_kanban_task, "__call__", Args::default())
                .await?,
        )
        .await?;
        Ok({
            let new_8 = NewDict::default();
            new_8.put(
                text("tool_name"),
                world
                    .call(&kwargs, "get", Args::new([text("tool_name")]))
                    .await?,
            );
            new_8.put(
                text("tool_input"),
                if world
                    .is_instance(
                        &world
                            .call(&kwargs, "get", Args::new([text("args")]))
                            .await?,
                        &world.name("builtins:dict")?,
                    )
                    .await?
                {
                    world
                        .call(&kwargs, "get", Args::new([text("args")]))
                        .await?
                } else {
                    Val::None
                },
            );
            new_8.put(text("session_id"), {
                let first_10 = world
                    .call(&kwargs, "get", Args::new([text("session_id")]))
                    .await?;
                if world.is_true(&first_10).await? {
                    first_10
                } else {
                    {
                        let first_9 = world
                            .call(&kwargs, "get", Args::new([text("parent_session_id")]))
                            .await?;
                        if world.is_true(&first_9).await? {
                            first_9
                        } else {
                            text("")
                        }
                    }
                }
            });
            new_8.put(text("cwd"), cwd.clone());
            new_8.put(
                text("profile"),
                world
                    .call(&get_active_profile_name, "__call__", Args::default())
                    .await?,
            );
            new_8.put(text("extra"), extra.clone());
            new_8.done()
        })
    })
}

/// `agent.shell_hooks.wire:_block_message`
fn block_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let primary = locals.take("primary");
        let secondary = locals.take("secondary");
        let raw = {
            let first_1 = primary.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                secondary.clone()
            }
        };
        Ok(
            if world
                .is_instance(&raw, &world.name("builtins:str")?)
                .await?
                && world.is_true(&raw).await?
            {
                raw.clone()
            } else {
                world
                    .look_up("agent.shell_hooks.wire:_DEFAULT_BLOCK_MESSAGE")
                    .await?
            },
        )
    })
}

/// `agent.shell_hooks.wire:_parse_pre_tool_call`
fn parse_pre_tool_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let mut verb = Val::None;
        let mut _unused = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("agent.shell_hooks.wire:_PRE_TOOL_DIALECTS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5, part_6] = unpack(world, &thing_2).await?;
            verb = part_3;
            let primary = part_4;
            let secondary = part_5;
            _unused = part_6;
            if equal(
                world,
                &world.call(&data, "get", Args::new([verb.clone()])).await?,
                &text("block"),
            )
            .await?
            {
                return Ok({
                    let new_7 = NewDict::default();
                    new_7.put(text("action"), text("block"));
                    new_7.put(
                        text("message"),
                        call(
                            world,
                            "agent.shell_hooks.wire:_block_message",
                            Args::new([
                                world
                                    .call(&data, "get", Args::new([primary.clone()]))
                                    .await?,
                                world
                                    .call(&data, "get", Args::new([secondary.clone()]))
                                    .await?,
                            ]),
                        )
                        .await?,
                    );
                    new_7.done()
                });
            }
        }
        let mut each_8 = Each::of(
            world,
            &world
                .look_up("agent.shell_hooks.wire:_PRE_TOOL_DIALECTS")
                .await?,
        )
        .await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let [part_10, part_11, part_12, part_13] = unpack(world, &thing_9).await?;
            verb = part_10;
            _unused = part_11;
            _unused = part_12;
            let payload = part_13;
            if (equal(
                world,
                &world.call(&data, "get", Args::new([verb.clone()])).await?,
                &text("modify"),
            )
            .await?)
                && world
                    .is_instance(
                        &world
                            .call(&data, "get", Args::new([payload.clone()]))
                            .await?,
                        &world.name("builtins:dict")?,
                    )
                    .await?
            {
                return Ok({
                    let new_14 = NewDict::default();
                    new_14.put(text("action"), text("modify"));
                    new_14.put(text("args"), item(world, &data, &payload).await?);
                    new_14.done()
                });
            }
        }
        if equal(
            world,
            &world
                .call(&data, "get", Args::new([text("action")]))
                .await?,
            &text("approve"),
        )
        .await?
        {
            let directive = {
                let new_15 = NewDict::default();
                new_15.put(text("action"), text("approve"));
                new_15.done()
            };
            let mut each_16 =
                Each::of(world, &Val::tuple([text("message"), text("rule_key")])).await?;
            while let Some(thing_17) = each_16.next(world).await? {
                let key = thing_17;
                let value = world.call(&data, "get", Args::new([key.clone()])).await?;
                if world
                    .is_instance(&value, &world.name("builtins:str")?)
                    .await?
                    && world
                        .is_true(&world.call(&value, "strip", Args::default()).await?)
                        .await?
                {
                    put_item(
                        world,
                        &directive,
                        &key,
                        world.call(&value, "strip", Args::default()).await?,
                    )
                    .await?;
                }
            }
            return Ok(directive.clone());
        }
        Ok(Val::None)
    })
}

/// `agent.shell_hooks.wire:_parse_pre_verify`
fn parse_pre_verify(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let action = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_2 = world
                                    .call(&data, "get", Args::new([text("action")]))
                                    .await?;
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    {
                                        let first_1 = world
                                            .call(&data, "get", Args::new([text("decision")]))
                                            .await?;
                                        if world.is_true(&first_1).await? {
                                            first_1
                                        } else {
                                            text("")
                                        }
                                    }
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
        let message = {
            let first_3 = world
                .call(&data, "get", Args::new([text("message")]))
                .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                world
                    .call(&data, "get", Args::new([text("reason")]))
                    .await?
            }
        };
        if (contains(
            world,
            &set(world, vec![text("continue"), text("block")]).await?,
            &action,
        )
        .await?)
            && world
                .is_instance(&message, &world.name("builtins:str")?)
                .await?
            && world
                .is_true(&world.call(&message, "strip", Args::default()).await?)
                .await?
        {
            return Ok({
                let new_4 = NewDict::default();
                new_4.put(text("action"), text("continue"));
                new_4.put(
                    text("message"),
                    world.call(&message, "strip", Args::default()).await?,
                );
                new_4.done()
            });
        }
        Ok(Val::None)
    })
}

/// `agent.shell_hooks.wire:_parse_context`
fn parse_context(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let context = world
            .call(&data, "get", Args::new([text("context")]))
            .await?;
        Ok(
            if world
                .is_instance(&context, &world.name("builtins:str")?)
                .await?
                && world
                    .is_true(&world.call(&context, "strip", Args::default()).await?)
                    .await?
            {
                {
                    let new_1 = NewDict::default();
                    new_1.put(text("context"), context.clone());
                    new_1.done()
                }
            } else {
                Val::None
            },
        )
    })
}

/// `agent.shell_hooks.wire:_parse_pre_llm_call`
fn parse_pre_llm_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("agent.shell_hooks.wire:_PRE_TOOL_DIALECTS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5, part_6] = unpack(world, &thing_2).await?;
            let verb = part_3;
            let primary = part_4;
            let secondary = part_5;
            let _unused = part_6;
            if equal(
                world,
                &world.call(&data, "get", Args::new([verb.clone()])).await?,
                &text("block"),
            )
            .await?
            {
                return Ok({
                    let new_7 = NewDict::default();
                    new_7.put(text("action"), text("block"));
                    new_7.put(
                        text("message"),
                        call(
                            world,
                            "agent.shell_hooks.wire:_block_message",
                            Args::new([
                                world
                                    .call(&data, "get", Args::new([primary.clone()]))
                                    .await?,
                                world
                                    .call(&data, "get", Args::new([secondary.clone()]))
                                    .await?,
                            ]),
                        )
                        .await?,
                    );
                    new_7.done()
                });
            }
        }
        call(
            world,
            "agent.shell_hooks.wire:_parse_context",
            Args::new([data.clone()]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.shell_hooks.wire:_utc_now_iso", utc_now_iso),
    code!("agent.shell_hooks.wire:_payload_fields", payload_fields),
    code!("agent.shell_hooks.wire:_block_message", block_message),
    code!(
        "agent.shell_hooks.wire:_parse_pre_tool_call",
        parse_pre_tool_call
    ),
    code!("agent.shell_hooks.wire:_parse_pre_verify", parse_pre_verify),
    code!("agent.shell_hooks.wire:_parse_context", parse_context),
    code!(
        "agent.shell_hooks.wire:_parse_pre_llm_call",
        parse_pre_llm_call
    ),
];
