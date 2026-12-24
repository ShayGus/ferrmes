//! `plugins.platforms.telegram.rich_parts` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.rich_parts:rich_part_count`
fn rich_part_count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let content = locals.take("content");
        let metadata = locals.take("metadata");
        if world
            .is_true(
                &world
                    .call(
                        &adapter,
                        "_should_attempt_rich",
                        Args::new([content.clone()]).with("metadata", metadata.clone()),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Int(1));
        }
        if world
            .is_true(
                &world
                    .call(
                        &{
                            let first_1 = metadata.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("expect_edits")]),
                    )
                    .await?,
            )
            .await?
            || !(world
                .is_true(
                    &world
                        .call(
                            &adapter,
                            "_needs_rich_rendering",
                            Args::new([content.clone()]),
                        )
                        .await?,
                )
                .await?)
            || !(world
                .is_true(
                    &world
                        .call(&adapter, "_rich_delivery_enabled", Args::default())
                        .await?,
                )
                .await?)
            || world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            adapter.clone(),
                            text("_rich_send_disabled"),
                            Val::Bool(false),
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let parts = call(
            world,
            "plugins.platforms.telegram.rich_parts:_fitting_parts",
            Args::new([adapter.clone(), content.clone()]),
        )
        .await?;
        Ok(
            if world.is_true(&parts).await? && {
                let mut found_2 = true;
                let mut each_4 = Each::of(world, &parts).await?;
                'search_3: while let Some(thing_5) = each_4.next(world).await? {
                    let part = thing_5;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &adapter,
                                    "_rich_content_ok",
                                    Args::new([part.clone()]).with("check_size", Val::Bool(false)),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        found_2 = false;
                        break 'search_3;
                    }
                }
                found_2
            } {
                call(world, "builtins:len", Args::new([parts.clone()])).await?
            } else {
                Val::None
            },
        )
    })
}

/// `plugins.platforms.telegram.rich_parts:send_rich_parts`
fn send_rich_parts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let chat_id = locals.take("chat_id");
        let content = locals.take("content");
        let mut reply_to = locals.take("reply_to");
        let metadata = locals.take("metadata");
        if world
            .is_true(
                &world
                    .call(
                        &adapter,
                        "_should_attempt_rich",
                        Args::new([content.clone()]).with("metadata", metadata.clone()),
                    )
                    .await?,
            )
            .await?
        {
            return world
                .wait(
                    world
                        .call(
                            &adapter,
                            "_try_send_rich",
                            Args::new([
                                chat_id.clone(),
                                content.clone(),
                                reply_to.clone(),
                                metadata.clone(),
                            ]),
                        )
                        .await?,
                )
                .await;
        }
        if world
            .is_true(
                &world
                    .call(
                        &{
                            let first_1 = metadata.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("expect_edits")]),
                    )
                    .await?,
            )
            .await?
            || !(world
                .is_true(
                    &world
                        .call(
                            &adapter,
                            "_needs_rich_rendering",
                            Args::new([content.clone()]),
                        )
                        .await?,
                )
                .await?)
            || !(world
                .is_true(
                    &world
                        .call(&adapter, "_rich_delivery_enabled", Args::default())
                        .await?,
                )
                .await?)
            || world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            adapter.clone(),
                            text("_rich_send_disabled"),
                            Val::Bool(false),
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let parts = call(
            world,
            "plugins.platforms.telegram.rich_parts:_fitting_parts",
            Args::new([adapter.clone(), content.clone()]),
        )
        .await?;
        if parts.is_none()
            || !({
                let mut found_2 = true;
                let mut each_4 = Each::of(world, &parts).await?;
                'search_3: while let Some(thing_5) = each_4.next(world).await? {
                    let part = thing_5;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &adapter,
                                    "_rich_content_ok",
                                    Args::new([part.clone()]).with("check_size", Val::Bool(false)),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        found_2 = false;
                        break 'search_3;
                    }
                }
                found_2
            })
        {
            return Ok(Val::None);
        }
        let split_reply_anchor = world
            .look_up("plugins.platforms.telegram.telegram_split:split_reply_anchor")
            .await?;
        let sent = list(vec![]);
        reply_to = world
            .call(
                &split_reply_anchor,
                "__call__",
                Args::new([
                    adapter.clone(),
                    chat_id.clone(),
                    reply_to.clone(),
                    metadata.clone(),
                    call(world, "builtins:len", Args::new([parts.clone()])).await?,
                ]),
            )
            .await?;
        let result = world
            .wait(
                call(
                    world,
                    "plugins.platforms.telegram.rich_parts:_deliver_parts",
                    Args::new([
                        adapter.clone(),
                        chat_id.clone(),
                        parts.clone(),
                        sent.clone(),
                        reply_to.clone(),
                        metadata.clone(),
                        call(world, "builtins:len", Args::new([parts.clone()])).await?,
                    ])
                    .with("whole", content.clone()),
                )
                .await?,
            )
            .await?;
        if !result.is_none()
            && !(world.is_true(&world.get(&result, "success").await?).await?)
            && world.is_true(&sent).await?
        {
            return call(
                world,
                "plugins.platforms.telegram.rich_parts:_with_delivered_prefix",
                Args::new([result.clone(), content.clone(), parts.clone(), sent.clone()]),
            )
            .await;
        }
        Ok(result.clone())
    })
}

/// `plugins.platforms.telegram.rich_parts:resume_rich_parts`
fn resume_rich_parts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let chat_id = locals.take("chat_id");
        let result = locals.take("result");
        let metadata = locals.take("metadata");
        let flood_cap_result = world
            .look_up("plugins.platforms.telegram.adapter:_flood_cap_result")
            .await?;
        let raw = world.get(&result, "raw_response").await?;
        let rest = call(
            world,
            "builtins:list",
            Args::new([item(world, &raw, &text("undelivered_rich_parts")).await?]),
        )
        .await?;
        let sent = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &{
                let first_4 = world
                    .call(&raw, "get", Args::new([text("delivered_message_ids")]))
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    Val::tuple([])
                }
            })
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let i = thing_3;
                all_1.push(
                    call(
                        world,
                        "plugins.platforms.telegram.rich_parts:SendResult",
                        Args::default().with("success", Val::Bool(true)).with(
                            "message_id",
                            call(world, "builtins:str", Args::new([i.clone()])).await?,
                        ),
                    )
                    .await?,
                );
            }
            all_1
        });
        let total = op(
            world,
            Op::Add,
            &call(world, "builtins:len", Args::new([sent.clone()])).await?,
            &call(world, "builtins:len", Args::new([rest.clone()])).await?,
        )
        .await?;
        let scope_5 = world
            .call(&adapter, "_chat_send_lock", Args::new([chat_id.clone()]))
            .await?;
        enter_async(world, &scope_5).await?;
        let done_6 = block(async {
            let cooldown = world
                .call(
                    &adapter,
                    "_send_flood_cooldown_remaining",
                    Args::new([chat_id.clone()]),
                )
                .await?;
            if !cooldown.is_none() {
                return Ok(Flow::Return(
                    call(
                        world,
                        "plugins.platforms.telegram.rich_parts:_partial_failure",
                        Args::new([
                            world
                                .call(&flood_cap_result, "__call__", Args::new([cooldown.clone()]))
                                .await?,
                            sent.clone(),
                            total.clone(),
                        ])
                        .with("rest", rest.clone()),
                    )
                    .await?,
                ));
            }
            let delivered = world
                .wait(
                    call(
                        world,
                        "plugins.platforms.telegram.rich_parts:_deliver_parts",
                        Args::new([
                            adapter.clone(),
                            chat_id.clone(),
                            rest.clone(),
                            sent.clone(),
                            Val::None,
                            metadata.clone(),
                            total.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?;
            return Ok(Flow::Return(if !delivered.is_none() {
                delivered.clone()
            } else {
                call(
                    world,
                    "plugins.platforms.telegram.rich_parts:SendResult",
                    Args::default()
                        .with("success", Val::Bool(false))
                        .with("error", text("rich_parts_empty")),
                )
                .await?
            }));
        })
        .await;
        match leave_async(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.rich_parts:edit_rich_parts`
fn edit_rich_parts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let chat_id = locals.take("chat_id");
        let message_id = locals.take("message_id");
        let content = locals.take("content");
        let metadata = locals.take("metadata");
        if world
            .is_true(
                &world
                    .call(&adapter, "_rich_eligible", Args::new([content.clone()]))
                    .await?,
            )
            .await?
        {
            return world
                .wait(
                    world
                        .call(
                            &adapter,
                            "_try_edit_rich",
                            Args::new([chat_id.clone(), message_id.clone(), content.clone()])
                                .with("metadata", metadata.clone()),
                        )
                        .await?,
                )
                .await;
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &adapter,
                        "_needs_rich_rendering",
                        Args::new([content.clone()]),
                    )
                    .await?,
            )
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(&adapter, "_rich_delivery_enabled", Args::default())
                        .await?,
                )
                .await?)
            || world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            adapter.clone(),
                            text("_rich_send_disabled"),
                            Val::Bool(false),
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let parts = call(
            world,
            "plugins.platforms.telegram.rich_parts:_fitting_parts",
            Args::new([adapter.clone(), content.clone()]),
        )
        .await?;
        if !world.is_true(&parts).await?
            || !({
                let mut found_1 = true;
                let mut each_3 = Each::of(world, &parts).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let part_2 = thing_4;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &adapter,
                                    "_rich_content_ok",
                                    Args::new([part_2.clone()])
                                        .with("check_size", Val::Bool(false)),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        found_1 = false;
                        break 'search_2;
                    }
                }
                found_1
            })
        {
            return Ok(Val::None);
        }
        let first = world
            .wait(
                world
                    .call(
                        &adapter,
                        "_try_edit_rich",
                        Args::new([
                            chat_id.clone(),
                            message_id.clone(),
                            item(world, &parts, &Val::Int(0)).await?,
                        ])
                        .with("metadata", metadata.clone()),
                    )
                    .await?,
            )
            .await?;
        if first.is_none() || !(world.is_true(&world.get(&first, "success").await?).await?) {
            return Ok(first.clone());
        }
        let sent = list(vec![
            call(
                world,
                "plugins.platforms.telegram.rich_parts:SendResult",
                Args::default().with("success", Val::Bool(true)).with(
                    "message_id",
                    call(world, "builtins:str", Args::new([message_id.clone()])).await?,
                ),
            )
            .await?,
        ]);
        let mut tail = Val::None;
        let mut ids = Val::None;
        let mut prefix = Val::None;
        let mut raw = Val::None;
        let mut failure = Val::None;
        let mut in_flight = Val::None;
        let mut each_5 = Each::of(
            world,
            &item(
                world,
                &parts,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let part = thing_6;
            let previous_id = world
                .get(&item(world, &sent, &Val::Int(-1)).await?, "message_id")
                .await?;
            let mut outcome = world
                .wait(
                    world
                        .call(
                            &adapter,
                            "_try_send_rich",
                            Args::new([
                                chat_id.clone(),
                                part.clone(),
                                previous_id.clone(),
                                metadata.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?;
            if outcome.is_none() {
                tail = world
                    .wait(
                        call(
                            world,
                            "plugins.platforms.telegram.rich_parts:_send_legacy_tail",
                            Args::new([
                                adapter.clone(),
                                chat_id.clone(),
                                item(
                                    world,
                                    &parts,
                                    &slice(
                                        world,
                                        call(world, "builtins:len", Args::new([sent.clone()]))
                                            .await?,
                                        Val::None,
                                        Val::None,
                                    )
                                    .await?,
                                )
                                .await?,
                                sent.clone(),
                                metadata.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?;
                if world.is_true(&world.get(&tail, "success").await?).await? {
                    ids = list({
                        let mut all_7 = Vec::new();
                        let mut each_8 = Each::of(
                            world,
                            &item(
                                world,
                                &world.get(&tail, "raw_response").await?,
                                &text("message_ids"),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let i = thing_9;
                            all_7.push(call(world, "builtins:str", Args::new([i.clone()])).await?);
                        }
                        all_7
                    });
                    return call(
                        world,
                        "plugins.platforms.telegram.rich_parts:SendResult",
                        Args::default()
                            .with("success", Val::Bool(true))
                            .with("message_id", item(world, &ids, &Val::Int(-1)).await?)
                            .with(
                                "continuation_message_ids",
                                call(
                                    world,
                                    "builtins:tuple",
                                    Args::new([item(
                                        world,
                                        &ids,
                                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                                    )
                                    .await?]),
                                )
                                .await?,
                            )
                            .with("raw_response", {
                                let new_10 = NewDict::default();
                                new_10.put(text("message_ids"), ids.clone());
                                new_10.done()
                            }),
                    )
                    .await;
                }
                prefix = world
                    .call(
                        &world
                            .look_up("plugins.platforms.telegram.rich_parts:_BLOCK_SEPARATOR")
                            .await?,
                        "join",
                        Args::new([item(
                            world,
                            &parts,
                            &slice(
                                world,
                                Val::None,
                                call(world, "builtins:len", Args::new([sent.clone()])).await?,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?]),
                    )
                    .await?;
                raw = if world
                    .is_instance(
                        &world.get(&tail, "raw_response").await?,
                        &world.name("builtins:dict")?,
                    )
                    .await?
                {
                    world.get(&tail, "raw_response").await?
                } else {
                    NewDict::default().done()
                };
                if (equal(
                    world,
                    &world
                        .call(&raw, "get", Args::new([text("delivered_chunks")]))
                        .await?,
                    &call(world, "builtins:len", Args::new([sent.clone()])).await?,
                )
                .await?)
                    && world
                        .is_true(
                            &world
                                .call(&content, "startswith", Args::new([prefix.clone()]))
                                .await?,
                        )
                        .await?
                {
                    put_item(world, &raw, &text("delivered_prefix"), prefix.clone()).await?;
                }
                return Ok(tail.clone());
            }
            if !(world
                .is_true(&world.get(&outcome, "success").await?)
                .await?)
                || (world.get(&outcome, "message_id").await?.is_none())
            {
                if !outcome.is_none()
                    && world
                        .is_true(&world.get(&outcome, "success").await?)
                        .await?
                {
                    outcome = call(
                        world,
                        "plugins.platforms.telegram.rich_parts:SendResult",
                        Args::default()
                            .with("success", Val::Bool(false))
                            .with("error", text("rich_part_missing_message_id"))
                            .with("retryable", Val::Bool(false)),
                    )
                    .await?;
                }
                failure = call(
                    world,
                    "plugins.platforms.telegram.rich_parts:_partial_failure",
                    Args::new([
                        outcome.clone(),
                        sent.clone(),
                        call(world, "builtins:len", Args::new([parts.clone()])).await?,
                    ]),
                )
                .await?;
                in_flight = call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &world.get(&failure, "raw_response").await?,
                            "get",
                            Args::new([text("delivery_uncertain")]),
                        )
                        .await?]),
                )
                .await?;
                prefix = world
                    .call(
                        &world
                            .look_up("plugins.platforms.telegram.rich_parts:_BLOCK_SEPARATOR")
                            .await?,
                        "join",
                        Args::new([item(
                            world,
                            &parts,
                            &slice(
                                world,
                                Val::None,
                                op(
                                    world,
                                    Op::Add,
                                    &call(world, "builtins:len", Args::new([sent.clone()])).await?,
                                    &in_flight,
                                )
                                .await?,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?]),
                    )
                    .await?;
                if world
                    .is_true(
                        &world
                            .call(&content, "startswith", Args::new([prefix.clone()]))
                            .await?,
                    )
                    .await?
                {
                    let new_11 = prefix.clone();
                    put_item(
                        world,
                        &world.get(&failure, "raw_response").await?,
                        &text("delivered_prefix"),
                        new_11,
                    )
                    .await?;
                }
                return Ok(failure.clone());
            }
            world
                .call(&sent, "append", Args::new([outcome.clone()]))
                .await?;
        }
        call(
            world,
            "plugins.platforms.telegram.rich_parts:SendResult",
            Args::default()
                .with("success", Val::Bool(true))
                .with(
                    "message_id",
                    world
                        .get(&item(world, &sent, &Val::Int(-1)).await?, "message_id")
                        .await?,
                )
                .with(
                    "continuation_message_ids",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_12 = Vec::new();
                            let mut each_13 = Each::of(
                                world,
                                &item(
                                    world,
                                    &sent,
                                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                                )
                                .await?,
                            )
                            .await?;
                            while let Some(thing_14) = each_13.next(world).await? {
                                let r = thing_14;
                                all_12.push(
                                    call(
                                        world,
                                        "builtins:str",
                                        Args::new([world.get(&r, "message_id").await?]),
                                    )
                                    .await?,
                                );
                            }
                            all_12
                        })]),
                    )
                    .await?,
                )
                .with("raw_response", {
                    let new_15 = NewDict::default();
                    new_15.put(
                        text("message_ids"),
                        list({
                            let mut all_16 = Vec::new();
                            let mut each_17 = Each::of(world, &sent).await?;
                            while let Some(thing_18) = each_17.next(world).await? {
                                let r = thing_18;
                                all_16.push(
                                    call(
                                        world,
                                        "builtins:str",
                                        Args::new([world.get(&r, "message_id").await?]),
                                    )
                                    .await?,
                                );
                            }
                            all_16
                        }),
                    );
                    new_15.done()
                }),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.telegram.rich_parts:rich_part_count",
        rich_part_count
    ),
    code!(
        "plugins.platforms.telegram.rich_parts:send_rich_parts",
        send_rich_parts
    ),
    code!(
        "plugins.platforms.telegram.rich_parts:resume_rich_parts",
        resume_rich_parts
    ),
    code!(
        "plugins.platforms.telegram.rich_parts:edit_rich_parts",
        edit_rich_parts
    ),
];
