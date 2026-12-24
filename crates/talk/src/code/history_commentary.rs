//! `agent.history_commentary` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.history_commentary:_owning_home`
fn owning_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let token = if !home.is_none() {
            call(
                world,
                "agent.history_commentary:set_hermes_home_override",
                Args::new([call(world, "builtins:str", Args::new([home.clone()])).await?]),
            )
            .await?
        } else {
            Val::None
        };
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            if !token.is_none() {
                call(
                    world,
                    "agent.history_commentary:reset_hermes_home_override",
                    Args::new([token.clone()]),
                )
                .await?;
            }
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

/// `agent.history_commentary:visible_commentary`
fn visible_commentary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let mut strip_thinking = locals.take("strip_thinking");
        let fence_recalled_context = world
            .look_up("agent.memory_context:fence_recalled_context")
            .await?;
        if strip_thinking.is_none() {
            let strip_think_blocks = Shared::of(
                world
                    .look_up("agent.agent_runtime_helpers:strip_think_blocks")
                    .await?,
            );
            strip_thinking = world.closure(
                "agent.history_commentary:visible_commentary.<locals>.<lambda>",
                &[],
                visible_commentary_lambda,
                vec![Param {
                    name: "value",
                    kind: "",
                    default: None,
                }],
                &[("strip_think_blocks", &strip_think_blocks)],
            );
        }
        let visible = world
            .call(
                &fence_recalled_context,
                "__call__",
                Args::new([world
                    .call(
                        &world
                            .call(&strip_thinking, "__call__", Args::new([text_.clone()]))
                            .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
        Ok(if world.is_true(&visible).await? {
            call(
                world,
                "agent.history_commentary:redact_sensitive_text",
                Args::new([visible.clone()]),
            )
            .await?
        } else {
            visible.clone()
        })
    })
}

/// `agent.history_commentary:visible_commentary.<locals>.<lambda>`
fn visible_commentary_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let strip_think_blocks = locals.shared("strip_think_blocks");
        Ok(world
            .call(
                &strip_think_blocks.get(),
                "__call__",
                Args::new([Val::None, value.clone()]),
            )
            .await?)
    })
}

/// `agent.history_commentary:_phase_message_items`
fn phase_message_items(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let phases = locals.take("phases");
        let mut items = world
            .call(&message, "get", Args::new([text("codex_message_items")]))
            .await?;
        if world
            .is_instance(&items, &world.name("builtins:str")?)
            .await?
        {
            let mut done_1 = block(async {
                items = call(world, "json:loads", Args::new([items.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(
                    world,
                    &error_2,
                    &Val::tuple([
                        world.name("builtins:TypeError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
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
        if !(world
            .is_instance(&items, &world.name("builtins:list")?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let result = list(vec![]);
        let mut each_3 = Each::of(world, &items).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let item_ = thing_4;
            if !(world
                .is_instance(&item_, &world.name("builtins:dict")?)
                .await?)
                || (!equal(
                    world,
                    &world.call(&item_, "get", Args::new([text("type")])).await?,
                    &text("message"),
                )
                .await?)
                || (!equal(
                    world,
                    &world.call(&item_, "get", Args::new([text("role")])).await?,
                    &text("assistant"),
                )
                .await?)
            {
                continue;
            }
            let [part_5, part_6] = unpack(
                world,
                &Val::tuple([
                    world
                        .call(&item_, "get", Args::new([text("phase")]))
                        .await?,
                    world
                        .call(&item_, "get", Args::new([text("content")]))
                        .await?,
                ]),
            )
            .await?;
            let phase = part_5;
            let content = part_6;
            if !phase.is_none()
                && !(world
                    .is_instance(&phase, &world.name("builtins:str")?)
                    .await?)
            {
                continue;
            }
            let normalized_phase = if world
                .is_instance(&phase, &world.name("builtins:str")?)
                .await?
            {
                world
                    .call(
                        &world.call(&phase, "strip", Args::default()).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?
            } else {
                Val::None
            };
            if (!contains(world, &phases, &normalized_phase).await?)
                || !(world
                    .is_instance(&content, &world.name("builtins:list")?)
                    .await?)
            {
                continue;
            }
            let text_ = world
                .call(
                    &world
                        .call(
                            &text(""),
                            "join",
                            Args::new([list({
                                let mut all_7 = Vec::new();
                                let mut each_8 = Each::of(world, &content).await?;
                                while let Some(thing_9) = each_8.next(world).await? {
                                    let part = thing_9;
                                    if !(world
                                        .is_instance(&part, &world.name("builtins:dict")?)
                                        .await?
                                        && (equal(
                                            world,
                                            &world
                                                .call(&part, "get", Args::new([text("type")]))
                                                .await?,
                                            &text("output_text"),
                                        )
                                        .await?)
                                        && world
                                            .is_instance(
                                                &world
                                                    .call(&part, "get", Args::new([text("text")]))
                                                    .await?,
                                                &world.name("builtins:str")?,
                                            )
                                            .await?)
                                    {
                                        continue;
                                    }
                                    all_7.push(item(world, &part, &text("text")).await?);
                                }
                                all_7
                            })]),
                        )
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&text_).await? {
                world
                    .call(&result, "append", Args::new([text_.clone()]))
                    .await?;
            }
        }
        Ok(result.clone())
    })
}

/// `agent.history_commentary:commentary_items`
fn commentary_items(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        call(
            world,
            "agent.history_commentary:_phase_message_items",
            Args::new([
                message.clone(),
                call(
                    world,
                    "builtins:frozenset",
                    Args::new([set(world, vec![text("commentary")]).await?]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `agent.history_commentary:_final_items`
fn final_items(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        call(
            world,
            "agent.history_commentary:_phase_message_items",
            Args::new([
                message.clone(),
                call(
                    world,
                    "builtins:frozenset",
                    Args::new([
                        set(world, vec![text("final"), text("final_answer"), Val::None]).await?,
                    ]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `agent.history_commentary:_without_flattened_commentary`
fn without_flattened_commentary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let reasoning = locals.take("reasoning");
        let commentary = locals.take("commentary");
        let mut remaining = reasoning.clone();
        let mut at = Val::None;
        let mut end = Val::None;
        let mut before = Val::None;
        let mut after = Val::None;
        let mut prefix = Val::None;
        let mut suffix = Val::None;
        let mut separator = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([call(world, "builtins:set", Args::new([commentary.clone()])).await?])
                    .with("key", world.name("builtins:len")?)
                    .with("reverse", Val::Bool(true)),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let text_ = thing_2;
            let mut search_from = Val::Int(0);
            while ordered(
                world,
                &{
                    at = world
                        .call(
                            &remaining,
                            "find",
                            Args::new([text_.clone(), search_from.clone()]),
                        )
                        .await?;
                    at.clone()
                },
                &Val::Int(0),
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                end = op(
                    world,
                    Op::Add,
                    &at,
                    &call(world, "builtins:len", Args::new([text_.clone()])).await?,
                )
                .await?;
                if ((equal(world, &at, &Val::Int(0)).await?)
                    || (equal(
                        world,
                        &item(
                            world,
                            &remaining,
                            &op(world, Op::Sub, &at, &Val::Int(1)).await?,
                        )
                        .await?,
                        &text("\n"),
                    )
                    .await?))
                    && ((equal(
                        world,
                        &end,
                        &call(world, "builtins:len", Args::new([remaining.clone()])).await?,
                    )
                    .await?)
                        || (equal(world, &item(world, &remaining, &end).await?, &text("\n"))
                            .await?))
                {
                    let [part_3, part_4] = unpack(
                        world,
                        &Val::tuple([
                            item(
                                world,
                                &remaining,
                                &slice(world, Val::None, at.clone(), Val::None).await?,
                            )
                            .await?,
                            item(
                                world,
                                &remaining,
                                &slice(world, end.clone(), Val::None, Val::None).await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?;
                    before = part_3;
                    after = part_4;
                    let [part_5, part_6] = unpack(
                        world,
                        &Val::tuple([
                            world
                                .call(&before, "rstrip", Args::new([text("\n")]))
                                .await?,
                            world
                                .call(&after, "lstrip", Args::new([text("\n")]))
                                .await?,
                        ]),
                    )
                    .await?;
                    prefix = part_5;
                    suffix = part_6;
                    separator = if world
                        .is_true(
                            &world
                                .call(&before, "endswith", Args::new([text("\n\n")]))
                                .await?,
                        )
                        .await?
                        || world
                            .is_true(
                                &world
                                    .call(&after, "startswith", Args::new([text("\n\n")]))
                                    .await?,
                            )
                            .await?
                    {
                        text("\n\n")
                    } else {
                        text("\n")
                    };
                    remaining = op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &prefix,
                            &if world.is_true(&prefix).await? && world.is_true(&suffix).await? {
                                separator.clone()
                            } else {
                                text("")
                            },
                        )
                        .await?,
                        &suffix,
                    )
                    .await?;
                    search_from = Val::Int(0);
                } else {
                    search_from = end.clone();
                }
            }
        }
        Ok(remaining.clone())
    })
}

/// `agent.history_commentary:_project_one`
fn project_one(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let enabled = locals.take("enabled");
        if (!equal(
            world,
            &world
                .call(&message, "get", Args::new([text("role")]))
                .await?,
            &text("assistant"),
        )
        .await?)
            || (equal(
                world,
                &world
                    .call(&message, "get", Args::new([text("display_kind")]))
                    .await?,
                &text("hidden"),
            )
            .await?)
        {
            return Ok(message.clone());
        }
        let raw = call(
            world,
            "agent.history_commentary:commentary_items",
            Args::new([message.clone()]),
        )
        .await?;
        if !world.is_true(&raw).await? {
            return Ok(message.clone());
        }
        let projected = call(world, "builtins:dict", Args::new([message.clone()])).await?;
        put_item(world, &projected, &text("display_commentary"), list(vec![])).await?;
        if world.is_true(&enabled).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &{
                                let first_4 = world
                                    .call(&message, "get", Args::new([text("display_metadata")]))
                                    .await?;
                                if world.is_true(&first_4).await? {
                                    first_4
                                } else {
                                    NewDict::default().done()
                                }
                            },
                            "get",
                            Args::new([world
                                .look_up("agent.history_commentary:COMMENTARY_WITHHELD")
                                .await?]),
                        )
                        .await?,
                )
                .await?)
        {
            let mut part = Val::None;
            put_item(
                world,
                &projected,
                &text("display_commentary"),
                list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &raw).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let text_ = thing_3;
                        if !(world
                            .is_true(&{
                                part = call(
                                    world,
                                    "agent.history_commentary:visible_commentary",
                                    Args::new([text_.clone()]),
                                )
                                .await?;
                                part.clone()
                            })
                            .await?)
                        {
                            continue;
                        }
                        all_1.push(part.clone());
                    }
                    all_1
                }),
            )
            .await?;
        }
        let reasoning = {
            let first_7 = world
                .call(&message, "get", Args::new([text("reasoning")]))
                .await?;
            if world.is_true(&first_7).await? {
                first_7
            } else {
                {
                    let first_6 = world
                        .call(&message, "get", Args::new([text("reasoning_content")]))
                        .await?;
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        {
                            let first_5 = world
                                .call(&message, "get", Args::new([text("reasoning_details")]))
                                .await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                text("")
                            }
                        }
                    }
                }
            }
        };
        if world
            .is_instance(&reasoning, &world.name("builtins:str")?)
            .await?
        {
            put_item(
                world,
                &projected,
                &text("display_reasoning"),
                call(
                    world,
                    "agent.history_commentary:_without_flattened_commentary",
                    Args::new([reasoning.clone(), raw.clone()]),
                )
                .await?,
            )
            .await?;
        }
        let content = world
            .call(
                &message,
                "get",
                Args::new([
                    text("display_content"),
                    world
                        .call(
                            &message,
                            "get",
                            Args::new([
                                text("content"),
                                world
                                    .call(&message, "get", Args::new([text("text")]))
                                    .await?,
                            ]),
                        )
                        .await?,
                ]),
            )
            .await?;
        if world
            .is_instance(&content, &world.name("builtins:str")?)
            .await?
            && {
                let mut found_12 = false;
                let mut each_14 = Each::of(world, &raw).await?;
                'search_13: while let Some(thing_15) = each_14.next(world).await? {
                    let text_ = thing_15;
                    if (contains(world, &content, &text_).await?) {
                        found_12 = true;
                        break 'search_13;
                    }
                }
                found_12
            }
        {
            let finals = call(
                world,
                "agent.history_commentary:_final_items",
                Args::new([message.clone()]),
            )
            .await?;
            if !(world.is_true(&finals).await?
                && (equal(
                    world,
                    &world.call(&content, "strip", Args::default()).await?,
                    &world
                        .call(&text("\n"), "join", Args::new([finals.clone()]))
                        .await?,
                )
                .await?))
            {
                put_item(
                    world,
                    &projected,
                    &text("display_content"),
                    call(
                        world,
                        "agent.history_commentary:visible_commentary",
                        Args::new([content.clone()]),
                    )
                    .await?,
                )
                .await?;
                if {
                    let mut found_8 = false;
                    let mut each_10 = Each::of(world, &raw).await?;
                    'search_9: while let Some(thing_11) = each_10.next(world).await? {
                        let text_ = thing_11;
                        if (world
                            .is_true(
                                &world
                                    .call(&content, "startswith", Args::new([text_.clone()]))
                                    .await?,
                            )
                            .await?)
                        {
                            found_8 = true;
                            break 'search_9;
                        }
                    }
                    found_8
                } {
                    put_item(world, &projected, &text("display_commentary"), list(vec![])).await?;
                }
            }
        }
        Ok(projected.clone())
    })
}

/// `agent.history_commentary:project_history_commentary`
fn project_history_commentary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        let home = locals.take("home");
        if !({
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &messages).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let message = thing_4;
                if (world
                    .is_instance(&message, &world.name("builtins:dict")?)
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(&message, "get", Args::new([text("codex_message_items")]))
                                .await?,
                        )
                        .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }) {
            return Ok(messages.clone());
        }
        let scope_5 = call(
            world,
            "agent.history_commentary:_owning_home",
            Args::new([home.clone()]),
        )
        .await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            let load_config = world.look_up("hermes_cli.config:load_config").await?;
            let mut enabled = Val::None;
            let mut done_7 = block(async {
                let display = {
                    let first_8 = world
                        .call(
                            &world
                                .call(&load_config, "__call__", Args::default())
                                .await?,
                            "get",
                            Args::new([text("display")]),
                        )
                        .await?;
                    if world.is_true(&first_8).await? {
                        first_8
                    } else {
                        NewDict::default().done()
                    }
                };
                enabled = {
                    let first_9 = call(
                        world,
                        "agent.history_commentary:is_truthy_value",
                        Args::new([world
                            .call(&display, "get", Args::new([text("show_commentary")]))
                            .await?])
                        .with("default", Val::Bool(true)),
                    )
                    .await?;
                    if world.is_true(&first_9).await? {
                        call(
                            world,
                            "agent.history_commentary:is_truthy_value",
                            Args::new([world
                                .call(
                                    &display,
                                    "get",
                                    Args::new([text("interim_assistant_messages")]),
                                )
                                .await?])
                            .with("default", Val::Bool(true)),
                        )
                        .await?
                    } else {
                        first_9
                    }
                };
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_10) = &done_7 {
                let error_10 = error_10.clone();
                if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                    done_7 = block(async {
                        enabled = Val::Bool(false);
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_7? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            return Ok(Flow::Return(list({
                let mut all_11 = Vec::new();
                let mut each_12 = Each::of(world, &messages).await?;
                while let Some(thing_13) = each_12.next(world).await? {
                    let message = thing_13;
                    all_11.push(
                        if world
                            .is_instance(&message, &world.name("builtins:dict")?)
                            .await?
                        {
                            call(
                                world,
                                "agent.history_commentary:_project_one",
                                Args::new([message.clone()]).with("enabled", enabled.clone()),
                            )
                            .await?
                        } else {
                            message.clone()
                        },
                    );
                }
                all_11
            })));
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

pub(super) static NAMES: Names = &[
    code!("agent.history_commentary:_owning_home", owning_home),
    code!(
        "agent.history_commentary:visible_commentary",
        visible_commentary
    ),
    code!(
        "agent.history_commentary:_phase_message_items",
        phase_message_items
    ),
    code!(
        "agent.history_commentary:commentary_items",
        commentary_items
    ),
    code!("agent.history_commentary:_final_items", final_items),
    code!(
        "agent.history_commentary:_without_flattened_commentary",
        without_flattened_commentary
    ),
    code!("agent.history_commentary:_project_one", project_one),
    code!(
        "agent.history_commentary:project_history_commentary",
        project_history_commentary
    ),
];
