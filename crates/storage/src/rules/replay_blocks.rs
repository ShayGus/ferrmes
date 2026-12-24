//! `session_rules.replay_blocks` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.replay_blocks:<lambda>:12`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let b = locals.take("b");
        Ok(Val::Bool(
            equal(
                world,
                &world.call(&b, "get", Args::new([text("type")])).await?,
                &text("text"),
            )
            .await?,
        ))
    })
}

/// `session_rules.replay_blocks:<lambda>:12:2`
fn lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let text_ = locals.take("text");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("type"), text("text"));
            new_1.put(text("text"), text_.clone());
            new_1.done()
        })
    })
}

/// `session_rules.replay_blocks:<lambda>:13`
fn lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let b = locals.take("b");
        Ok(Val::Bool(
            equal(
                world,
                &world.call(&b, "get", Args::new([text("type")])).await?,
                &text("tool_use"),
            )
            .await?,
        ))
    })
}

/// `session_rules.replay_blocks:<lambda>:16`
fn lambda_4(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let b = locals.take("b");
        Ok(Val::Bool(contains(world, &b, &text("text")).await?))
    })
}

/// `session_rules.replay_blocks:<lambda>:16:2`
fn lambda_5(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let text_ = locals.take("text");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("text"), text_.clone());
            new_1.done()
        })
    })
}

/// `session_rules.replay_blocks:<lambda>:16:3`
fn lambda_6(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let b = locals.take("b");
        Ok(Val::Bool(contains(world, &b, &text("toolUse")).await?))
    })
}

/// `session_rules.replay_blocks:resync_ordered_sidecar`
fn resync_ordered_sidecar(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let blocks = locals.take("blocks");
        let text_ = locals.take("text");
        let spec = locals.take("spec");
        let [part_1, part_2, part_3] = unpack(world, &spec).await?;
        let is_text = part_1;
        let make_text = part_2;
        let is_tool = part_3;
        let [part_4, part_5] = unpack(world, &Val::tuple([list(vec![]), Val::None])).await?;
        let kept = part_4;
        let mut slot = part_5;
        let mut each_6 = Each::of(world, &blocks).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let block_ = thing_7;
            if world
                .is_instance(&block_, &world.name("builtins:dict")?)
                .await?
                && world
                    .is_true(
                        &world
                            .call(&is_text, "__call__", Args::new([block_.clone()]))
                            .await?,
                    )
                    .await?
            {
                slot = if slot.is_none() {
                    call(world, "builtins:len", Args::new([kept.clone()])).await?
                } else {
                    slot.clone()
                };
                continue;
            }
            world
                .call(&kept, "append", Args::new([block_.clone()]))
                .await?;
        }
        if slot.is_none() {
            slot = {
                let mut found_8 = None;
                let mut each_10 = Each::of(
                    world,
                    &call(world, "builtins:enumerate", Args::new([kept.clone()])).await?,
                )
                .await?;
                'search_9: while let Some(thing_11) = each_10.next(world).await? {
                    let [part_12, part_13] = unpack(world, &thing_11).await?;
                    let i = part_12;
                    let b = part_13;
                    if !(world.is_instance(&b, &world.name("builtins:dict")?).await?
                        && world
                            .is_true(
                                &world
                                    .call(&is_tool, "__call__", Args::new([b.clone()]))
                                    .await?,
                            )
                            .await?)
                    {
                        continue;
                    }
                    found_8 = Some(i.clone());
                    break 'search_9;
                }
                match found_8 {
                    Some(found_8) => found_8,
                    None => call(world, "builtins:len", Args::new([kept.clone()])).await?,
                }
            };
        }
        if world.is_true(&text_).await? {
            world
                .call(
                    &kept,
                    "insert",
                    Args::new([
                        slot.clone(),
                        world
                            .call(&make_text, "__call__", Args::new([text_.clone()]))
                            .await?,
                    ]),
                )
                .await?;
        }
        Ok(kept.clone())
    })
}

/// `session_rules.replay_blocks:carry_into_ordered_sidecar`
fn carry_into_ordered_sidecar(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let blocks = locals.shared("blocks");
        let prefix = locals.take("prefix");
        let suffix = locals.take("suffix");
        let spec = locals.take("spec");
        let [part_1, part_2, part_3] = unpack(world, &spec).await?;
        let is_text = part_1;
        let make_text = part_2;
        let is_tool = part_3;
        let [part_4, part_5] = unpack(
            world,
            &Val::tuple([
                call(world, "builtins:list", Args::new([blocks.get()])).await?,
                call(
                    world,
                    "builtins:set",
                    Args::new([world
                        .call(&make_text, "__call__", Args::new([text("")]))
                        .await?]),
                )
                .await?,
            ]),
        )
        .await?;
        blocks.set(part_4);
        let plain_keys = Shared::of(part_5);
        let texts = list({
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([blocks.get()])).await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                let i = part_9;
                let b = part_10;
                if !(world.is_instance(&b, &world.name("builtins:dict")?).await?
                    && world
                        .is_true(
                            &world
                                .call(&is_text, "__call__", Args::new([b.clone()]))
                                .await?,
                        )
                        .await?)
                {
                    continue;
                }
                all_6.push(i.clone());
            }
            all_6
        });
        if !world.is_true(&texts).await? {
            let slot = {
                let mut found_11 = None;
                let mut each_13 = Each::of(
                    world,
                    &call(world, "builtins:enumerate", Args::new([blocks.get()])).await?,
                )
                .await?;
                'search_12: while let Some(thing_14) = each_13.next(world).await? {
                    let [part_15, part_16] = unpack(world, &thing_14).await?;
                    let i = part_15;
                    let b = part_16;
                    if !(world.is_instance(&b, &world.name("builtins:dict")?).await?
                        && world
                            .is_true(
                                &world
                                    .call(&is_tool, "__call__", Args::new([b.clone()]))
                                    .await?,
                            )
                            .await?)
                    {
                        continue;
                    }
                    found_11 = Some(i.clone());
                    break 'search_12;
                }
                match found_11 {
                    Some(found_11) => found_11,
                    None => call(world, "builtins:len", Args::new([blocks.get()])).await?,
                }
            };
            return Ok(
                if world
                    .is_true(&op(world, Op::Add, &prefix, &suffix).await?)
                    .await?
                {
                    op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &item(
                                world,
                                &blocks.get(),
                                &slice(world, Val::None, slot.clone(), Val::None).await?,
                            )
                            .await?,
                            &list(vec![
                                world
                                    .call(
                                        &make_text,
                                        "__call__",
                                        Args::new([op(world, Op::Add, &prefix, &suffix).await?]),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?,
                        &item(
                            world,
                            &blocks.get(),
                            &slice(world, slot.clone(), Val::None, Val::None).await?,
                        )
                        .await?,
                    )
                    .await?
                } else {
                    blocks.get()
                },
            );
        }
        let plain = world.closure(
            "session_rules.replay_blocks:carry_into_ordered_sidecar.<locals>.plain",
            &[],
            carry_into_ordered_sidecar_plain,
            vec![Param {
                name: "i",
                kind: "",
                default: None,
            }],
            &[("blocks", &blocks), ("plain_keys", &plain_keys)],
        );
        if world.is_true(&suffix).await? {
            let last = item(world, &texts, &Val::Int(-1)).await?;
            if world
                .is_true(
                    &world
                        .call(&plain, "__call__", Args::new([last.clone()]))
                        .await?,
                )
                .await?
            {
                let new_17 = world
                    .call(
                        &make_text,
                        "__call__",
                        Args::new([op(
                            world,
                            Op::Add,
                            &item(
                                world,
                                &item(world, &blocks.get(), &last).await?,
                                &text("text"),
                            )
                            .await?,
                            &suffix,
                        )
                        .await?]),
                    )
                    .await?;
                put_item(world, &blocks.get(), &last, new_17).await?;
            } else {
                world
                    .call(
                        &blocks.get(),
                        "insert",
                        Args::new([
                            op(world, Op::Add, &last, &Val::Int(1)).await?,
                            world
                                .call(&make_text, "__call__", Args::new([suffix.clone()]))
                                .await?,
                        ]),
                    )
                    .await?;
            }
        }
        if world.is_true(&prefix).await? {
            let first = item(world, &texts, &Val::Int(0)).await?;
            if world
                .is_true(
                    &world
                        .call(&plain, "__call__", Args::new([first.clone()]))
                        .await?,
                )
                .await?
            {
                let new_18 = world
                    .call(
                        &make_text,
                        "__call__",
                        Args::new([op(
                            world,
                            Op::Add,
                            &prefix,
                            &item(
                                world,
                                &item(world, &blocks.get(), &first).await?,
                                &text("text"),
                            )
                            .await?,
                        )
                        .await?]),
                    )
                    .await?;
                put_item(world, &blocks.get(), &first, new_18).await?;
            } else {
                world
                    .call(
                        &blocks.get(),
                        "insert",
                        Args::new([
                            first.clone(),
                            world
                                .call(&make_text, "__call__", Args::new([prefix.clone()]))
                                .await?,
                        ]),
                    )
                    .await?;
            }
        }
        Ok(blocks.get())
    })
}

/// `session_rules.replay_blocks:carry_into_ordered_sidecar.<locals>.plain`
fn carry_into_ordered_sidecar_plain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let i = locals.take("i");
        let blocks = locals.shared("blocks");
        let plain_keys = locals.shared("plain_keys");
        Ok({
            let first_1 = Val::Bool(
                ordered(
                    world,
                    &call(
                        world,
                        "builtins:set",
                        Args::new([item(world, &blocks.get(), &i).await?]),
                    )
                    .await?,
                    &plain_keys.get(),
                    std::cmp::Ordering::is_le,
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(
                    world
                        .is_instance(
                            &world
                                .call(
                                    &item(world, &blocks.get(), &i).await?,
                                    "get",
                                    Args::new([text("text")]),
                                )
                                .await?,
                            &world.name("builtins:str")?,
                        )
                        .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `session_rules.replay_blocks:carry_into_codex_items`
fn carry_into_codex_items(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let items = locals.take("items");
        let prefix = locals.take("prefix");
        let suffix = locals.take("suffix");
        let text_parts = world.closure(
            "session_rules.replay_blocks:carry_into_codex_items.<locals>.text_parts",
            &[],
            carry_into_codex_items_text_parts,
            vec![Param {
                name: "item",
                kind: "",
                default: None,
            }],
            &[],
        );
        let carriers = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([items.clone()])).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let i = part_4;
                let item_ = part_5;
                if !(world
                    .is_true(
                        &world
                            .call(&text_parts, "__call__", Args::new([item_.clone()]))
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_1.push(i.clone());
            }
            all_1
        });
        if !world.is_true(&carriers).await? {
            return Ok(Val::None);
        }
        let out = call(world, "builtins:list", Args::new([items.clone()])).await?;
        let mut each_6 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([
                    item(world, &carriers, &Val::Int(0)).await?,
                    prefix.clone(),
                    Val::Bool(true),
                ]),
                Val::tuple([
                    item(world, &carriers, &Val::Int(-1)).await?,
                    suffix.clone(),
                    Val::Bool(false),
                ]),
            ]),
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let [part_8, part_9, part_10] = unpack(world, &thing_7).await?;
            let idx = part_8;
            let text_ = part_9;
            let at_start = part_10;
            if !world.is_true(&text_).await? {
                continue;
            }
            let parts = call(
                world,
                "builtins:list",
                Args::new([item(world, &item(world, &out, &idx).await?, &text("content")).await?]),
            )
            .await?;
            let j = item(
                world,
                &world
                    .call(
                        &text_parts,
                        "__call__",
                        Args::new([item(world, &out, &idx).await?]),
                    )
                    .await?,
                &if world.is_true(&at_start).await? {
                    Val::Int(0)
                } else {
                    Val::Int(-1)
                },
            )
            .await?;
            put_item(world, &parts, &j, {
                let new_11 = NewDict::default();
                new_11.all(&item(world, &parts, &j).await?, world).await?;
                new_11.put(
                    text("text"),
                    if world.is_true(&at_start).await? {
                        op(
                            world,
                            Op::Add,
                            &text_,
                            &item(world, &item(world, &parts, &j).await?, &text("text")).await?,
                        )
                        .await?
                    } else {
                        op(
                            world,
                            Op::Add,
                            &item(world, &item(world, &parts, &j).await?, &text("text")).await?,
                            &text_,
                        )
                        .await?
                    },
                );
                new_11.done()
            })
            .await?;
            put_item(
                world,
                &out,
                &idx,
                op(
                    world,
                    Op::Or,
                    &{
                        let new_12 = NewDict::default();
                        let mut each_13 = Each::of(
                            world,
                            &world
                                .call(&item(world, &out, &idx).await?, "items", Args::default())
                                .await?,
                        )
                        .await?;
                        while let Some(thing_14) = each_13.next(world).await? {
                            let [part_15, part_16] = unpack(world, &thing_14).await?;
                            let k = part_15;
                            let v = part_16;
                            if !(!equal(world, &k, &text("id")).await?) {
                                continue;
                            }
                            new_12.put(k.clone(), v.clone());
                        }
                        new_12.done()
                    },
                    &{
                        let new_17 = NewDict::default();
                        new_17.put(text("content"), parts.clone());
                        new_17.done()
                    },
                )
                .await?,
            )
            .await?;
        }
        Ok(out.clone())
    })
}

/// `session_rules.replay_blocks:carry_into_codex_items.<locals>.text_parts`
fn carry_into_codex_items_text_parts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let item_ = locals.take("item");
        if !(world
            .is_instance(&item_, &world.name("builtins:dict")?)
            .await?
            && (equal(
                world,
                &world.call(&item_, "get", Args::new([text("type")])).await?,
                &text("message"),
            )
            .await?)
            && (equal(
                world,
                &world.call(&item_, "get", Args::new([text("role")])).await?,
                &text("assistant"),
            )
            .await?))
        {
            return Ok(list(vec![]));
        }
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:enumerate",
                    Args::new([{
                        let first_4 = world
                            .call(&item_, "get", Args::new([text("content")]))
                            .await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            list(vec![])
                        }
                    }]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_3).await?;
                let j = part_5;
                let p = part_6;
                if !(world.is_instance(&p, &world.name("builtins:dict")?).await?
                    && (contains(
                        world,
                        &Val::tuple([text("output_text"), text("text")]),
                        &world.call(&p, "get", Args::new([text("type")])).await?,
                    )
                    .await?)
                    && world
                        .is_instance(
                            &world.call(&p, "get", Args::new([text("text")])).await?,
                            &world.name("builtins:str")?,
                        )
                        .await?)
                {
                    continue;
                }
                all_1.push(j.clone());
            }
            all_1
        }))
    })
}

pub(super) static NAMES: Names = &[
    code!("session_rules.replay_blocks:<lambda>:12", lambda),
    code!("session_rules.replay_blocks:<lambda>:12:2", lambda_2),
    code!("session_rules.replay_blocks:<lambda>:13", lambda_3),
    code!("session_rules.replay_blocks:<lambda>:16", lambda_4),
    code!("session_rules.replay_blocks:<lambda>:16:2", lambda_5),
    code!("session_rules.replay_blocks:<lambda>:16:3", lambda_6),
    code!(
        "session_rules.replay_blocks:resync_ordered_sidecar",
        resync_ordered_sidecar
    ),
    code!(
        "session_rules.replay_blocks:carry_into_ordered_sidecar",
        carry_into_ordered_sidecar
    ),
    code!(
        "session_rules.replay_blocks:carry_into_ordered_sidecar.<locals>.plain",
        carry_into_ordered_sidecar_plain
    ),
    code!(
        "session_rules.replay_blocks:carry_into_codex_items",
        carry_into_codex_items
    ),
    code!(
        "session_rules.replay_blocks:carry_into_codex_items.<locals>.text_parts",
        carry_into_codex_items_text_parts
    ),
];
