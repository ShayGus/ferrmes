//! `agent.message_metadata` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.message_metadata:_set_display_metadata_key`
fn set_display_metadata_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let key = locals.take("key");
        let value = locals.take("value");
        let metadata = world
            .call(&message, "get", Args::new([text("display_metadata")]))
            .await?;
        put_item(world, &message, &text("display_metadata"), {
            let new_1 = NewDict::default();
            new_1
                .all(
                    &if world
                        .is_instance(&metadata, &world.name("builtins:dict")?)
                        .await?
                    {
                        metadata.clone()
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_1.put(key.clone(), value.clone());
            new_1.done()
        })
        .await?;
        Ok(Val::None)
    })
}

/// `agent.message_metadata:data_use_requirement`
fn data_use_requirement(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &{
                    let first_4 = messages.clone();
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        Val::tuple([])
                    }
                })
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let m = thing_3;
                    if !(world
                        .is_instance(&m, &world.look_up("agent.message_metadata:Mapping").await?)
                        .await?)
                    {
                        continue;
                    }
                    let mut each_5 = Each::of(world, &{
                        let first_7 = world
                            .call(
                                &m,
                                "get",
                                Args::new([world
                                    .look_up("agent.message_metadata:DATA_USE")
                                    .await?]),
                            )
                            .await?;
                        if world.is_true(&first_7).await? {
                            first_7
                        } else {
                            Val::tuple([])
                        }
                    })
                    .await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let r = thing_6;
                        all_1.push(r.clone());
                    }
                }
                all_1
            })]),
        )
        .await
    })
}

/// `agent.message_metadata:without_data_use`
fn without_data_use(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        if !({
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &{
                let first_5 = messages.clone();
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    Val::tuple([])
                }
            })
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let m = thing_4;
                if (world
                    .is_instance(&m, &world.look_up("agent.message_metadata:Mapping").await?)
                    .await?
                    && (contains(
                        world,
                        &m,
                        &world.look_up("agent.message_metadata:DATA_USE").await?,
                    )
                    .await?))
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }) {
            return Ok(messages.clone());
        }
        Ok(list({
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(world, &messages).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let m = thing_8;
                all_6.push(
                    if world
                        .is_instance(&m, &world.look_up("agent.message_metadata:Mapping").await?)
                        .await?
                        && (contains(
                            world,
                            &m,
                            &world.look_up("agent.message_metadata:DATA_USE").await?,
                        )
                        .await?)
                    {
                        {
                            let new_9 = NewDict::default();
                            let mut each_10 =
                                Each::of(world, &world.call(&m, "items", Args::default()).await?)
                                    .await?;
                            while let Some(thing_11) = each_10.next(world).await? {
                                let [part_12, part_13] = unpack(world, &thing_11).await?;
                                let k = part_12;
                                let v = part_13;
                                if !(!equal(
                                    world,
                                    &k,
                                    &world.look_up("agent.message_metadata:DATA_USE").await?,
                                )
                                .await?)
                                {
                                    continue;
                                }
                                new_9.put(k.clone(), v.clone());
                            }
                            new_9.done()
                        }
                    } else {
                        m.clone()
                    },
                );
            }
            all_6
        }))
    })
}

/// `agent.message_metadata:stamp_data_use`
fn stamp_data_use(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let requires = locals.take("requires");
        if !world.is_true(&requires).await? {
            return Ok(Val::None);
        }
        let new_1 = call(world, "builtins:list", Args::new([requires.clone()])).await?;
        put_item(
            world,
            &message,
            &world.look_up("agent.message_metadata:DATA_USE").await?,
            new_1,
        )
        .await?;
        call(
            world,
            "agent.message_metadata:_set_display_metadata_key",
            Args::new([
                message.clone(),
                world.look_up("agent.message_metadata:DATA_USE").await?,
                call(world, "builtins:list", Args::new([requires.clone()])).await?,
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `agent.message_metadata:stamp_typed_ask`
fn stamp_typed_ask(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let text_ = locals.take("text");
        call(
            world,
            "agent.message_metadata:_set_display_metadata_key",
            Args::new([
                message.clone(),
                world.look_up("agent.message_metadata:TYPED_ASK").await?,
                text_.clone(),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `agent.message_metadata:typed_ask_text`
fn typed_ask_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        call(
            world,
            "agent.message_metadata:_display_metadata_str",
            Args::new([
                message.clone(),
                world.look_up("agent.message_metadata:TYPED_ASK").await?,
            ]),
        )
        .await
    })
}

/// `agent.message_metadata:without_withheld_prompts`
fn without_withheld_prompts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        if !(world
            .is_instance(&messages, &world.name("builtins:list")?)
            .await?)
            || !({
                let mut found_1 = false;
                let mut each_3 = Each::of(world, &messages).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let m = thing_4;
                    if (!call(
                        world,
                        "agent.message_metadata:withheld_prompt_text",
                        Args::new([m.clone()]),
                    )
                    .await?
                    .is_none())
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            })
        {
            return Ok(messages.clone());
        }
        Ok(list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &messages).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let m = thing_7;
                all_5.push(
                    if !call(
                        world,
                        "agent.message_metadata:withheld_prompt_text",
                        Args::new([m.clone()]),
                    )
                    .await?
                    .is_none()
                    {
                        {
                            let new_8 = NewDict::default();
                            new_8.all(&m, world).await?;
                            new_8.put(text("display_metadata"), {
                                let new_9 = NewDict::default();
                                let mut each_10 = Each::of(
                                    world,
                                    &world
                                        .call(
                                            &item(world, &m, &text("display_metadata")).await?,
                                            "items",
                                            Args::default(),
                                        )
                                        .await?,
                                )
                                .await?;
                                while let Some(thing_11) = each_10.next(world).await? {
                                    let [part_12, part_13] = unpack(world, &thing_11).await?;
                                    let k = part_12;
                                    let v = part_13;
                                    if !(!equal(
                                        world,
                                        &k,
                                        &world
                                            .look_up("agent.message_metadata:WITHHELD_PROMPT")
                                            .await?,
                                    )
                                    .await?)
                                    {
                                        continue;
                                    }
                                    new_9.put(k.clone(), v.clone());
                                }
                                new_9.done()
                            });
                            new_8.done()
                        }
                    } else {
                        m.clone()
                    },
                );
            }
            all_5
        }))
    })
}

/// `agent.message_metadata:lift_data_use`
fn lift_data_use(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let metadata = world
            .call(&message, "get", Args::new([text("display_metadata")]))
            .await?;
        if world
            .is_instance(&metadata, &world.name("builtins:dict")?)
            .await?
            && world
                .is_true(
                    &world
                        .call(
                            &metadata,
                            "get",
                            Args::new([world.look_up("agent.message_metadata:DATA_USE").await?]),
                        )
                        .await?,
                )
                .await?
        {
            let new_1 = call(
                world,
                "builtins:list",
                Args::new([item(
                    world,
                    &metadata,
                    &world.look_up("agent.message_metadata:DATA_USE").await?,
                )
                .await?]),
            )
            .await?;
            put_item(
                world,
                &message,
                &world.look_up("agent.message_metadata:DATA_USE").await?,
                new_1,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.message_metadata:stamp_reasoning_tokens`
fn stamp_reasoning_tokens(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let tokens = locals.take("tokens");
        if world
            .is_instance(&tokens, &world.name("builtins:int")?)
            .await?
            && !(world
                .is_instance(&tokens, &world.name("builtins:bool")?)
                .await?)
            && (ordered(world, &tokens, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
        {
            call(
                world,
                "agent.message_metadata:_set_display_metadata_key",
                Args::new([
                    message.clone(),
                    world
                        .look_up("agent.message_metadata:REPLAYED_REASONING_TOKENS")
                        .await?,
                    tokens.clone(),
                ]),
            )
            .await?;
            return Ok(Val::None);
        }
        let metadata = world
            .call(&message, "get", Args::new([text("display_metadata")]))
            .await?;
        if world
            .is_instance(&metadata, &world.name("builtins:dict")?)
            .await?
            && (contains(
                world,
                &metadata,
                &world
                    .look_up("agent.message_metadata:REPLAYED_REASONING_TOKENS")
                    .await?,
            )
            .await?)
        {
            put_item(world, &message, &text("display_metadata"), {
                let new_1 = NewDict::default();
                let mut each_2 = Each::of(
                    world,
                    &world.call(&metadata, "items", Args::default()).await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let k = part_4;
                    let v = part_5;
                    if !(!equal(
                        world,
                        &k,
                        &world
                            .look_up("agent.message_metadata:REPLAYED_REASONING_TOKENS")
                            .await?,
                    )
                    .await?)
                    {
                        continue;
                    }
                    new_1.put(k.clone(), v.clone());
                }
                new_1.done()
            })
            .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.message_metadata:stamped_reasoning_tokens`
fn stamped_reasoning_tokens(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        if !(world
            .is_instance(
                &message,
                &world.look_up("agent.message_metadata:Mapping").await?,
            )
            .await?)
        {
            return Ok(Val::Int(0));
        }
        let mut value = world
            .call(
                &message,
                "get",
                Args::new([world
                    .look_up("agent.message_metadata:REQUEST_REASONING_TOKENS")
                    .await?]),
            )
            .await?;
        if value.is_none() {
            let metadata = world
                .call(&message, "get", Args::new([text("display_metadata")]))
                .await?;
            value = if world
                .is_instance(
                    &metadata,
                    &world.look_up("agent.message_metadata:Mapping").await?,
                )
                .await?
            {
                world
                    .call(
                        &metadata,
                        "get",
                        Args::new([world
                            .look_up("agent.message_metadata:REPLAYED_REASONING_TOKENS")
                            .await?]),
                    )
                    .await?
            } else {
                Val::None
            };
        }
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:int")?)
                .await?
                && !(world
                    .is_instance(&value, &world.name("builtins:bool")?)
                    .await?)
                && (ordered(world, &value, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            {
                value.clone()
            } else {
                Val::Int(0)
            },
        )
    })
}

/// `agent.message_metadata:drop_request_reasoning_tokens`
fn drop_request_reasoning_tokens(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        let mut each_1 = Each::of(
            world,
            &if world
                .is_instance(&messages, &world.name("builtins:list")?)
                .await?
            {
                messages.clone()
            } else {
                Val::tuple([])
            },
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let message = thing_2;
            if world
                .is_instance(&message, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(
                        &message,
                        "pop",
                        Args::new([
                            world
                                .look_up("agent.message_metadata:REQUEST_REASONING_TOKENS")
                                .await?,
                            Val::None,
                        ]),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `agent.message_metadata:unpriced_replay_fields`
fn unpriced_replay_fields(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let declared_carrier_keys = world
            .look_up("agent.reasoning_carriers:declared_carrier_keys")
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(&declared_carrier_keys, "__call__", Args::default())
                .await?,
        )
        .await?;
        let opaque = part_1;
        let text_ = part_2;
        world
            .call(
                &world
                    .look_up("agent.message_metadata:_UNPRICED_CORE_FIELDS")
                    .await?,
                "union",
                Args::new([opaque.clone(), text_.clone()]),
            )
            .await
    })
}

/// `agent.message_metadata:without_persistence_fields`
fn without_persistence_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("agent.message_metadata:PERSISTENCE_ONLY_MESSAGE_FIELDS")
                            .await?,
                        "isdisjoint",
                        Args::new([msg.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(msg.clone());
        }
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 =
                Each::of(world, &world.call(&msg, "items", Args::default()).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let k = part_4;
                let v = part_5;
                if !(!contains(
                    world,
                    &world
                        .look_up("agent.message_metadata:PERSISTENCE_ONLY_MESSAGE_FIELDS")
                        .await?,
                    &k,
                )
                .await?)
                {
                    continue;
                }
                new_1.put(k.clone(), v.clone());
            }
            new_1.done()
        })
    })
}

/// `agent.message_metadata:mark_inflight_restatement`
fn mark_inflight_restatement(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        call(
            world,
            "agent.message_metadata:_set_display_metadata_key",
            Args::new([
                msg.clone(),
                world
                    .look_up("agent.message_metadata:INFLIGHT_TASK_RESTATEMENT")
                    .await?,
                Val::Bool(true),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `agent.message_metadata:mark_unread_excerpt`
fn mark_unread_excerpt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        call(
            world,
            "agent.message_metadata:_set_display_metadata_key",
            Args::new([
                msg.clone(),
                world
                    .look_up("agent.message_metadata:UNREAD_EXCERPT")
                    .await?,
                Val::Bool(true),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `agent.message_metadata:is_unread_excerpt`
fn is_unread_excerpt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let metadata = world
            .call(&msg, "get", Args::new([text("display_metadata")]))
            .await?;
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(
                        &metadata,
                        &world.look_up("agent.message_metadata:Mapping").await?,
                    )
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(matches!(
                    world
                        .call(
                            &metadata,
                            "get",
                            Args::new([world
                                .look_up("agent.message_metadata:UNREAD_EXCERPT")
                                .await?])
                        )
                        .await?,
                    Val::Bool(true)
                ))
            } else {
                first_1
            }
        })
    })
}

/// `agent.message_metadata:scaffolding_replay_fields`
fn scaffolding_replay_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let metadata = world
            .call(&msg, "get", Args::new([text("display_metadata")]))
            .await?;
        let fields = if world
            .is_true(
                &world
                    .call(&msg, "get", Args::new([text("_compressed_summary")]))
                    .await?,
            )
            .await?
        {
            {
                let new_1 = NewDict::default();
                new_1.put(text("_compressed_summary"), Val::Bool(true));
                new_1.done()
            }
        } else {
            NewDict::default().done()
        };
        if world
            .is_instance(&metadata, &world.name("builtins:dict")?)
            .await?
            && world
                .is_true(
                    &world
                        .call(
                            &metadata,
                            "get",
                            Args::new([world
                                .look_up("agent.message_metadata:INFLIGHT_TASK_RESTATEMENT")
                                .await?]),
                        )
                        .await?,
                )
                .await?
        {
            put_item(world, &fields, &text("display_metadata"), {
                let new_2 = NewDict::default();
                new_2.put(
                    world
                        .look_up("agent.message_metadata:INFLIGHT_TASK_RESTATEMENT")
                        .await?,
                    Val::Bool(true),
                );
                new_2.done()
            })
            .await?;
        }
        Ok(fields.clone())
    })
}

/// `agent.message_metadata:typed_ask_fields`
fn typed_ask_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let typed = call(
            world,
            "agent.message_metadata:typed_ask_text",
            Args::new([msg.clone()]),
        )
        .await?;
        Ok(if typed.is_none() {
            Val::None
        } else {
            {
                let new_1 = NewDict::default();
                new_1.put(
                    world.look_up("agent.message_metadata:TYPED_ASK").await?,
                    typed.clone(),
                );
                new_1.done()
            }
        })
    })
}

/// `agent.message_metadata:replay_metadata_fields`
fn replay_metadata_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let fields = call(
            world,
            "agent.message_metadata:scaffolding_replay_fields",
            Args::new([msg.clone()]),
        )
        .await?;
        let mut typed = Val::None;
        if !{
            typed = call(
                world,
                "agent.message_metadata:typed_ask_text",
                Args::new([msg.clone()]),
            )
            .await?;
            typed.clone()
        }
        .is_none()
        {
            put_item(world, &fields, &text("display_metadata"), {
                let new_1 = NewDict::default();
                new_1
                    .all(
                        &world
                            .call(
                                &fields,
                                "get",
                                Args::new([text("display_metadata"), NewDict::default().done()]),
                            )
                            .await?,
                        world,
                    )
                    .await?;
                new_1.put(
                    world.look_up("agent.message_metadata:TYPED_ASK").await?,
                    typed.clone(),
                );
                new_1.done()
            })
            .await?;
        }
        Ok(fields.clone())
    })
}

/// `agent.message_metadata:is_compaction_scaffolding`
fn is_compaction_scaffolding(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        call(
            world,
            "builtins:bool",
            Args::new([call(
                world,
                "agent.message_metadata:scaffolding_replay_fields",
                Args::new([msg.clone()]),
            )
            .await?]),
        )
        .await
    })
}

/// `agent.message_metadata:copy_identity_fields`
fn copy_identity_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let src = locals.take("src");
        let dst = locals.take("dst");
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("agent.message_metadata:_IDENTITY_FIELD_TYPES")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let key = part_3;
            let kind = part_4;
            let value = world.call(&src, "get", Args::new([key.clone()])).await?;
            if world.is_instance(&value, &kind).await? && world.is_true(&value).await? {
                put_item(
                    world,
                    &dst,
                    &key,
                    world
                        .call(&kind, "__call__", Args::new([value.clone()]))
                        .await?,
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `agent.message_metadata:message_identity`
fn message_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let with_tool_uids = locals.take("with_tool_uids");
        call(
            world,
            "agent.message_metadata:stamp_message_uid",
            Args::new([msg.clone()]),
        )
        .await?;
        let identity = NewDict::default().done();
        call(
            world,
            "agent.message_metadata:copy_identity_fields",
            Args::new([msg.clone(), identity.clone()]),
        )
        .await?;
        if !world.is_true(&with_tool_uids).await? {
            world
                .call(
                    &identity,
                    "pop",
                    Args::new([
                        world
                            .look_up("agent.message_metadata:TOOL_CALL_UIDS")
                            .await?,
                        Val::None,
                    ]),
                )
                .await?;
            world
                .call(
                    &identity,
                    "pop",
                    Args::new([
                        world
                            .look_up("agent.message_metadata:TOOL_CALL_UID")
                            .await?,
                        Val::None,
                    ]),
                )
                .await?;
        }
        Ok(identity.clone())
    })
}

/// `agent.message_metadata:tool_call_uid_from_history`
fn tool_call_uid_from_history(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        let tool_index = locals.take("tool_index");
        let owners = locals.take("owners");
        let tool_call_id = world
            .call(
                &item(world, &messages, &tool_index).await?,
                "get",
                Args::new([text("tool_call_id")]),
            )
            .await?;
        if !(world
            .is_instance(&tool_call_id, &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&tool_call_id).await?
        {
            return Ok(Val::None);
        }
        let tool_result_id_variants = world
            .look_up("session_rules.turns:tool_result_id_variants")
            .await?;
        let result_variants = call(
            world,
            "builtins:set",
            Args::new([world
                .call(
                    &tool_result_id_variants,
                    "__call__",
                    Args::new([tool_call_id.clone()]),
                )
                .await?]),
        )
        .await?;
        let mut entry = Val::None;
        let mut index = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    op(world, Op::Sub, &tool_index, &Val::Int(1)).await?,
                    Val::Int(-1),
                    Val::Int(-1),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let prior_index = thing_2;
            let prior = item(world, &messages, &prior_index).await?;
            if !(world
                .is_instance(&prior, &world.name("builtins:dict")?)
                .await?)
            {
                continue;
            }
            if equal(
                world,
                &world.call(&prior, "get", Args::new([text("role")])).await?,
                &text("user"),
            )
            .await?
            {
                return Ok(Val::None);
            }
            if !equal(
                world,
                &world.call(&prior, "get", Args::new([text("role")])).await?,
                &text("assistant"),
            )
            .await?
            {
                continue;
            }
            if {
                entry = world
                    .call(
                        &owners,
                        "get",
                        Args::new([call(world, "builtins:id", Args::new([prior.clone()])).await?]),
                    )
                    .await?;
                entry.clone()
            }
            .is_none()
            {
                index = NewDict::default().done();
                let value_3 = Val::tuple([
                    call(
                        world,
                        "agent.message_metadata:index_tool_call_uids",
                        Args::new([index.clone(), prior.clone()]),
                    )
                    .await?,
                    index.clone(),
                ]);
                entry = value_3.clone();
                let new_4 = value_3.clone();
                put_item(
                    world,
                    &owners,
                    &call(world, "builtins:id", Args::new([prior.clone()])).await?,
                    new_4,
                )
                .await?;
            }
            let [part_5, part_6] = unpack(world, &entry).await?;
            let named = part_5;
            index = part_6;
            if world
                .is_true(
                    &world
                        .call(&result_variants, "isdisjoint", Args::new([named.clone()]))
                        .await?,
                )
                .await?
            {
                continue;
            }
            return call(
                world,
                "agent.message_metadata:resolve_tool_call_uid",
                Args::new([index.clone(), tool_call_id.clone()]),
            )
            .await;
        }
        Ok(Val::None)
    })
}

/// `agent.message_metadata:stamp_message_timestamp`
fn stamp_message_timestamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let timestamp = locals.take("timestamp");
        if world
            .call(&message, "get", Args::new([text("timestamp")]))
            .await?
            .is_none()
        {
            put_item(
                world,
                &message,
                &text("timestamp"),
                if timestamp.is_none() {
                    call(world, "agent.message_metadata:wall_time", Args::default()).await?
                } else {
                    timestamp.clone()
                },
            )
            .await?;
        }
        Ok(message.clone())
    })
}

/// `agent.message_metadata:append_message`
fn append_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        let message = locals.take("message");
        let timestamp = locals.take("timestamp");
        world
            .call(
                &messages,
                "append",
                Args::new([call(
                    world,
                    "agent.message_metadata:tag_turn_row",
                    Args::new([call(
                        world,
                        "agent.message_metadata:stamp_message_timestamp",
                        Args::new([message.clone()]).with("timestamp", timestamp.clone()),
                    )
                    .await?]),
                )
                .await?]),
            )
            .await?;
        Ok(message.clone())
    })
}

/// `agent.message_metadata:begin_turn_token`
fn begin_turn_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let mint_uid = world.look_up("session_rules.turns:mint_uid").await?;
        let value_1 = world.call(&mint_uid, "__call__", Args::default()).await?;
        world
            .set(&agent, "_current_turn_token", value_1.clone())
            .await?;
        let token = value_1.clone();
        world
            .call(
                &world
                    .look_up("agent.message_metadata:_CURRENT_TURN_TOKEN")
                    .await?,
                "set",
                Args::new([token.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `agent.message_metadata:turn_token_scope`
fn turn_token_scope(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let outer = world
            .call(
                &world
                    .look_up("agent.message_metadata:_CURRENT_TURN_TOKEN")
                    .await?,
                "set",
                Args::new([world
                    .call(
                        &world
                            .look_up("agent.message_metadata:_CURRENT_TURN_TOKEN")
                            .await?,
                        "get",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            world
                .call(
                    &world
                        .look_up("agent.message_metadata:_CURRENT_TURN_TOKEN")
                        .await?,
                    "reset",
                    Args::new([outer.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_2 {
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

/// `agent.message_metadata:current_turn_token`
fn current_turn_token(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world
                    .look_up("agent.message_metadata:_CURRENT_TURN_TOKEN")
                    .await?,
                "get",
                Args::default(),
            )
            .await
    })
}

/// `agent.message_metadata:tag_turn_row`
fn tag_turn_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let mut token = locals.take("token");
        if world
            .is_true(&{
                token = {
                    let first_1 = token.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world
                            .call(
                                &world
                                    .look_up("agent.message_metadata:_CURRENT_TURN_TOKEN")
                                    .await?,
                                "get",
                                Args::default(),
                            )
                            .await?
                    }
                };
                token.clone()
            })
            .await?
            && world
                .is_instance(
                    &message,
                    &world
                        .look_up("agent.message_metadata:MutableMapping")
                        .await?,
                )
                .await?
        {
            world
                .call(
                    &message,
                    "setdefault",
                    Args::new([
                        world.look_up("agent.message_metadata:TURN_TOKEN").await?,
                        token.clone(),
                    ]),
                )
                .await?;
        }
        Ok(message.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.message_metadata:_set_display_metadata_key",
        set_display_metadata_key
    ),
    code!(
        "agent.message_metadata:data_use_requirement",
        data_use_requirement
    ),
    code!("agent.message_metadata:without_data_use", without_data_use),
    code!("agent.message_metadata:stamp_data_use", stamp_data_use),
    code!("agent.message_metadata:stamp_typed_ask", stamp_typed_ask),
    code!("agent.message_metadata:typed_ask_text", typed_ask_text),
    code!(
        "agent.message_metadata:without_withheld_prompts",
        without_withheld_prompts
    ),
    code!("agent.message_metadata:lift_data_use", lift_data_use),
    code!(
        "agent.message_metadata:stamp_reasoning_tokens",
        stamp_reasoning_tokens
    ),
    code!(
        "agent.message_metadata:stamped_reasoning_tokens",
        stamped_reasoning_tokens
    ),
    code!(
        "agent.message_metadata:drop_request_reasoning_tokens",
        drop_request_reasoning_tokens
    ),
    code!(
        "agent.message_metadata:unpriced_replay_fields",
        unpriced_replay_fields
    ),
    code!(
        "agent.message_metadata:without_persistence_fields",
        without_persistence_fields
    ),
    code!(
        "agent.message_metadata:mark_inflight_restatement",
        mark_inflight_restatement
    ),
    code!(
        "agent.message_metadata:mark_unread_excerpt",
        mark_unread_excerpt
    ),
    code!(
        "agent.message_metadata:is_unread_excerpt",
        is_unread_excerpt
    ),
    code!(
        "agent.message_metadata:scaffolding_replay_fields",
        scaffolding_replay_fields
    ),
    code!("agent.message_metadata:typed_ask_fields", typed_ask_fields),
    code!(
        "agent.message_metadata:replay_metadata_fields",
        replay_metadata_fields
    ),
    code!(
        "agent.message_metadata:is_compaction_scaffolding",
        is_compaction_scaffolding
    ),
    code!(
        "agent.message_metadata:copy_identity_fields",
        copy_identity_fields
    ),
    code!("agent.message_metadata:message_identity", message_identity),
    code!(
        "agent.message_metadata:tool_call_uid_from_history",
        tool_call_uid_from_history
    ),
    code!(
        "agent.message_metadata:stamp_message_timestamp",
        stamp_message_timestamp
    ),
    code!("agent.message_metadata:append_message", append_message),
    code!("agent.message_metadata:begin_turn_token", begin_turn_token),
    code!("agent.message_metadata:turn_token_scope", turn_token_scope),
    code!(
        "agent.message_metadata:current_turn_token",
        current_turn_token
    ),
    code!("agent.message_metadata:tag_turn_row", tag_turn_row),
];
