//! `session_rules.turns` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.turns:_field`
fn field(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let key = locals.take("key");
        Ok(
            if world
                .is_instance(&value, &world.look_up("session_rules.turns:Mapping").await?)
                .await?
            {
                world.call(&value, "get", Args::new([key.clone()])).await?
            } else {
                call(
                    world,
                    "builtins:getattr",
                    Args::new([value.clone(), key.clone(), Val::None]),
                )
                .await?
            },
        )
    })
}

/// `session_rules.turns:_text_from_part`
fn text_from_part(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let part = locals.take("part");
        if part.is_none() {
            return Ok(text(""));
        }
        if world
            .is_instance(&part, &world.name("builtins:str")?)
            .await?
        {
            return Ok(part.clone());
        }
        if contains(
            world,
            &world
                .look_up("session_rules.turns:_NON_TEXT_PART_TYPES")
                .await?,
            &world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_1 = call(
                                        world,
                                        "session_rules.turns:_field",
                                        Args::new([part.clone(), text("type")]),
                                    )
                                    .await?;
                                    if world.is_true(&first_1).await? {
                                        first_1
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
                    "lower",
                    Args::default(),
                )
                .await?,
        )
        .await?
        {
            return Ok(text(""));
        }
        let mut each_2 = Each::of(
            world,
            &world.look_up("session_rules.turns:_TEXT_KEYS").await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let key = thing_3;
            let text_ = call(
                world,
                "session_rules.turns:_field",
                Args::new([part.clone(), key.clone()]),
            )
            .await?;
            if world
                .is_instance(&text_, &world.name("builtins:str")?)
                .await?
            {
                return Ok(text_.clone());
            }
        }
        Ok(text(""))
    })
}

/// `session_rules.turns:_display_metadata_str`
fn display_metadata_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let key = locals.take("key");
        let metadata = if world
            .is_instance(
                &message,
                &world.look_up("session_rules.turns:Mapping").await?,
            )
            .await?
        {
            world
                .call(&message, "get", Args::new([text("display_metadata")]))
                .await?
        } else {
            Val::None
        };
        let value = if world
            .is_instance(
                &metadata,
                &world.look_up("session_rules.turns:Mapping").await?,
            )
            .await?
        {
            world
                .call(&metadata, "get", Args::new([key.clone()]))
                .await?
        } else {
            Val::None
        };
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
            {
                value.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `session_rules.turns:drop_typed_ask`
fn drop_typed_ask(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let metadata = world
            .call(&message, "get", Args::new([text("display_metadata")]))
            .await?;
        if world
            .is_instance(&metadata, &world.name("builtins:dict")?)
            .await?
            && (contains(
                world,
                &metadata,
                &world.look_up("session_rules.turns:TYPED_ASK").await?,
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
                        &world.look_up("session_rules.turns:TYPED_ASK").await?,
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

/// `session_rules.turns:_part_text`
fn part_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let item_ = locals.take("item");
        Ok(
            if world
                .is_instance(&item_, &world.name("builtins:str")?)
                .await?
            {
                item_.clone()
            } else {
                if world
                    .is_instance(&item_, &world.name("builtins:dict")?)
                    .await?
                {
                    world.call(&item_, "get", Args::new([text("text")])).await?
                } else {
                    Val::None
                }
            },
        )
    })
}

/// `session_rules.turns:_with_part_text`
fn with_part_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let item_ = locals.take("item");
        let text_ = locals.take("text");
        Ok(
            if world
                .is_instance(&item_, &world.name("builtins:dict")?)
                .await?
            {
                {
                    let new_1 = NewDict::default();
                    new_1.all(&item_, world).await?;
                    new_1.put(text("text"), text_.clone());
                    new_1.done()
                }
            } else {
                text_.clone()
            },
        )
    })
}

/// `session_rules.turns:_content_text_for_contains`
fn content_text_for_contains(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        if world
            .is_instance(&content, &world.name("builtins:list")?)
            .await?
        {
            return world
                .call(
                    &text("\n"),
                    "join",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(
                            world,
                            &call(
                                world,
                                "builtins:map",
                                Args::new([
                                    world.look_up("session_rules.turns:_part_text").await?,
                                    content.clone(),
                                ]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let t = thing_3;
                            if !(world.is_instance(&t, &world.name("builtins:str")?).await?
                                && world.is_true(&t).await?)
                            {
                                continue;
                            }
                            all_1.push(t.clone());
                        }
                        all_1
                    })]),
                )
                .await;
        }
        Ok(if content.is_none() {
            text("")
        } else {
            if world
                .is_instance(&content, &world.name("builtins:str")?)
                .await?
            {
                content.clone()
            } else {
                call(world, "builtins:str", Args::new([content.clone()])).await?
            }
        })
    })
}

/// `session_rules.turns:_starts_with_summary_prefix`
fn starts_with_summary_prefix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let paraphrased = locals.take("paraphrased");
        if world
            .is_true(
                &world
                    .call(
                        &text_,
                        "startswith",
                        Args::new([Val::tuple({
                            let mut all_1 = Vec::new();
                            all_1.push(world.look_up("session_rules.turns:SUMMARY_PREFIX").await?);
                            all_1.push(
                                world
                                    .look_up("session_rules.turns:LEGACY_SUMMARY_PREFIX")
                                    .await?,
                            );
                            all_1.extend(
                                world
                                    .items(
                                        &world
                                            .look_up(
                                                "session_rules.turns:_HISTORICAL_SUMMARY_PREFIXES",
                                            )
                                            .await?,
                                    )
                                    .await?,
                            );
                            all_1
                        })]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok({
            let first_2 = paraphrased.clone();
            if world.is_true(&first_2).await? {
                call(
                    world,
                    "session_rules.turns:_is_paraphrased_handoff_head",
                    Args::new([text_.clone()]),
                )
                .await?
            } else {
                first_2
            }
        })
    })
}

/// `session_rules.turns:_is_paraphrased_handoff_head`
fn is_paraphrased_handoff_head(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        if !(world
            .is_true(
                &world
                    .call(
                        &text_,
                        "startswith",
                        Args::new([world
                            .look_up("session_rules.turns:_HANDOFF_MARKER_PREFIX")
                            .await?]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let head_end = call(
            world,
            "builtins:len",
            Args::new([world
                .look_up("session_rules.turns:_HANDOFF_MARKER_PREFIX")
                .await?]),
        )
        .await?;
        let window = world
            .call(
                &item(
                    world,
                    &text_,
                    &slice(
                        world,
                        head_end.clone(),
                        op(
                            world,
                            Op::Add,
                            &head_end,
                            &world
                                .look_up("session_rules.turns:_PARAPHRASED_HANDOFF_WINDOW")
                                .await?,
                        )
                        .await?,
                        Val::None,
                    )
                    .await?,
                )
                .await?,
                "lower",
                Args::default(),
            )
            .await?;
        Ok({
            let first_1 = Val::Bool({
                let mut found_2 = false;
                let mut each_4 = Each::of(
                    world,
                    &world
                        .look_up("session_rules.turns:_PARAPHRASED_HANDOFF_TOKENS")
                        .await?,
                )
                .await?;
                'search_3: while let Some(thing_5) = each_4.next(world).await? {
                    let token = thing_5;
                    if contains(world, &window, &token).await? {
                        found_2 = true;
                        break 'search_3;
                    }
                }
                found_2
            });
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &world
                                .look_up("session_rules.turns:_HISTORICAL_TASK_SECTION_RE")
                                .await?,
                            "search",
                            Args::new([text_.clone()]),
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

/// `session_rules.turns:_is_context_summary_content`
fn is_context_summary_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        let paraphrased = locals.take("paraphrased");
        Ok(Val::Bool(
            !call(
                world,
                "session_rules.turns:classify_summary_content",
                Args::new([content.clone(), paraphrased.clone()]),
            )
            .await?
            .is_none(),
        ))
    })
}

/// `session_rules.turns:_has_compressed_summary_metadata`
fn has_compressed_summary_metadata(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&message, &world.name("builtins:dict")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &message,
                            "get",
                            Args::new([world
                                .look_up("session_rules.turns:COMPRESSED_SUMMARY_METADATA_KEY")
                                .await?]),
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

/// `session_rules.turns:_may_carry_paraphrased_handoff`
fn may_carry_paraphrased_handoff(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        Ok(Val::Bool(
            (equal(
                world,
                &world
                    .call(&message, "get", Args::new([text("role")]))
                    .await?,
                &text("assistant"),
            )
            .await?)
                && !(world
                    .is_true(
                        &world
                            .call(&message, "get", Args::new([text("tool_calls")]))
                            .await?,
                    )
                    .await?),
        ))
    })
}

/// `session_rules.turns:_is_blank_user_turn`
fn is_blank_user_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        if !(world
            .is_instance(&message, &world.name("builtins:dict")?)
            .await?)
            || (!equal(
                world,
                &world
                    .call(&message, "get", Args::new([text("role")]))
                    .await?,
                &text("user"),
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &call(
                    world,
                    "session_rules.turns:_is_context_summary_message",
                    Args::new([message.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        let content = world
            .call(&message, "get", Args::new([text("content")]))
            .await?;
        if content.is_none()
            || (world
                .is_instance(&content, &world.name("builtins:str")?)
                .await?
                && !(world
                    .is_true(&world.call(&content, "strip", Args::default()).await?)
                    .await?))
        {
            return Ok(Val::Bool(true));
        }
        if !(world
            .is_instance(&content, &world.name("builtins:list")?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let blank_part = world.closure(
            "session_rules.turns:_is_blank_user_turn.<locals>._blank_part",
            &[],
            is_blank_user_turn_blank_part,
            vec![Param {
                name: "part",
                kind: "",
                default: None,
            }],
            &[],
        );
        call(
            world,
            "builtins:all",
            Args::new([call(
                world,
                "builtins:map",
                Args::new([blank_part.clone(), content.clone()]),
            )
            .await?]),
        )
        .await
    })
}

/// `session_rules.turns:_is_blank_user_turn.<locals>._blank_part`
fn is_blank_user_turn_blank_part(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let part = locals.take("part");
        if world
            .is_instance(&part, &world.name("builtins:str")?)
            .await?
        {
            return Ok(Val::Bool(
                !(world
                    .is_true(&world.call(&part, "strip", Args::default()).await?)
                    .await?),
            ));
        }
        if world
            .is_instance(&part, &world.name("builtins:dict")?)
            .await?
            && (contains(
                world,
                &set(world, vec![text("text"), text("input_text")]).await?,
                &world.call(&part, "get", Args::new([text("type")])).await?,
            )
            .await?)
        {
            return Ok({
                let first_1 = Val::Bool(
                    world
                        .is_instance(
                            &world.call(&part, "get", Args::new([text("text")])).await?,
                            &world.name("builtins:str")?,
                        )
                        .await?,
                );
                if world.is_true(&first_1).await? {
                    Val::Bool(
                        !(world
                            .is_true(
                                &world
                                    .call(
                                        &item(world, &part, &text("text")).await?,
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?,
                            )
                            .await?),
                    )
                } else {
                    first_1
                }
            });
        }
        Ok(Val::Bool(false))
    })
}

/// `session_rules.turns:_is_actionable_user_turn`
fn is_actionable_user_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        if !(world
            .is_instance(&message, &world.name("builtins:dict")?)
            .await?)
            || (!equal(
                world,
                &world
                    .call(&message, "get", Args::new([text("role")]))
                    .await?,
                &text("user"),
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let display_kind = world
            .call(&message, "get", Args::new([text("display_kind")]))
            .await?;
        if (world.is_true(&display_kind).await?
            && (!equal(
                world,
                &display_kind,
                &world
                    .look_up("session_rules.turns:STEER_DISPLAY_KIND")
                    .await?,
            )
            .await?))
            || world
                .is_true(
                    &call(
                        world,
                        "session_rules.turns:_is_context_summary_message",
                        Args::new([message.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            !(world
                .is_true(
                    &call(
                        world,
                        "session_rules.turns:_is_blank_user_turn",
                        Args::new([message.clone()]),
                    )
                    .await?,
                )
                .await?),
        ))
    })
}

/// `session_rules.turns:_strip_context_summary_handoff_message`
fn strip_context_summary_handoff_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.shared("message");
        if !(world
            .is_instance(&message.get(), &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(message.get());
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "session_rules.turns:_is_context_summary_message",
                    Args::new([message.get()]),
                )
                .await?,
            )
            .await?)
        {
            return world.call(&message.get(), "copy", Args::default()).await;
        }
        let content = world
            .call(&message.get(), "get", Args::new([text("content")]))
            .await?;
        let unwrapped = world.closure(
            "session_rules.turns:_strip_context_summary_handoff_message.<locals>._unwrapped",
            &[],
            strip_context_summary_handoff_message_unwrapped,
            vec![Param {
                name: "new_content",
                kind: "",
                default: None,
            }],
            &[("message", &message)],
        );
        if world
            .is_instance(&content, &world.name("builtins:str")?)
            .await?
        {
            let mut prior = Val::None;
            if contains(
                world,
                &content,
                &world
                    .look_up("session_rules.turns:_MERGED_SUMMARY_DELIMITER")
                    .await?,
            )
            .await?
            {
                prior = world
                    .call(
                        &item(
                            world,
                            &world
                                .call(
                                    &content,
                                    "split",
                                    Args::new([
                                        world
                                            .look_up(
                                                "session_rules.turns:_MERGED_SUMMARY_DELIMITER",
                                            )
                                            .await?,
                                        Val::Int(1),
                                    ]),
                                )
                                .await?,
                            &Val::Int(0),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if world
                    .is_true(
                        &world
                            .call(
                                &prior,
                                "startswith",
                                Args::new([world
                                    .look_up("session_rules.turns:_MERGED_PRIOR_CONTEXT_HEADER")
                                    .await?]),
                            )
                            .await?,
                    )
                    .await?
                {
                    prior = world
                        .call(
                            &item(
                                world,
                                &prior,
                                &slice(
                                    world,
                                    call(
                                        world,
                                        "builtins:len",
                                        Args::new([world
                                            .look_up(
                                                "session_rules.turns:_MERGED_PRIOR_CONTEXT_HEADER",
                                            )
                                            .await?]),
                                    )
                                    .await?,
                                    Val::None,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                            "lstrip",
                            Args::default(),
                        )
                        .await?;
                }
            } else if contains(
                world,
                &content,
                &world
                    .look_up("session_rules.turns:_SUMMARY_END_MARKER")
                    .await?,
            )
            .await?
            {
                prior = world
                    .call(
                        &item(
                            world,
                            &world
                                .call(
                                    &content,
                                    "split",
                                    Args::new([
                                        world
                                            .look_up("session_rules.turns:_SUMMARY_END_MARKER")
                                            .await?,
                                        Val::Int(1),
                                    ]),
                                )
                                .await?,
                            &Val::Int(1),
                        )
                        .await?,
                        "lstrip",
                        Args::default(),
                    )
                    .await?;
            } else {
                prior = text("");
            }
            return Ok(if world.is_true(&prior).await? {
                world
                    .call(&unwrapped, "__call__", Args::new([prior.clone()]))
                    .await?
            } else {
                Val::None
            });
        }
        if world
            .is_instance(&content, &world.name("builtins:list")?)
            .await?
        {
            let prior_blocks = list(vec![]);
            let mut found_delimiter = Val::Bool(false);
            let mut item_ = Val::None;
            let mut text_ = Val::None;
            let mut before = Val::None;
            let mut each_1 = Each::of(world, &content).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                item_ = thing_2;
                text_ = call(
                    world,
                    "session_rules.turns:_part_text",
                    Args::new([item_.clone()]),
                )
                .await?;
                if world
                    .is_instance(&text_, &world.name("builtins:str")?)
                    .await?
                    && (contains(
                        world,
                        &text_,
                        &world
                            .look_up("session_rules.turns:_MERGED_SUMMARY_DELIMITER")
                            .await?,
                    )
                    .await?)
                {
                    before = item(
                        world,
                        &world
                            .call(
                                &text_,
                                "split",
                                Args::new([
                                    world
                                        .look_up("session_rules.turns:_MERGED_SUMMARY_DELIMITER")
                                        .await?,
                                    Val::Int(1),
                                ]),
                            )
                            .await?,
                        &Val::Int(0),
                    )
                    .await?;
                    if world
                        .is_true(&world.call(&before, "strip", Args::default()).await?)
                        .await?
                    {
                        world
                            .call(
                                &prior_blocks,
                                "append",
                                Args::new([call(
                                    world,
                                    "session_rules.turns:_with_part_text",
                                    Args::new([item_.clone(), before.clone()]),
                                )
                                .await?]),
                            )
                            .await?;
                    }
                    found_delimiter = Val::Bool(true);
                    break;
                }
                world
                    .call(
                        &prior_blocks,
                        "append",
                        Args::new([
                            if world
                                .is_instance(&item_, &world.name("builtins:dict")?)
                                .await?
                            {
                                world.call(&item_, "copy", Args::default()).await?
                            } else {
                                item_.clone()
                            },
                        ]),
                    )
                    .await?;
            }
            let mut index = Val::None;
            if !world.is_true(&found_delimiter).await? {
                let mut remainder = Val::None;
                let mut legacy_blocks = Val::None;
                let mut each_3 = Each::of(
                    world,
                    &call(world, "builtins:enumerate", Args::new([content.clone()])).await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let [part_5, part_6] = unpack(world, &thing_4).await?;
                    index = part_5;
                    item_ = part_6;
                    text_ = call(
                        world,
                        "session_rules.turns:_part_text",
                        Args::new([item_.clone()]),
                    )
                    .await?;
                    if world
                        .is_instance(&text_, &world.name("builtins:str")?)
                        .await?
                        && (contains(
                            world,
                            &text_,
                            &world
                                .look_up("session_rules.turns:_SUMMARY_END_MARKER")
                                .await?,
                        )
                        .await?)
                    {
                        remainder = world
                            .call(
                                &item(
                                    world,
                                    &world
                                        .call(
                                            &text_,
                                            "split",
                                            Args::new([
                                                world
                                                    .look_up(
                                                        "session_rules.turns:_SUMMARY_END_MARKER",
                                                    )
                                                    .await?,
                                                Val::Int(1),
                                            ]),
                                        )
                                        .await?,
                                    &Val::Int(1),
                                )
                                .await?,
                                "lstrip",
                                Args::default(),
                            )
                            .await?;
                        legacy_blocks = if world.is_true(&remainder).await? {
                            list(vec![
                                call(
                                    world,
                                    "session_rules.turns:_with_part_text",
                                    Args::new([item_.clone(), remainder.clone()]),
                                )
                                .await?,
                            ])
                        } else {
                            list(vec![])
                        };
                        legacy_blocks = change(
                            world,
                            Op::Add,
                            &legacy_blocks,
                            &list({
                                let mut all_7 = Vec::new();
                                let mut each_8 = Each::of(
                                    world,
                                    &item(
                                        world,
                                        &content,
                                        &slice(
                                            world,
                                            op(world, Op::Add, &index, &Val::Int(1)).await?,
                                            Val::None,
                                            Val::None,
                                        )
                                        .await?,
                                    )
                                    .await?,
                                )
                                .await?;
                                while let Some(thing_9) = each_8.next(world).await? {
                                    let later = thing_9;
                                    all_7.push(
                                        if world
                                            .is_instance(&later, &world.name("builtins:dict")?)
                                            .await?
                                        {
                                            world.call(&later, "copy", Args::default()).await?
                                        } else {
                                            later.clone()
                                        },
                                    );
                                }
                                all_7
                            }),
                        )
                        .await?;
                        return Ok(if world.is_true(&legacy_blocks).await? {
                            world
                                .call(&unwrapped, "__call__", Args::new([legacy_blocks.clone()]))
                                .await?
                        } else {
                            Val::None
                        });
                    }
                }
                return Ok(Val::None);
            }
            let mut leading = Val::None;
            let mut each_10 = Each::of(
                world,
                &call(
                    world,
                    "builtins:enumerate",
                    Args::new([prior_blocks.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let [part_12, part_13] = unpack(world, &thing_11).await?;
                index = part_12;
                item_ = part_13;
                text_ = call(
                    world,
                    "session_rules.turns:_part_text",
                    Args::new([item_.clone()]),
                )
                .await?;
                if world
                    .is_instance(&text_, &world.name("builtins:str")?)
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &world.call(&text_, "lstrip", Args::default()).await?,
                                    "startswith",
                                    Args::new([world
                                        .look_up("session_rules.turns:_MERGED_PRIOR_CONTEXT_HEADER")
                                        .await?]),
                                )
                                .await?,
                        )
                        .await?
                {
                    leading = world
                        .call(
                            &item(
                                world,
                                &world.call(&text_, "lstrip", Args::default()).await?,
                                &slice(
                                    world,
                                    call(
                                        world,
                                        "builtins:len",
                                        Args::new([world
                                            .look_up(
                                                "session_rules.turns:_MERGED_PRIOR_CONTEXT_HEADER",
                                            )
                                            .await?]),
                                    )
                                    .await?,
                                    Val::None,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                            "lstrip",
                            Args::default(),
                        )
                        .await?;
                    if world.is_true(&leading).await? {
                        put_item(
                            world,
                            &prior_blocks,
                            &index,
                            call(
                                world,
                                "session_rules.turns:_with_part_text",
                                Args::new([item_.clone(), leading.clone()]),
                            )
                            .await?,
                        )
                        .await?;
                    } else {
                        world
                            .call(&prior_blocks, "pop", Args::new([index.clone()]))
                            .await?;
                    }
                    break;
                }
            }
            return Ok(if world.is_true(&prior_blocks).await? {
                world
                    .call(&unwrapped, "__call__", Args::new([prior_blocks.clone()]))
                    .await?
            } else {
                Val::None
            });
        }
        Ok(Val::None)
    })
}

/// `session_rules.turns:_strip_context_summary_handoff_message.<locals>._unwrapped`
fn strip_context_summary_handoff_message_unwrapped(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let new_content = locals.take("new_content");
        let message = locals.shared("message");
        let unwrapped = {
            let new_1 = NewDict::default();
            new_1.all(&message.get(), world).await?;
            new_1.put(text("content"), new_content.clone());
            new_1.done()
        };
        world
            .call(
                &unwrapped,
                "pop",
                Args::new([
                    world
                        .look_up("session_rules.turns:COMPRESSED_SUMMARY_METADATA_KEY")
                        .await?,
                    Val::None,
                ]),
            )
            .await?;
        Ok(unwrapped.clone())
    })
}

/// `session_rules.turns:_handoff_only_content`
fn handoff_only_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut content = locals.take("content");
        let through_end_marker = world.closure(
            "session_rules.turns:_handoff_only_content.<locals>._through_end_marker",
            &[],
            handoff_only_content_through_end_marker,
            vec![Param {
                name: "text",
                kind: "",
                default: None,
            }],
            &[],
        );
        if world
            .is_instance(&content, &world.name("builtins:str")?)
            .await?
        {
            if contains(
                world,
                &content,
                &world
                    .look_up("session_rules.turns:_MERGED_SUMMARY_DELIMITER")
                    .await?,
            )
            .await?
            {
                content = world
                    .call(
                        &item(
                            world,
                            &world
                                .call(
                                    &content,
                                    "split",
                                    Args::new([
                                        world
                                            .look_up(
                                                "session_rules.turns:_MERGED_SUMMARY_DELIMITER",
                                            )
                                            .await?,
                                        Val::Int(1),
                                    ]),
                                )
                                .await?,
                            &Val::Int(1),
                        )
                        .await?,
                        "lstrip",
                        Args::default(),
                    )
                    .await?;
            }
            return world
                .call(
                    &through_end_marker,
                    "__call__",
                    Args::new([content.clone()]),
                )
                .await;
        }
        if !(world
            .is_instance(&content, &world.name("builtins:list")?)
            .await?)
        {
            return Ok(content.clone());
        }
        let mut item_ = Val::None;
        let mut text_ = Val::None;
        let mut each_1 = Each::of(world, &content).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            item_ = thing_2;
            text_ = call(
                world,
                "session_rules.turns:_part_text",
                Args::new([item_.clone()]),
            )
            .await?;
            if !(world
                .is_instance(&text_, &world.name("builtins:str")?)
                .await?)
                || (!contains(
                    world,
                    &text_,
                    &world
                        .look_up("session_rules.turns:_MERGED_SUMMARY_DELIMITER")
                        .await?,
                )
                .await?)
            {
                continue;
            }
            let suffix = world
                .call(
                    &through_end_marker,
                    "__call__",
                    Args::new([world
                        .call(
                            &item(
                                world,
                                &world
                                    .call(
                                        &text_,
                                        "split",
                                        Args::new([
                                            world
                                                .look_up(
                                                    "session_rules.turns:_MERGED_SUMMARY_DELIMITER",
                                                )
                                                .await?,
                                            Val::Int(1),
                                        ]),
                                    )
                                    .await?,
                                &Val::Int(1),
                            )
                            .await?,
                            "lstrip",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
            return Ok(if world.is_true(&suffix).await? {
                list(vec![
                    call(
                        world,
                        "session_rules.turns:_with_part_text",
                        Args::new([item_.clone(), suffix.clone()]),
                    )
                    .await?,
                ])
            } else {
                list(vec![])
            });
        }
        let projected = list(vec![]);
        let mut each_3 = Each::of(world, &content).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            item_ = thing_4;
            text_ = call(
                world,
                "session_rules.turns:_part_text",
                Args::new([item_.clone()]),
            )
            .await?;
            if !(world
                .is_instance(&text_, &world.name("builtins:str")?)
                .await?)
            {
                continue;
            }
            if contains(
                world,
                &text_,
                &world
                    .look_up("session_rules.turns:_SUMMARY_END_MARKER")
                    .await?,
            )
            .await?
            {
                world.call(&projected, "append", Args::new([call(world, "session_rules.turns:_with_part_text", Args::new([item_.clone(), op(world, Op::Add, &item(world, &world.call(&text_, "split", Args::new([world.look_up("session_rules.turns:_SUMMARY_END_MARKER").await?, Val::Int(1)])).await?, &Val::Int(0)).await?, &world.look_up("session_rules.turns:_SUMMARY_END_MARKER").await?).await?])).await?])).await?;
                return Ok(projected.clone());
            }
            world
                .call(
                    &projected,
                    "append",
                    Args::new([
                        if world
                            .is_instance(&item_, &world.name("builtins:dict")?)
                            .await?
                        {
                            world.call(&item_, "copy", Args::default()).await?
                        } else {
                            item_.clone()
                        },
                    ]),
                )
                .await?;
        }
        Ok(projected.clone())
    })
}

/// `session_rules.turns:_handoff_only_content.<locals>._through_end_marker`
fn handoff_only_content_through_end_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let marker_idx = world
            .call(
                &text_,
                "find",
                Args::new([world
                    .look_up("session_rules.turns:_SUMMARY_END_MARKER")
                    .await?]),
            )
            .await?;
        Ok(
            if ordered(world, &marker_idx, &Val::Int(0), std::cmp::Ordering::is_ge).await? {
                item(
                    world,
                    &text_,
                    &slice(
                        world,
                        Val::None,
                        op(
                            world,
                            Op::Add,
                            &marker_idx,
                            &call(
                                world,
                                "builtins:len",
                                Args::new([world
                                    .look_up("session_rules.turns:_SUMMARY_END_MARKER")
                                    .await?]),
                            )
                            .await?,
                        )
                        .await?,
                        Val::None,
                    )
                    .await?,
                )
                .await?
            } else {
                text_.clone()
            },
        )
    })
}

/// `session_rules.turns:_opens_with_replay_frame`
fn opens_with_replay_frame(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "session_rules.turns:_content_text_for_contains",
                            Args::new([content.clone()]),
                        )
                        .await?,
                        "lstrip",
                        Args::default(),
                    )
                    .await?,
                "startswith",
                Args::new([world
                    .look_up("session_rules.turns:_INFLIGHT_TASK_REPLAY_HEADER")
                    .await?]),
            )
            .await
    })
}

/// `session_rules.turns:_without_replay_frame`
fn without_replay_frame(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        let mut text_ = Val::None;
        if world
            .is_instance(&content, &world.name("builtins:str")?)
            .await?
        {
            text_ = world.call(&content, "lstrip", Args::default()).await?;
            return Ok(
                if world
                    .is_true(
                        &world
                            .call(
                                &text_,
                                "startswith",
                                Args::new([world
                                    .look_up("session_rules.turns:_INFLIGHT_TASK_REPLAY_HEADER")
                                    .await?]),
                            )
                            .await?,
                    )
                    .await?
                {
                    world
                        .call(
                            &world
                                .call(
                                    &text_,
                                    "removeprefix",
                                    Args::new([world
                                        .look_up("session_rules.turns:_INFLIGHT_TASK_REPLAY_HEADER")
                                        .await?]),
                                )
                                .await?,
                            "removeprefix",
                            Args::new([text("\n")]),
                        )
                        .await?
                } else {
                    content.clone()
                },
            );
        }
        if !(world
            .is_instance(&content, &world.name("builtins:list")?)
            .await?)
        {
            return Ok(content.clone());
        }
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([content.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let index = part_3;
            let part = part_4;
            text_ = call(
                world,
                "session_rules.turns:_part_text",
                Args::new([part.clone()]),
            )
            .await?;
            if !(world
                .is_instance(&text_, &world.name("builtins:str")?)
                .await?)
                || !(world
                    .is_true(&world.call(&text_, "strip", Args::default()).await?)
                    .await?)
            {
                continue;
            }
            if !(world
                .is_true(
                    &world
                        .call(
                            &world.call(&text_, "lstrip", Args::default()).await?,
                            "startswith",
                            Args::new([world
                                .look_up("session_rules.turns:_INFLIGHT_TASK_REPLAY_HEADER")
                                .await?]),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(content.clone());
            }
            let rest = world
                .call(
                    &world
                        .call(
                            &world.call(&text_, "lstrip", Args::default()).await?,
                            "removeprefix",
                            Args::new([world
                                .look_up("session_rules.turns:_INFLIGHT_TASK_REPLAY_HEADER")
                                .await?]),
                        )
                        .await?,
                    "removeprefix",
                    Args::new([text("\n")]),
                )
                .await?;
            return Ok(list({
                let mut all_5 = Vec::new();
                all_5.extend(
                    world
                        .items(
                            &item(
                                world,
                                &content,
                                &slice(world, Val::None, index.clone(), Val::None).await?,
                            )
                            .await?,
                        )
                        .await?,
                );
                all_5.extend(
                    world
                        .items(&if world
                            .is_true(&world.call(&rest, "strip", Args::default()).await?)
                            .await?
                        {
                            list(vec![
                                call(
                                    world,
                                    "session_rules.turns:_with_part_text",
                                    Args::new([part.clone(), rest.clone()]),
                                )
                                .await?,
                            ])
                        } else {
                            list(vec![])
                        })
                        .await?,
                );
                all_5.extend(
                    world
                        .items(
                            &item(
                                world,
                                &content,
                                &slice(
                                    world,
                                    op(world, Op::Add, &index, &Val::Int(1)).await?,
                                    Val::None,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                        )
                        .await?,
                );
                all_5
            }));
        }
        Ok(content.clone())
    })
}

/// `session_rules.turns:_without_merged_continuation_marker`
fn without_merged_continuation_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        let mut text_ = Val::None;
        let mut rest = Val::None;
        if world
            .is_instance(&content, &world.name("builtins:str")?)
            .await?
        {
            text_ = world.call(&content, "lstrip", Args::default()).await?;
            let mut each_1 = Each::of(
                world,
                &Val::tuple([
                    world
                        .look_up("session_rules.turns:COMPRESSION_CONTINUATION_USER_CONTENT")
                        .await?,
                    world
                        .look_up(
                            "session_rules.turns:_LEGACY_COMPRESSION_CONTINUATION_USER_CONTENT",
                        )
                        .await?,
                ]),
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let marker = thing_2;
                rest = world
                    .call(&text_, "removeprefix", Args::new([marker.clone()]))
                    .await?;
                if (!equal(world, &rest, &text_).await?)
                    && (equal(
                        world,
                        &item(
                            world,
                            &rest,
                            &slice(world, Val::None, Val::Int(1), Val::None).await?,
                        )
                        .await?,
                        &text("\n"),
                    )
                    .await?)
                {
                    return world.call(&rest, "lstrip", Args::new([text("\n")])).await;
                }
            }
            return Ok(content.clone());
        }
        if !(world
            .is_instance(&content, &world.name("builtins:list")?)
            .await?)
        {
            return Ok(content.clone());
        }
        let mut each_3 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([content.clone()])).await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let index = part_5;
            let part = part_6;
            text_ = call(
                world,
                "session_rules.turns:_part_text",
                Args::new([part.clone()]),
            )
            .await?;
            if !(world
                .is_instance(&text_, &world.name("builtins:str")?)
                .await?)
                || !(world
                    .is_true(&world.call(&text_, "strip", Args::default()).await?)
                    .await?)
            {
                continue;
            }
            rest = call(
                world,
                "session_rules.turns:_without_merged_continuation_marker",
                Args::new([text_.clone()]),
            )
            .await?;
            if equal(world, &rest, &text_).await? {
                return Ok(content.clone());
            }
            return Ok(list({
                let mut all_7 = Vec::new();
                all_7.extend(
                    world
                        .items(
                            &item(
                                world,
                                &content,
                                &slice(world, Val::None, index.clone(), Val::None).await?,
                            )
                            .await?,
                        )
                        .await?,
                );
                all_7.extend(
                    world
                        .items(&if world
                            .is_true(&world.call(&rest, "strip", Args::default()).await?)
                            .await?
                        {
                            list(vec![
                                call(
                                    world,
                                    "session_rules.turns:_with_part_text",
                                    Args::new([part.clone(), rest.clone()]),
                                )
                                .await?,
                            ])
                        } else {
                            list(vec![])
                        })
                        .await?,
                );
                all_7.extend(
                    world
                        .items(
                            &item(
                                world,
                                &content,
                                &slice(
                                    world,
                                    op(world, Op::Add, &index, &Val::Int(1)).await?,
                                    Val::None,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                        )
                        .await?,
                );
                all_7
            }));
        }
        Ok(content.clone())
    })
}

/// `session_rules.turns:_is_empty_content`
fn is_empty_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        Ok({
            let first_3 = Val::Bool(content.is_none());
            if world.is_true(&first_3).await? {
                first_3
            } else {
                {
                    let first_2 = Val::Bool(equal(world, &content, &list(vec![])).await?);
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        {
                            let first_1 = Val::Bool(
                                world
                                    .is_instance(&content, &world.name("builtins:str")?)
                                    .await?,
                            );
                            if world.is_true(&first_1).await? {
                                Val::Bool(
                                    !(world
                                        .is_true(
                                            &world.call(&content, "strip", Args::default()).await?,
                                        )
                                        .await?),
                                )
                            } else {
                                first_1
                            }
                        }
                    }
                }
            }
        })
    })
}

/// `session_rules.turns:_uid_occurrences`
fn uid_occurrences(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:list")?)
                .await?
            {
                call(world, "builtins:list", Args::new([value.clone()])).await?
            } else {
                list(vec![value.clone()])
            },
        )
    })
}

/// `session_rules.turns:_tc_field`
fn tc_field(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tc = locals.take("tc");
        let key = locals.take("key");
        Ok(
            if world
                .is_instance(&tc, &world.name("builtins:dict")?)
                .await?
            {
                world.call(&tc, "get", Args::new([key.clone()])).await?
            } else {
                call(
                    world,
                    "builtins:getattr",
                    Args::new([tc.clone(), key.clone(), Val::None]),
                )
                .await?
            },
        )
    })
}

/// `session_rules.turns:_expand_tool_id_variants`
fn expand_tool_id_variants(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let values = locals.take("values");
        let variants = call(world, "builtins:set", Args::default()).await?;
        let mut each_1 = Each::of(world, &values).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let raw = thing_2;
            let value = if world
                .is_instance(&raw, &world.name("builtins:str")?)
                .await?
            {
                world.call(&raw, "strip", Args::default()).await?
            } else {
                text("")
            };
            if world.is_true(&value).await? {
                world
                    .call(&variants, "add", Args::new([value.clone()]))
                    .await?;
                world
                    .call(
                        &variants,
                        "update",
                        Args::new([list({
                            let mut all_3 = Vec::new();
                            let mut each_4 = Each::of(
                                world,
                                &world
                                    .iterator(&list({
                                        let mut all_6 = Vec::new();
                                        let mut each_7 = Each::of(
                                            world,
                                            &world
                                                .call(&value, "split", Args::new([text("|")]))
                                                .await?,
                                        )
                                        .await?;
                                        while let Some(thing_8) = each_7.next(world).await? {
                                            let part = thing_8;
                                            all_6.push(
                                                world.call(&part, "strip", Args::default()).await?,
                                            );
                                        }
                                        all_6
                                    }))
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_5) = each_4.next(world).await? {
                                let p = thing_5;
                                if !world.is_true(&p).await? {
                                    continue;
                                }
                                all_3.push(p.clone());
                            }
                            all_3
                        })]),
                    )
                    .await?;
            }
        }
        call(world, "builtins:frozenset", Args::new([variants.clone()])).await
    })
}

/// `session_rules.turns:retired_row_payload`
fn retired_row_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let payload = {
            let new_1 = NewDict::default();
            new_1.put(
                text("role"),
                world
                    .call(&message, "get", Args::new([text("role")]))
                    .await?,
            );
            new_1.put(
                text("content"),
                world
                    .call(&message, "get", Args::new([text("content")]))
                    .await?,
            );
            new_1.done()
        };
        if world
            .is_true(
                &world
                    .call(&message, "get", Args::new([text("tool_call_id")]))
                    .await?,
            )
            .await?
        {
            put_item(
                world,
                &payload,
                &text("tool_call_id"),
                item(world, &message, &text("tool_call_id")).await?,
            )
            .await?;
        }
        let calls = list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &{
                let first_5 = world
                    .call(&message, "get", Args::new([text("tool_calls")]))
                    .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    Val::tuple([])
                }
            })
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let call_ = thing_4;
                if !(world
                    .is_instance(&call_, &world.name("builtins:dict")?)
                    .await?)
                {
                    continue;
                }
                all_2.push(world.call(&call_, "get", Args::new([text("id")])).await?);
            }
            all_2
        });
        if world.is_true(&calls).await? {
            put_item(world, &payload, &text("tool_call_ids"), calls.clone()).await?;
        }
        Ok(payload.clone())
    })
}

/// `session_rules.turns:_is_multimodal_tool_result`
fn is_multimodal_tool_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok({
            let first_2 = Val::Bool(
                world
                    .is_instance(&value, &world.name("builtins:dict")?)
                    .await?,
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(matches!(
                        world
                            .call(&value, "get", Args::new([text("_multimodal")]))
                            .await?,
                        Val::Bool(true)
                    ));
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            world
                                .is_instance(
                                    &world
                                        .call(&value, "get", Args::new([text("content")]))
                                        .await?,
                                    &world.name("builtins:list")?,
                                )
                                .await?,
                        )
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `session_rules.turns:_is_text_part`
fn is_text_part(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let p = locals.take("p");
        Ok({
            let first_1 = Val::Bool(world.is_instance(&p, &world.name("builtins:dict")?).await?);
            if world.is_true(&first_1).await? {
                Val::Bool(
                    equal(
                        world,
                        &world.call(&p, "get", Args::new([text("type")])).await?,
                        &text("text"),
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `session_rules.turns:_image_marker`
fn image_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let part = locals.take("part");
        let url = world
            .call(&part, "get", Args::new([text("image_url")]))
            .await?;
        let detail = {
            let first_1 = world
                .call(&part, "get", Args::new([text("detail")]))
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                if world
                    .is_instance(&url, &world.name("builtins:dict")?)
                    .await?
                {
                    world.call(&url, "get", Args::new([text("detail")])).await?
                } else {
                    Val::None
                }
            }
        };
        Ok(
            if contains(
                world,
                &Val::tuple([text("low"), text("high"), text("auto")]),
                &detail,
            )
            .await?
            {
                {
                    let mut shown_2 = String::new();
                    shown_2.push_str("[screenshot detail=");
                    shown_2 += &shown(world, &detail, ' ', "").await?;
                    shown_2.push_str("]");
                    Val::from(shown_2)
                }
            } else {
                text("[screenshot]")
            },
        )
    })
}

/// `session_rules.turns:<lambda>:1325`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let part = locals.take("part");
        Ok(call(
            world,
            "builtins:str",
            Args::new([world
                .call(&part, "get", Args::new([text("text"), text("")]))
                .await?]),
        )
        .await?)
    })
}

/// `session_rules.turns:<lambda>:1327`
fn lambda_2(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(text("[audio omitted: not kept in saved history]")) })
}

/// `session_rules.turns:_json_or`
fn json_or(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let fallback = locals.take("fallback");
        let warning = locals.take("warning");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(world, "json:loads", Args::new([raw.clone()])).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.look_up("json:JSONDecodeError").await?,
                    world.name("builtins:TypeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("session_rules.turns:logger").await?,
                            "warning",
                            Args::new([warning.clone()]),
                        )
                        .await?;
                    return Ok(Flow::Return(fallback.clone()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `session_rules.turns:_loaded_view_content`
fn loaded_view_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let role = locals.take("role");
        let content = locals.take("content");
        if (contains(
            world,
            &set(world, vec![text("user"), text("assistant")]).await?,
            &role,
        )
        .await?)
            && world
                .is_instance(&content, &world.name("builtins:str")?)
                .await?
        {
            return world
                .call(
                    &call(
                        world,
                        "session_rules.turns:sanitize_context",
                        Args::new([content.clone()]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await;
        }
        Ok(content.clone())
    })
}

/// `session_rules.turns:_is_codex_interim`
fn is_codex_interim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        call(
            world,
            "builtins:bool",
            Args::new([{
                let first_2 = world
                    .call(&m, "get", Args::new([text("codex_reasoning_items")]))
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    {
                        let first_1 = world
                            .call(&m, "get", Args::new([text("codex_message_items")]))
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            Val::Bool(
                                equal(
                                    world,
                                    &world
                                        .call(&m, "get", Args::new([text("finish_reason")]))
                                        .await?,
                                    &text("incomplete"),
                                )
                                .await?,
                            )
                        }
                    }
                }
            }]),
        )
        .await
    })
}

/// `session_rules.turns:_merge_assistant_into`
fn merge_assistant_into(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prev = locals.take("prev");
        let msg = locals.take("msg");
        let prev_calls = call(
            world,
            "builtins:list",
            Args::new([{
                let first_1 = world
                    .call(&prev, "get", Args::new([text("tool_calls")]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    list(vec![])
                }
            }]),
        )
        .await?;
        let new_calls = call(
            world,
            "builtins:list",
            Args::new([{
                let first_2 = world
                    .call(&msg, "get", Args::new([text("tool_calls")]))
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    list(vec![])
                }
            }]),
        )
        .await?;
        let mut calls_changed = Val::Bool(false);
        if world.is_true(&new_calls).await? {
            put_item(
                world,
                &prev,
                &text("tool_calls"),
                op(world, Op::Add, &prev_calls, &new_calls).await?,
            )
            .await?;
            let mut extra = Val::None;
            if world
                .is_instance(
                    &{
                        extra = world
                            .call(
                                &msg,
                                "get",
                                Args::new([world
                                    .look_up("session_rules.turns:TOOL_CALL_UIDS")
                                    .await?]),
                            )
                            .await?;
                        extra.clone()
                    },
                    &world.name("builtins:dict")?,
                )
                .await?
                && world.is_true(&extra).await?
            {
                let mut own = Val::None;
                let new_3 = call(
                    world,
                    "session_rules.turns:merge_tool_call_uids",
                    Args::new([
                        call(
                            world,
                            "session_rules.turns:per_occurrence_tool_call_uids",
                            Args::new([
                                if world
                                    .is_instance(
                                        &{
                                            own = world
                                                .call(
                                                    &prev,
                                                    "get",
                                                    Args::new([world
                                                        .look_up(
                                                            "session_rules.turns:TOOL_CALL_UIDS",
                                                        )
                                                        .await?]),
                                                )
                                                .await?;
                                            own.clone()
                                        },
                                        &world.name("builtins:dict")?,
                                    )
                                    .await?
                                {
                                    own.clone()
                                } else {
                                    NewDict::default().done()
                                },
                                prev_calls.clone(),
                            ]),
                        )
                        .await?,
                        call(
                            world,
                            "session_rules.turns:per_occurrence_tool_call_uids",
                            Args::new([extra.clone(), new_calls.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                put_item(
                    world,
                    &prev,
                    &world.look_up("session_rules.turns:TOOL_CALL_UIDS").await?,
                    new_3,
                )
                .await?;
            }
            calls_changed = Val::Bool(true);
        } else if world.is_true(&prev_calls).await? {
            put_item(world, &prev, &text("tool_calls"), prev_calls.clone()).await?;
        } else {
            calls_changed = Val::Bool(contains(world, &prev, &text("tool_calls")).await?);
            world
                .call(&prev, "pop", Args::new([text("tool_calls"), Val::None]))
                .await?;
        }
        let prev_content = world
            .call(&prev, "get", Args::new([text("content")]))
            .await?;
        let new_content = world
            .call(&msg, "get", Args::new([text("content")]))
            .await?;
        let mut content_rewritten = Val::Bool(false);
        let mut text_kept = Val::Bool(!world.is_true(&new_content).await?);
        if world
            .is_instance(&prev_content, &world.name("builtins:str")?)
            .await?
            && world
                .is_instance(&new_content, &world.name("builtins:str")?)
                .await?
        {
            text_kept = Val::Bool(true);
            let joined = world
                .call(
                    &text("\n"),
                    "join",
                    Args::new([list({
                        let mut all_4 = Vec::new();
                        let mut each_5 = Each::of(
                            world,
                            &Val::tuple([
                                world.call(&prev_content, "strip", Args::default()).await?,
                                world.call(&new_content, "strip", Args::default()).await?,
                            ]),
                        )
                        .await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let p = thing_6;
                            if !world.is_true(&p).await? {
                                continue;
                            }
                            all_4.push(p.clone());
                        }
                        all_4
                    })]),
                )
                .await?;
            put_item(world, &prev, &text("content"), joined.clone()).await?;
            content_rewritten = Val::Bool(!equal(world, &joined, &prev_content).await?);
        } else if !world.is_true(&prev_content).await? && !new_content.is_none() {
            put_item(world, &prev, &text("content"), new_content.clone()).await?;
            content_rewritten = Val::Bool(!equal(world, &new_content, &prev_content).await?);
            text_kept = Val::Bool(true);
        }
        let mut reasoning_carried = Val::Bool(false);
        if !(world
            .is_true(
                &world
                    .call(&prev, "get", Args::new([text("reasoning_content")]))
                    .await?,
            )
            .await?)
            && world
                .is_true(
                    &world
                        .call(&msg, "get", Args::new([text("reasoning_content")]))
                        .await?,
                )
                .await?
        {
            put_item(
                world,
                &prev,
                &text("reasoning_content"),
                item(world, &msg, &text("reasoning_content")).await?,
            )
            .await?;
            reasoning_carried = Val::Bool(true);
        }
        if world.is_true(&content_rewritten).await? {
            call(
                world,
                "session_rules.turns:drop_stale_api_content",
                Args::new([prev.clone()]),
            )
            .await?;
        }
        if world.is_true(&content_rewritten).await?
            || world.is_true(&calls_changed).await?
            || world.is_true(&reasoning_carried).await?
        {
            world
                .call(
                    &prev,
                    "pop",
                    Args::new([
                        world
                            .look_up("session_rules.turns:_DB_PERSISTED_MARKER")
                            .await?,
                        Val::None,
                    ]),
                )
                .await?;
        }
        Ok(text_kept.clone())
    })
}

/// `session_rules.turns:_remember_absorbed_row`
fn remember_absorbed_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let survivor = locals.take("survivor");
        let dropped = locals.take("dropped");
        let folded = locals.take("folded");
        let own_id = world
            .call(&survivor, "get", Args::new([text("_row_id")]))
            .await?;
        let ids = list(vec![]);
        let mut row_id = world
            .call(&dropped, "get", Args::new([text("_row_id")]))
            .await?;
        if world
            .is_instance(&row_id, &world.name("builtins:int")?)
            .await?
            && !(world
                .is_instance(&row_id, &world.name("builtins:bool")?)
                .await?)
            && (ordered(world, &row_id, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            && (!equal(world, &row_id, &own_id).await?)
        {
            world
                .call(&ids, "append", Args::new([row_id.clone()]))
                .await?;
        }
        let mut each_1 = Each::of(world, &{
            let first_3 = world
                .call(&dropped, "get", Args::new([text("_absorbed_row_ids")]))
                .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                Val::tuple([])
            }
        })
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let older = thing_2;
            if world
                .is_instance(&older, &world.name("builtins:int")?)
                .await?
                && !(world
                    .is_instance(&older, &world.name("builtins:bool")?)
                    .await?)
                && (ordered(world, &older, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
                && (!contains(world, &ids, &older).await?)
            {
                world
                    .call(&ids, "append", Args::new([older.clone()]))
                    .await?;
            }
        }
        if world.is_true(&ids).await? {
            let absorbed = world
                .call(
                    &survivor,
                    "setdefault",
                    Args::new([text("_absorbed_row_ids"), list(vec![])]),
                )
                .await?;
            let mut each_4 = Each::of(world, &ids).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                row_id = thing_5;
                if !contains(world, &absorbed, &row_id).await? {
                    world
                        .call(&absorbed, "append", Args::new([row_id.clone()]))
                        .await?;
                }
            }
        }
        if world
            .is_true(
                &world
                    .call(
                        &dropped,
                        "get",
                        Args::new([world
                            .look_up("session_rules.turns:UNNAMED_DURABLE_ROWS")
                            .await?]),
                    )
                    .await?,
            )
            .await?
        {
            let new_7 = op(
                world,
                Op::Add,
                &call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_6 = world
                            .call(
                                &survivor,
                                "get",
                                Args::new([world
                                    .look_up("session_rules.turns:UNNAMED_DURABLE_ROWS")
                                    .await?]),
                            )
                            .await?;
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            Val::Int(0)
                        }
                    }]),
                )
                .await?,
                &call(
                    world,
                    "builtins:int",
                    Args::new([item(
                        world,
                        &dropped,
                        &world
                            .look_up("session_rules.turns:UNNAMED_DURABLE_ROWS")
                            .await?,
                    )
                    .await?]),
                )
                .await?,
            )
            .await?;
            put_item(
                world,
                &survivor,
                &world
                    .look_up("session_rules.turns:UNNAMED_DURABLE_ROWS")
                    .await?,
                new_7,
            )
            .await?;
        }
        if world
            .is_true(
                &world
                    .call(
                        &dropped,
                        "get",
                        Args::new([world
                            .look_up("session_rules.turns:RETIRED_DURABLE_ROWS")
                            .await?]),
                    )
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &world
                        .call(
                            &survivor,
                            "setdefault",
                            Args::new([
                                world
                                    .look_up("session_rules.turns:RETIRED_DURABLE_ROWS")
                                    .await?,
                                list(vec![]),
                            ]),
                        )
                        .await?,
                    "extend",
                    Args::new([list({
                        let mut all_8 = Vec::new();
                        let mut each_9 = Each::of(
                            world,
                            &item(
                                world,
                                &dropped,
                                &world
                                    .look_up("session_rules.turns:RETIRED_DURABLE_ROWS")
                                    .await?,
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_10) = each_9.next(world).await? {
                            let row = thing_10;
                            all_8.push({
                                let new_11 = NewDict::default();
                                let mut each_12 = Each::of(
                                    world,
                                    &world.call(&row, "items", Args::default()).await?,
                                )
                                .await?;
                                while let Some(thing_13) = each_12.next(world).await? {
                                    let [part_14, part_15] = unpack(world, &thing_13).await?;
                                    let k = part_14;
                                    let v = part_15;
                                    if !(!equal(
                                        world,
                                        &k,
                                        &world.look_up("session_rules.turns:OWN_ROW").await?,
                                    )
                                    .await?)
                                    {
                                        continue;
                                    }
                                    new_11.put(k.clone(), v.clone());
                                }
                                new_11.done()
                            });
                        }
                        all_8
                    })]),
                )
                .await?;
        }
        if world.is_true(&folded).await? {
            call(
                world,
                "session_rules.turns:record_absorbed_message",
                Args::new([survivor.clone(), dropped.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `session_rules.turns:_count_unnamed_row`
fn count_unnamed_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let survivor = locals.take("survivor");
        let retired = locals.take("retired");
        let loaded = world.closure(
            "session_rules.turns:_count_unnamed_row.<locals>.loaded",
            &[],
            count_unnamed_row_loaded,
            vec![Param {
                name: "message",
                kind: "",
                default: None,
            }],
            &[],
        );
        if world
            .is_true(
                &world
                    .call(&loaded, "__call__", Args::new([survivor.clone()]))
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(&loaded, "__call__", Args::new([retired.clone()]))
                        .await?,
                )
                .await?
            && !(world
                .is_instance(
                    &world
                        .call(&retired, "get", Args::new([text("_row_id")]))
                        .await?,
                    &world.name("builtins:int")?,
                )
                .await?)
        {
            let new_2 = op(
                world,
                Op::Add,
                &call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_1 = world
                            .call(
                                &survivor,
                                "get",
                                Args::new([world
                                    .look_up("session_rules.turns:UNNAMED_DURABLE_ROWS")
                                    .await?]),
                            )
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            Val::Int(0)
                        }
                    }]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?;
            put_item(
                world,
                &survivor,
                &world
                    .look_up("session_rules.turns:UNNAMED_DURABLE_ROWS")
                    .await?,
                new_2,
            )
            .await?;
            if !({
                let mut found_3 = false;
                let mut each_5 = Each::of(world, &{
                    let first_7 = world
                        .call(
                            &retired,
                            "get",
                            Args::new([world
                                .look_up("session_rules.turns:RETIRED_DURABLE_ROWS")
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
                'search_4: while let Some(thing_6) = each_5.next(world).await? {
                    let row = thing_6;
                    if world
                        .is_true(
                            &world
                                .call(
                                    &row,
                                    "get",
                                    Args::new([world
                                        .look_up("session_rules.turns:OWN_ROW")
                                        .await?]),
                                )
                                .await?,
                        )
                        .await?
                    {
                        found_3 = true;
                        break 'search_4;
                    }
                }
                found_3
            }) {
                world
                    .call(
                        &world
                            .call(
                                &survivor,
                                "setdefault",
                                Args::new([
                                    world
                                        .look_up("session_rules.turns:RETIRED_DURABLE_ROWS")
                                        .await?,
                                    list(vec![]),
                                ]),
                            )
                            .await?,
                        "append",
                        Args::new([call(
                            world,
                            "session_rules.turns:retired_row_payload",
                            Args::new([retired.clone()]),
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `session_rules.turns:_count_unnamed_row.<locals>.loaded`
fn count_unnamed_row_loaded(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        call(
            world,
            "builtins:bool",
            Args::new([{
                let first_1 = world
                    .call(
                        &message,
                        "get",
                        Args::new([world
                            .look_up("session_rules.turns:_DB_PERSISTED_MARKER")
                            .await?]),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    world
                        .call(
                            &message,
                            "get",
                            Args::new([world
                                .look_up("session_rules.turns:UNNAMED_DURABLE_ROWS")
                                .await?]),
                        )
                        .await?
                }
            }]),
        )
        .await
    })
}

/// `session_rules.turns:_remember_own_row`
fn remember_own_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let survivor = locals.take("survivor");
        let recorded = {
            let first_1 = world
                .call(
                    &survivor,
                    "get",
                    Args::new([world
                        .look_up("session_rules.turns:RETIRED_DURABLE_ROWS")
                        .await?]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::tuple([])
            }
        };
        if world
            .is_true(
                &world
                    .call(
                        &survivor,
                        "get",
                        Args::new([world
                            .look_up("session_rules.turns:_DB_PERSISTED_MARKER")
                            .await?]),
                    )
                    .await?,
            )
            .await?
            && !(world
                .is_instance(
                    &world
                        .call(&survivor, "get", Args::new([text("_row_id")]))
                        .await?,
                    &world.name("builtins:int")?,
                )
                .await?)
            && !({
                let mut found_3 = false;
                let mut each_5 = Each::of(world, &recorded).await?;
                'search_4: while let Some(thing_6) = each_5.next(world).await? {
                    let row = thing_6;
                    if world
                        .is_instance(&row, &world.name("builtins:dict")?)
                        .await?
                        && world
                            .is_true(
                                &world
                                    .call(
                                        &row,
                                        "get",
                                        Args::new([world
                                            .look_up("session_rules.turns:OWN_ROW")
                                            .await?]),
                                    )
                                    .await?,
                            )
                            .await?
                    {
                        found_3 = true;
                        break 'search_4;
                    }
                }
                found_3
            })
        {
            world
                .call(
                    &world
                        .call(
                            &survivor,
                            "setdefault",
                            Args::new([
                                world
                                    .look_up("session_rules.turns:RETIRED_DURABLE_ROWS")
                                    .await?,
                                list(vec![]),
                            ]),
                        )
                        .await?,
                    "append",
                    Args::new([{
                        let new_2 = NewDict::default();
                        new_2
                            .all(
                                &call(
                                    world,
                                    "session_rules.turns:retired_row_payload",
                                    Args::new([survivor.clone()]),
                                )
                                .await?,
                                world,
                            )
                            .await?;
                        new_2.put(
                            world.look_up("session_rules.turns:OWN_ROW").await?,
                            Val::Bool(true),
                        );
                        new_2.done()
                    }]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `session_rules.turns:_retire_dropped_row`
fn retire_dropped_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kept = locals.take("kept");
        let dropped = locals.take("dropped");
        let leading = locals.take("leading");
        if !world.is_true(&kept).await? {
            world
                .call(&leading, "append", Args::new([dropped.clone()]))
                .await?;
        } else if world
            .is_instance(
                &item(world, &kept, &Val::Int(-1)).await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            call(
                world,
                "session_rules.turns:_count_unnamed_row",
                Args::new([item(world, &kept, &Val::Int(-1)).await?, dropped.clone()]),
            )
            .await?;
            call(
                world,
                "session_rules.turns:_remember_absorbed_row",
                Args::new([item(world, &kept, &Val::Int(-1)).await?, dropped.clone()])
                    .with("folded", Val::Bool(false)),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `session_rules.turns:_retire_leading_drops`
fn retire_leading_drops(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kept = locals.take("kept");
        let leading = locals.take("leading");
        let mut each_1 = Each::of(
            world,
            &if world.is_true(&kept).await?
                && world
                    .is_instance(
                        &item(world, &kept, &Val::Int(0)).await?,
                        &world.name("builtins:dict")?,
                    )
                    .await?
            {
                leading.clone()
            } else {
                Val::tuple([])
            },
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let dropped = thing_2;
            call(
                world,
                "session_rules.turns:_count_unnamed_row",
                Args::new([item(world, &kept, &Val::Int(0)).await?, dropped.clone()]),
            )
            .await?;
            call(
                world,
                "session_rules.turns:_remember_absorbed_row",
                Args::new([item(world, &kept, &Val::Int(0)).await?, dropped.clone()])
                    .with("folded", Val::Bool(false)),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `session_rules.turns:_merge_consecutive_assistants`
fn merge_consecutive_assistants(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        let mut repairs = Val::Int(0);
        let collapsed = list(vec![]);
        let mut each_1 = Each::of(world, &messages).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let msg = thing_2;
            let prev = if world.is_true(&collapsed).await?
                && world
                    .is_instance(
                        &item(world, &collapsed, &Val::Int(-1)).await?,
                        &world.name("builtins:dict")?,
                    )
                    .await?
            {
                item(world, &collapsed, &Val::Int(-1)).await?
            } else {
                Val::None
            };
            if !prev.is_none()
                && (equal(
                    world,
                    &world.call(&prev, "get", Args::new([text("role")])).await?,
                    &text("assistant"),
                )
                .await?)
                && world
                    .is_instance(&msg, &world.name("builtins:dict")?)
                    .await?
                && (equal(
                    world,
                    &world.call(&msg, "get", Args::new([text("role")])).await?,
                    &text("assistant"),
                )
                .await?)
                && !(world
                    .is_true(
                        &call(
                            world,
                            "session_rules.turns:_is_codex_interim",
                            Args::new([msg.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                && !(world
                    .is_true(
                        &call(
                            world,
                            "session_rules.turns:_is_codex_interim",
                            Args::new([prev.clone()]),
                        )
                        .await?,
                    )
                    .await?)
            {
                if contains(
                    world,
                    &set(
                        world,
                        vec![text("verification_required"), text("verify_hook_continue")],
                    )
                    .await?,
                    &world
                        .call(&prev, "get", Args::new([text("finish_reason")]))
                        .await?,
                )
                .await?
                {
                    call(
                        world,
                        "session_rules.turns:_count_unnamed_row",
                        Args::new([msg.clone(), prev.clone()]),
                    )
                    .await?;
                    call(
                        world,
                        "session_rules.turns:_remember_absorbed_row",
                        Args::new([msg.clone(), prev.clone()]).with("folded", Val::Bool(false)),
                    )
                    .await?;
                    let new_3 = msg.clone();
                    put_item(world, &collapsed, &Val::Int(-1), new_3).await?;
                } else {
                    call(
                        world,
                        "session_rules.turns:_count_unnamed_row",
                        Args::new([prev.clone(), msg.clone()]),
                    )
                    .await?;
                    call(
                        world,
                        "session_rules.turns:_remember_own_row",
                        Args::new([prev.clone()]),
                    )
                    .await?;
                    call(
                        world,
                        "session_rules.turns:_remember_absorbed_row",
                        Args::new([prev.clone(), msg.clone()]).with(
                            "folded",
                            call(
                                world,
                                "session_rules.turns:_merge_assistant_into",
                                Args::new([prev.clone(), msg.clone()]),
                            )
                            .await?,
                        ),
                    )
                    .await?;
                }
                repairs = change(world, Op::Add, &repairs, &Val::Int(1)).await?;
                continue;
            }
            world
                .call(&collapsed, "append", Args::new([msg.clone()]))
                .await?;
        }
        Ok(Val::tuple([collapsed.clone(), repairs.clone()]))
    })
}

/// `session_rules.turns:_merge_consecutive_users`
fn merge_consecutive_users(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        let plain_text = world.closure(
            "session_rules.turns:_merge_consecutive_users.<locals>._plain_text",
            &[],
            merge_consecutive_users_plain_text,
            vec![Param {
                name: "content",
                kind: "",
                default: None,
            }],
            &[],
        );
        let mut repairs = Val::Int(0);
        let merged = list(vec![]);
        let mut prev_content = Val::None;
        let mut new_content = Val::None;
        let mut merged_content = Val::None;
        let mut constituents = Val::None;
        let mut layout = Val::None;
        let mut had_api_sidecar = Val::None;
        let mut marker_row_id = Val::None;
        let mut absorbed_ids = Val::None;
        let mut each_1 = Each::of(world, &messages).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let msg = thing_2;
            let prev = if world.is_true(&merged).await?
                && world
                    .is_instance(
                        &item(world, &merged, &Val::Int(-1)).await?,
                        &world.name("builtins:dict")?,
                    )
                    .await?
            {
                item(world, &merged, &Val::Int(-1)).await?
            } else {
                Val::None
            };
            if !prev.is_none()
                && (equal(
                    world,
                    &world.call(&prev, "get", Args::new([text("role")])).await?,
                    &text("user"),
                )
                .await?)
                && world
                    .is_instance(&msg, &world.name("builtins:dict")?)
                    .await?
                && (equal(
                    world,
                    &world.call(&msg, "get", Args::new([text("role")])).await?,
                    &text("user"),
                )
                .await?)
                && (item(
                    world,
                    &call(
                        world,
                        "session_rules.turns:split_user_originated_turn",
                        Args::new([prev.clone()]),
                    )
                    .await?,
                    &Val::Int(0),
                )
                .await?
                .is_none())
                && (!equal(
                    world,
                    &world
                        .call(&prev, "get", Args::new([text("display_kind")]))
                        .await?,
                    &world
                        .look_up("session_rules.turns:STEER_DISPLAY_KIND")
                        .await?,
                )
                .await?)
                && world
                    .is_true(
                        &world
                            .call(
                                &plain_text,
                                "__call__",
                                Args::new([world
                                    .call(&prev, "get", Args::new([text("content"), text("")]))
                                    .await?]),
                            )
                            .await?,
                    )
                    .await?
                && world
                    .is_true(
                        &world
                            .call(
                                &plain_text,
                                "__call__",
                                Args::new([world
                                    .call(&msg, "get", Args::new([text("content"), text("")]))
                                    .await?]),
                            )
                            .await?,
                    )
                    .await?
                && (equal(
                    world,
                    &call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(&prev, "get", Args::new([text("observed")]))
                            .await?]),
                    )
                    .await?,
                    &call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(&msg, "get", Args::new([text("observed")]))
                            .await?]),
                    )
                    .await?,
                )
                .await?)
            {
                let [part_3, part_4] = unpack(
                    world,
                    &Val::tuple([
                        world
                            .call(&prev, "get", Args::new([text("content"), text("")]))
                            .await?,
                        world
                            .call(&msg, "get", Args::new([text("content"), text("")]))
                            .await?,
                    ]),
                )
                .await?;
                prev_content = part_3;
                new_content = part_4;
                merged_content =
                    if world.is_true(&prev_content).await? && world.is_true(&new_content).await? {
                        op(
                            world,
                            Op::Add,
                            &op(world, Op::Add, &prev_content, &text("\n\n")).await?,
                            &new_content,
                        )
                        .await?
                    } else {
                        {
                            let first_5 = prev_content.clone();
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                new_content.clone()
                            }
                        }
                    };
                constituents = world
                    .look_up("session_rules.turn_spans:constituents")
                    .await?;
                layout = op(
                    world,
                    Op::Add,
                    &if world.is_true(&prev_content).await? {
                        world
                            .call(
                                &constituents,
                                "__call__",
                                Args::new([prev.clone(), prev_content.clone()]),
                            )
                            .await?
                    } else {
                        list(vec![])
                    },
                    &if world.is_true(&new_content).await? {
                        world
                            .call(
                                &constituents,
                                "__call__",
                                Args::new([msg.clone(), new_content.clone()]),
                            )
                            .await?
                    } else {
                        list(vec![])
                    },
                )
                .await?;
                if {
                    let mut found_7 = false;
                    let mut each_9 = Each::of(world, &layout).await?;
                    'search_8: while let Some(thing_10) = each_9.next(world).await? {
                        let [part_11, part_12] = unpack(world, &thing_10).await?;
                        let u = part_11;
                        let _unused = part_12;
                        if world.is_true(&u).await? {
                            found_7 = true;
                            break 'search_8;
                        }
                    }
                    found_7
                } {
                    let new_6 = layout.clone();
                    put_item(
                        world,
                        &prev,
                        &world
                            .look_up("session_rules.turns:MERGED_TURN_SPANS")
                            .await?,
                        new_6,
                    )
                    .await?;
                } else {
                    world
                        .call(
                            &prev,
                            "pop",
                            Args::new([
                                world
                                    .look_up("session_rules.turns:MERGED_TURN_SPANS")
                                    .await?,
                                Val::None,
                            ]),
                        )
                        .await?;
                }
                had_api_sidecar = Val::Bool(contains(world, &prev, &text("api_content")).await?);
                if (world
                    .is_true(
                        &world
                            .call(
                                &prev,
                                "get",
                                Args::new([world
                                    .look_up("session_rules.turns:_DB_PERSISTED_MARKER")
                                    .await?]),
                            )
                            .await?,
                    )
                    .await?
                    || world
                        .is_true(
                            &world
                                .call(
                                    &prev,
                                    "get",
                                    Args::new([world
                                        .look_up("session_rules.turns:MERGED_DURABLE_ROWS")
                                        .await?]),
                                )
                                .await?,
                        )
                        .await?)
                    && world
                        .is_true(
                            &world
                                .call(
                                    &msg,
                                    "get",
                                    Args::new([world
                                        .look_up("session_rules.turns:_DB_PERSISTED_MARKER")
                                        .await?]),
                                )
                                .await?,
                        )
                        .await?
                {
                    let new_14 = op(
                        world,
                        Op::Add,
                        &call(
                            world,
                            "builtins:int",
                            Args::new([{
                                let first_13 = world
                                    .call(
                                        &prev,
                                        "get",
                                        Args::new([world
                                            .look_up("session_rules.turns:MERGED_DURABLE_ROWS")
                                            .await?]),
                                    )
                                    .await?;
                                if world.is_true(&first_13).await? {
                                    first_13
                                } else {
                                    Val::Int(1)
                                }
                            }]),
                        )
                        .await?,
                        &Val::Int(1),
                    )
                    .await?;
                    put_item(
                        world,
                        &prev,
                        &world
                            .look_up("session_rules.turns:MERGED_DURABLE_ROWS")
                            .await?,
                        new_14,
                    )
                    .await?;
                } else {
                    world
                        .call(
                            &prev,
                            "pop",
                            Args::new([
                                world
                                    .look_up("session_rules.turns:MERGED_DURABLE_ROWS")
                                    .await?,
                                Val::None,
                            ]),
                        )
                        .await?;
                }
                put_item(world, &prev, &text("content"), merged_content.clone()).await?;
                if world.is_true(&prev_content).await? {
                    let new_15 = prev_content.clone();
                    put_item(
                        world,
                        &prev,
                        &world
                            .look_up("session_rules.turns:MERGED_TURN_PREFIX")
                            .await?,
                        new_15,
                    )
                    .await?;
                }
                call(
                    world,
                    "session_rules.turns:drop_stale_api_content",
                    Args::new([prev.clone()]),
                )
                .await?;
                if world
                    .is_true(
                        &world
                            .call(&prev, "get", Args::new([text("display_kind")]))
                            .await?,
                    )
                    .await?
                    && !(world
                        .is_true(
                            &world
                                .call(&msg, "get", Args::new([text("display_kind")]))
                                .await?,
                        )
                        .await?)
                {
                    marker_row_id = world
                        .call(&prev, "get", Args::new([text("_row_id")]))
                        .await?;
                    world
                        .call(&prev, "pop", Args::new([text("display_kind"), Val::None]))
                        .await?;
                    if !world
                        .call(&msg, "get", Args::new([text("_row_id")]))
                        .await?
                        .is_none()
                    {
                        if world
                            .is_instance(&marker_row_id, &world.name("builtins:int")?)
                            .await?
                            && !(world
                                .is_instance(&marker_row_id, &world.name("builtins:bool")?)
                                .await?)
                        {
                            absorbed_ids = world
                                .call(
                                    &prev,
                                    "setdefault",
                                    Args::new([text("_absorbed_row_ids"), list(vec![])]),
                                )
                                .await?;
                            if !contains(world, &absorbed_ids, &marker_row_id).await? {
                                world
                                    .call(
                                        &absorbed_ids,
                                        "append",
                                        Args::new([marker_row_id.clone()]),
                                    )
                                    .await?;
                            }
                        }
                        put_item(
                            world,
                            &prev,
                            &text("_row_id"),
                            item(world, &msg, &text("_row_id")).await?,
                        )
                        .await?;
                    }
                    world
                        .call(
                            &prev,
                            "pop",
                            Args::new([
                                world
                                    .look_up("session_rules.turns:_DB_PERSISTED_MARKER")
                                    .await?,
                                Val::None,
                            ]),
                        )
                        .await?;
                }
                if (!equal(world, &merged_content, &prev_content).await?)
                    || world.is_true(&had_api_sidecar).await?
                {
                    world
                        .call(
                            &prev,
                            "pop",
                            Args::new([
                                world
                                    .look_up("session_rules.turns:_DB_PERSISTED_MARKER")
                                    .await?,
                                Val::None,
                            ]),
                        )
                        .await?;
                }
                call(
                    world,
                    "session_rules.turns:_remember_absorbed_row",
                    Args::new([prev.clone(), msg.clone()]).with("folded", Val::Bool(true)),
                )
                .await?;
                repairs = change(world, Op::Add, &repairs, &Val::Int(1)).await?;
                continue;
            }
            world
                .call(&merged, "append", Args::new([msg.clone()]))
                .await?;
        }
        Ok(Val::tuple([merged.clone(), repairs.clone()]))
    })
}

/// `session_rules.turns:_merge_consecutive_users.<locals>._plain_text`
fn merge_consecutive_users_plain_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&content, &world.name("builtins:str")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(
                    !(world
                        .is_true(
                            &world
                                .call(
                                    &content,
                                    "startswith",
                                    Args::new([world
                                        .look_up("session_rules.turns:_CONTENT_JSON_PREFIX")
                                        .await?]),
                                )
                                .await?,
                        )
                        .await?),
                )
            } else {
                first_1
            }
        })
    })
}

/// `session_rules.turns:_normalize_sentinel_encoded_content`
fn normalize_sentinel_encoded_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        let mut each_1 = Each::of(world, &messages).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let msg = thing_2;
            if !(world
                .is_instance(&msg, &world.name("builtins:dict")?)
                .await?)
            {
                continue;
            }
            let content = world
                .call(&msg, "get", Args::new([text("content")]))
                .await?;
            let decoded = call(
                world,
                "session_rules.turns:_decode_content",
                Args::new([content.clone()]),
            )
            .await?;
            if !is_same(&decoded, &content) {
                put_item(world, &msg, &text("content"), decoded.clone()).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `session_rules.turns:_content_has_payload`
fn content_has_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        if world
            .is_instance(&content, &world.name("builtins:str")?)
            .await?
        {
            return call(
                world,
                "builtins:bool",
                Args::new([world.call(&content, "strip", Args::default()).await?]),
            )
            .await;
        }
        if !(world
            .is_instance(&content, &world.name("builtins:list")?)
            .await?)
        {
            return Ok(Val::Bool(
                !contains(world, &Val::tuple([Val::None, text("")]), &content).await?,
            ));
        }
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &content).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let block_ = thing_4;
                if world
                    .is_true(&if world
                        .is_instance(&block_, &world.name("builtins:dict")?)
                        .await?
                    {
                        {
                            let first_6 = Val::Bool(
                                !equal(
                                    world,
                                    &world
                                        .call(&block_, "get", Args::new([text("type")]))
                                        .await?,
                                    &text("text"),
                                )
                                .await?,
                            );
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                {
                                    let first_5 = Val::Bool(
                                        world
                                            .is_instance(
                                                &world
                                                    .call(&block_, "get", Args::new([text("text")]))
                                                    .await?,
                                                &world.name("builtins:str")?,
                                            )
                                            .await?,
                                    );
                                    if world.is_true(&first_5).await? {
                                        world
                                            .call(
                                                &item(world, &block_, &text("text")).await?,
                                                "strip",
                                                Args::default(),
                                            )
                                            .await?
                                    } else {
                                        first_5
                                    }
                                }
                            }
                        }
                    } else {
                        call(world, "builtins:bool", Args::new([block_.clone()])).await?
                    })
                    .await?
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `session_rules.turns:_msg_has_payload`
fn msg_has_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        Ok({
            let first_7 = call(
                world,
                "session_rules.turns:_content_has_payload",
                Args::new([world
                    .call(&msg, "get", Args::new([text("content")]))
                    .await?]),
            )
            .await?;
            if world.is_true(&first_7).await? {
                first_7
            } else {
                call(
                    world,
                    "builtins:bool",
                    Args::new([{
                        let first_6 = world
                            .call(&msg, "get", Args::new([text("tool_calls")]))
                            .await?;
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            {
                                let first_4 = {
                                    let first_5 = Val::Bool(
                                        world
                                            .is_instance(
                                                &world
                                                    .call(
                                                        &msg,
                                                        "get",
                                                        Args::new([text("reasoning_content")]),
                                                    )
                                                    .await?,
                                                &world.name("builtins:str")?,
                                            )
                                            .await?,
                                    );
                                    if world.is_true(&first_5).await? {
                                        world
                                            .call(
                                                &item(world, &msg, &text("reasoning_content"))
                                                    .await?,
                                                "strip",
                                                Args::default(),
                                            )
                                            .await?
                                    } else {
                                        first_5
                                    }
                                };
                                if world.is_true(&first_4).await? {
                                    first_4
                                } else {
                                    {
                                        let first_3 = world
                                            .call(&msg, "get", Args::new([text("reasoning")]))
                                            .await?;
                                        if world.is_true(&first_3).await? {
                                            first_3
                                        } else {
                                            {
                                                let first_2 = world
                                                    .call(
                                                        &msg,
                                                        "get",
                                                        Args::new([text("reasoning_details")]),
                                                    )
                                                    .await?;
                                                if world.is_true(&first_2).await? {
                                                    first_2
                                                } else {
                                                    {
                                                        let first_1 = world
                                                            .call(
                                                                &msg,
                                                                "get",
                                                                Args::new([text(
                                                                    "codex_message_items",
                                                                )]),
                                                            )
                                                            .await?;
                                                        if world.is_true(&first_1).await? {
                                                            first_1
                                                        } else {
                                                            world
                                                                .call(
                                                                    &msg,
                                                                    "get",
                                                                    Args::new([text(
                                                                        "codex_reasoning_items",
                                                                    )]),
                                                                )
                                                                .await?
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }]),
                )
                .await?
            }
        })
    })
}

/// `session_rules.turns:_describe_auto_loaded_skill_turn`
fn describe_auto_loaded_skill_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        if !(world
            .is_true(
                &world
                    .call(
                        &content,
                        "startswith",
                        Args::new([world
                            .look_up("session_rules.turns:_AUTO_LOAD_PREFIX")
                            .await?]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let name_match = call(
            world,
            "re:match",
            Args::new([
                op(
                    world,
                    Op::Add,
                    &call(
                        world,
                        "re:escape",
                        Args::new([world
                            .look_up("session_rules.turns:_AUTO_LOAD_PREFIX")
                            .await?]),
                    )
                    .await?,
                    &text("([^\"]*)\""),
                )
                .await?,
                content.clone(),
            ]),
        )
        .await?;
        let name = if world.is_true(&name_match).await? {
            world
                .call(&name_match, "group", Args::new([Val::Int(1)]))
                .await?
        } else {
            text("")
        };
        let tail = call(
            world,
            "session_rules.turns:_auto_load_typed_text",
            Args::new([content.clone()]),
        )
        .await?;
        if !world.is_true(&tail).await? {
            return Ok(if world.is_true(&name).await? {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("/");
                    shown_1 += &shown(world, &name, ' ', "").await?;
                    Val::from(shown_1)
                }
            } else {
                Val::None
            });
        }
        world
            .call(
                &text(" "),
                "join",
                Args::new([world.call(&tail, "split", Args::default()).await?]),
            )
            .await
    })
}

/// `session_rules.turns:_registered_auto_load_tail`
fn registered_auto_load_tail(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        let mut best = Val::None;
        let scope_1 = world
            .look_up("session_rules.turns:_AUTO_LOAD_SCAFFOLDS_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            best = call(
                world,
                "builtins:max",
                Args::new([list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(
                        world,
                        &world
                            .look_up("session_rules.turns:_AUTO_LOAD_SCAFFOLDS")
                            .await?,
                    )
                    .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let s = thing_5;
                        if !(world
                            .is_true(
                                &world
                                    .call(&content, "startswith", Args::new([s.clone()]))
                                    .await?,
                            )
                            .await?)
                        {
                            continue;
                        }
                        all_3.push(s.clone());
                    }
                    all_3
                })])
                .with("key", world.name("builtins:len")?)
                .with("default", Val::None),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if best.is_none() {
            Val::None
        } else {
            item(
                world,
                &content,
                &slice(
                    world,
                    call(world, "builtins:len", Args::new([best.clone()])).await?,
                    Val::None,
                    Val::None,
                )
                .await?,
            )
            .await?
        })
    })
}

/// `session_rules.turns:_auto_load_typed_text`
fn auto_load_typed_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        let registered = call(
            world,
            "session_rules.turns:_registered_auto_load_tail",
            Args::new([content.clone()]),
        )
        .await?;
        if !registered.is_none() {
            return world.call(&registered, "strip", Args::default()).await;
        }
        let footer_end = world
            .call(
                &content,
                "rfind",
                Args::new([world
                    .look_up("session_rules.turns:_SKILL_DIR_NOTE_END")
                    .await?]),
            )
            .await?;
        if equal(world, &footer_end, &Val::Int(-1)).await? {
            return Ok(text(""));
        }
        let mut tail = world
            .call(
                &item(
                    world,
                    &content,
                    &slice(
                        world,
                        op(
                            world,
                            Op::Add,
                            &footer_end,
                            &call(
                                world,
                                "builtins:len",
                                Args::new([world
                                    .look_up("session_rules.turns:_SKILL_DIR_NOTE_END")
                                    .await?]),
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
                "lstrip",
                Args::default(),
            )
            .await?;
        let mut block_end = Val::None;
        while world
            .is_true(&{
                block_end = {
                    let mut found_1 = None;
                    let mut each_3 = Each::of(
                        world,
                        &world
                            .look_up("session_rules.turns:_TRAILING_BLOCK_ENDS")
                            .await?,
                    )
                    .await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let [part_5, part_6] = unpack(world, &thing_4).await?;
                        let start = part_5;
                        let end = part_6;
                        if !(world
                            .is_true(
                                &world
                                    .call(&tail, "startswith", Args::new([start.clone()]))
                                    .await?,
                            )
                            .await?)
                        {
                            continue;
                        }
                        found_1 = Some(end.clone());
                        break 'search_2;
                    }
                    match found_1 {
                        Some(found_1) => found_1,
                        None => Val::None,
                    }
                };
                block_end.clone()
            })
            .await?
        {
            let cut = world
                .call(&tail, "find", Args::new([block_end.clone()]))
                .await?;
            tail = if ordered(world, &cut, &Val::Int(0), std::cmp::Ordering::is_ge).await? {
                world
                    .call(
                        &item(
                            world,
                            &tail,
                            &slice(
                                world,
                                op(
                                    world,
                                    Op::Add,
                                    &cut,
                                    &call(world, "builtins:len", Args::new([block_end.clone()]))
                                        .await?,
                                )
                                .await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                        "lstrip",
                        Args::default(),
                    )
                    .await?
            } else {
                text("")
            };
        }
        world.call(&tail, "strip", Args::default()).await
    })
}

/// `session_rules.turns:_cut_after`
fn cut_after(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let marker = locals.take("marker");
        let stop_marker = locals.take("stop_marker");
        let find = locals.take("find");
        let marker_idx = world
            .call(&find, "__call__", Args::new([marker.clone()]))
            .await?;
        if ordered(world, &marker_idx, &Val::Int(0), std::cmp::Ordering::is_lt).await? {
            return Ok(Val::None);
        }
        Ok({
            let first_1 = world
                .call(
                    &item(
                        world,
                        &world
                            .call(
                                &item(
                                    world,
                                    &message,
                                    &slice(
                                        world,
                                        op(
                                            world,
                                            Op::Add,
                                            &marker_idx,
                                            &call(
                                                world,
                                                "builtins:len",
                                                Args::new([marker.clone()]),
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
                                "split",
                                Args::new([stop_marker.clone(), Val::Int(1)]),
                            )
                            .await?,
                        &Val::Int(0),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::None
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("session_rules.turns:_field", field),
    code!("session_rules.turns:_text_from_part", text_from_part),
    code!(
        "session_rules.turns:_display_metadata_str",
        display_metadata_str
    ),
    code!("session_rules.turns:drop_typed_ask", drop_typed_ask),
    code!("session_rules.turns:_part_text", part_text),
    code!("session_rules.turns:_with_part_text", with_part_text),
    code!(
        "session_rules.turns:_content_text_for_contains",
        content_text_for_contains
    ),
    code!(
        "session_rules.turns:_starts_with_summary_prefix",
        starts_with_summary_prefix
    ),
    code!(
        "session_rules.turns:_is_paraphrased_handoff_head",
        is_paraphrased_handoff_head
    ),
    code!(
        "session_rules.turns:_is_context_summary_content",
        is_context_summary_content
    ),
    code!(
        "session_rules.turns:_has_compressed_summary_metadata",
        has_compressed_summary_metadata
    ),
    code!(
        "session_rules.turns:_may_carry_paraphrased_handoff",
        may_carry_paraphrased_handoff
    ),
    code!(
        "session_rules.turns:_is_blank_user_turn",
        is_blank_user_turn
    ),
    code!(
        "session_rules.turns:_is_blank_user_turn.<locals>._blank_part",
        is_blank_user_turn_blank_part
    ),
    code!(
        "session_rules.turns:_is_actionable_user_turn",
        is_actionable_user_turn
    ),
    code!(
        "session_rules.turns:_strip_context_summary_handoff_message",
        strip_context_summary_handoff_message
    ),
    code!(
        "session_rules.turns:_strip_context_summary_handoff_message.<locals>._unwrapped",
        strip_context_summary_handoff_message_unwrapped
    ),
    code!(
        "session_rules.turns:_handoff_only_content",
        handoff_only_content
    ),
    code!(
        "session_rules.turns:_handoff_only_content.<locals>._through_end_marker",
        handoff_only_content_through_end_marker
    ),
    code!(
        "session_rules.turns:_opens_with_replay_frame",
        opens_with_replay_frame
    ),
    code!(
        "session_rules.turns:_without_replay_frame",
        without_replay_frame
    ),
    code!(
        "session_rules.turns:_without_merged_continuation_marker",
        without_merged_continuation_marker
    ),
    code!("session_rules.turns:_is_empty_content", is_empty_content),
    code!("session_rules.turns:_uid_occurrences", uid_occurrences),
    code!("session_rules.turns:_tc_field", tc_field),
    code!(
        "session_rules.turns:_expand_tool_id_variants",
        expand_tool_id_variants
    ),
    code!(
        "session_rules.turns:retired_row_payload",
        retired_row_payload
    ),
    code!(
        "session_rules.turns:_is_multimodal_tool_result",
        is_multimodal_tool_result
    ),
    code!("session_rules.turns:_is_text_part", is_text_part),
    code!("session_rules.turns:_image_marker", image_marker),
    code!("session_rules.turns:<lambda>:1325", lambda),
    code!("session_rules.turns:<lambda>:1327", lambda_2),
    code!("session_rules.turns:_json_or", json_or),
    code!(
        "session_rules.turns:_loaded_view_content",
        loaded_view_content
    ),
    code!("session_rules.turns:_is_codex_interim", is_codex_interim),
    code!(
        "session_rules.turns:_merge_assistant_into",
        merge_assistant_into
    ),
    code!(
        "session_rules.turns:_remember_absorbed_row",
        remember_absorbed_row
    ),
    code!("session_rules.turns:_count_unnamed_row", count_unnamed_row),
    code!(
        "session_rules.turns:_count_unnamed_row.<locals>.loaded",
        count_unnamed_row_loaded
    ),
    code!("session_rules.turns:_remember_own_row", remember_own_row),
    code!(
        "session_rules.turns:_retire_dropped_row",
        retire_dropped_row
    ),
    code!(
        "session_rules.turns:_retire_leading_drops",
        retire_leading_drops
    ),
    code!(
        "session_rules.turns:_merge_consecutive_assistants",
        merge_consecutive_assistants
    ),
    code!(
        "session_rules.turns:_merge_consecutive_users",
        merge_consecutive_users
    ),
    code!(
        "session_rules.turns:_merge_consecutive_users.<locals>._plain_text",
        merge_consecutive_users_plain_text
    ),
    code!(
        "session_rules.turns:_normalize_sentinel_encoded_content",
        normalize_sentinel_encoded_content
    ),
    code!(
        "session_rules.turns:_content_has_payload",
        content_has_payload
    ),
    code!("session_rules.turns:_msg_has_payload", msg_has_payload),
    code!(
        "session_rules.turns:_describe_auto_loaded_skill_turn",
        describe_auto_loaded_skill_turn
    ),
    code!(
        "session_rules.turns:_registered_auto_load_tail",
        registered_auto_load_tail
    ),
    code!(
        "session_rules.turns:_auto_load_typed_text",
        auto_load_typed_text
    ),
    code!("session_rules.turns:_cut_after", cut_after),
];
