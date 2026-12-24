//! `persistence.conversation.messages` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.conversation.messages:_live_or_column`
fn live_or_column(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let live_key = locals.take("live_key");
        let column = locals.take("column");
        Ok(if contains(world, &message, &live_key).await? {
            world
                .call(&message, "get", Args::new([live_key.clone()]))
                .await?
        } else {
            world
                .call(&message, "get", Args::new([column.clone()]))
                .await?
        })
    })
}

/// `persistence.conversation.messages:_count`
fn count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(
            if (is_same(
                &call(world, "builtins:type", Args::new([value.clone()])).await?,
                &world.name("builtins:int")?,
            )) && (ordered(world, &value, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            {
                value.clone()
            } else {
                Val::Int(0)
            },
        )
    })
}

/// `persistence.conversation.messages:_json_text`
fn json_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let empty = locals.take("empty");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(value.clone());
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(world, "json:loads", Args::new([value.clone()])).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(empty.clone()));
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

/// `persistence.conversation.messages:NewMessage.__post_init__`
fn new_message_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world.is_true(&world.get(&this, "role").await?).await?) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("NewMessage.role must be non-empty")]),
                )
                .await?,
            )
            .await);
        }
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &Val::tuple([
                    world.get(&this, "merged_durable_rows").await?,
                    world.get(&this, "unnamed_durable_rows").await?,
                ]),
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let n = thing_4;
                if (!is_same(
                    &call(world, "builtins:type", Args::new([n.clone()])).await?,
                    &world.name("builtins:int")?,
                )) || (ordered(world, &n, &Val::Int(0), std::cmp::Ordering::is_lt).await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("NewMessage.merged_durable_rows and unnamed_durable_rows must be non-negative ints")])).await?).await);
        }
        if !(world
            .is_instance(
                &world.get(&this, "absorbed_row_ids").await?,
                &world.name("builtins:tuple")?,
            )
            .await?)
            || {
                let mut found_5 = false;
                let mut each_7 =
                    Each::of(world, &world.get(&this, "absorbed_row_ids").await?).await?;
                'search_6: while let Some(thing_8) = each_7.next(world).await? {
                    let i = thing_8;
                    if (!is_same(
                        &call(world, "builtins:type", Args::new([i.clone()])).await?,
                        &world.name("builtins:int")?,
                    )) || (ordered(world, &i, &Val::Int(0), std::cmp::Ordering::is_le).await?)
                    {
                        found_5 = true;
                        break 'search_6;
                    }
                }
                found_5
            }
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "NewMessage.absorbed_row_ids must be a tuple of positive MessageIds",
                    )]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.conversation.messages:NewMessage.from_live`
fn new_message_from_live(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let message = locals.take("message");
        let get = world.get(&message, "get").await?;
        let tool_calls = call(
            world,
            "persistence.conversation.messages:_json_text",
            Args::new([
                world
                    .call(&get, "__call__", Args::new([text("tool_calls")]))
                    .await?,
                list(vec![]),
            ]),
        )
        .await?;
        let tool_call_uids = call(
            world,
            "persistence.conversation.messages:_json_text",
            Args::new([
                call(
                    world,
                    "persistence.conversation.messages:_live_or_column",
                    Args::new([
                        message.clone(),
                        text("_tool_call_uids"),
                        text("tool_call_uids"),
                    ]),
                )
                .await?,
                NewDict::default().done(),
            ]),
        )
        .await?;
        let absorbed = call(
            world,
            "persistence.conversation.messages:_json_text",
            Args::new([
                call(
                    world,
                    "persistence.conversation.messages:_live_or_column",
                    Args::new([
                        message.clone(),
                        text("_absorbed_message_uids"),
                        text("absorbed_message_uids"),
                    ]),
                )
                .await?,
                list(vec![]),
            ]),
        )
        .await?;
        let tool_call_uid = call(
            world,
            "persistence.conversation.messages:_live_or_column",
            Args::new([
                message.clone(),
                text("_tool_call_uid"),
                text("tool_call_uid"),
            ]),
        )
        .await?;
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&get, "__call__", Args::new([text("_row_id")]))
                    .await?,
                world
                    .call(&get, "__call__", Args::new([text("_db_row_snapshot")]))
                    .await?,
                world
                    .call(&get, "__call__", Args::new([text("message_uid")]))
                    .await?,
            ]),
        )
        .await?;
        let row_id = part_1;
        let snapshot = part_2;
        let uid = part_3;
        let absorbed_ids = world
            .call(&get, "__call__", Args::new([text("_absorbed_row_ids")]))
            .await?;
        world
            .call(
                &cls,
                "__call__",
                Args::default()
                    .with(
                        "role",
                        world
                            .call(&get, "__call__", Args::new([text("role"), text("unknown")]))
                            .await?,
                    )
                    .with(
                        "content",
                        world
                            .call(&get, "__call__", Args::new([text("content")]))
                            .await?,
                    )
                    .with(
                        "timestamp",
                        world
                            .call(&get, "__call__", Args::new([text("timestamp")]))
                            .await?,
                    )
                    .with(
                        "tool_calls",
                        if world
                            .is_instance(
                                &tool_calls,
                                &Val::tuple([
                                    world.name("builtins:list")?,
                                    world.name("builtins:tuple")?,
                                ]),
                            )
                            .await?
                        {
                            call(world, "builtins:tuple", Args::new([tool_calls.clone()])).await?
                        } else {
                            Val::tuple([])
                        },
                    )
                    .with(
                        "tool_name",
                        world
                            .call(&get, "__call__", Args::new([text("tool_name")]))
                            .await?,
                    )
                    .with(
                        "tool_call_id",
                        world
                            .call(&get, "__call__", Args::new([text("tool_call_id")]))
                            .await?,
                    )
                    .with(
                        "display_kind",
                        world
                            .call(&get, "__call__", Args::new([text("display_kind")]))
                            .await?,
                    )
                    .with(
                        "compressed_summary",
                        call(
                            world,
                            "builtins:bool",
                            Args::new([world
                                .call(&get, "__call__", Args::new([text("_compressed_summary")]))
                                .await?]),
                        )
                        .await?,
                    )
                    .with(
                        "api_content",
                        world
                            .call(&get, "__call__", Args::new([text("api_content")]))
                            .await?,
                    )
                    .with(
                        "display_metadata",
                        world
                            .call(&get, "__call__", Args::new([text("display_metadata")]))
                            .await?,
                    )
                    .with("platform_message_id", {
                        let first_5 = world
                            .call(&get, "__call__", Args::new([text("platform_message_id")]))
                            .await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            {
                                let first_4 = world
                                    .call(&get, "__call__", Args::new([text("message_id")]))
                                    .await?;
                                if world.is_true(&first_4).await? {
                                    first_4
                                } else {
                                    Val::None
                                }
                            }
                        }
                    })
                    .with(
                        "observed",
                        call(
                            world,
                            "builtins:bool",
                            Args::new([world
                                .call(&get, "__call__", Args::new([text("observed")]))
                                .await?]),
                        )
                        .await?,
                    )
                    .with(
                        "effect_disposition",
                        world
                            .call(&get, "__call__", Args::new([text("effect_disposition")]))
                            .await?,
                    )
                    .with(
                        "finish_reason",
                        world
                            .call(&get, "__call__", Args::new([text("finish_reason")]))
                            .await?,
                    )
                    .with(
                        "reasoning",
                        world
                            .call(&get, "__call__", Args::new([text("reasoning")]))
                            .await?,
                    )
                    .with(
                        "reasoning_content",
                        world
                            .call(&get, "__call__", Args::new([text("reasoning_content")]))
                            .await?,
                    )
                    .with(
                        "reasoning_details",
                        world
                            .call(&get, "__call__", Args::new([text("reasoning_details")]))
                            .await?,
                    )
                    .with(
                        "codex_reasoning_items",
                        world
                            .call(&get, "__call__", Args::new([text("codex_reasoning_items")]))
                            .await?,
                    )
                    .with(
                        "codex_message_items",
                        world
                            .call(&get, "__call__", Args::new([text("codex_message_items")]))
                            .await?,
                    )
                    .with(
                        "repair_target",
                        if world
                            .is_instance(&row_id, &world.name("builtins:int")?)
                            .await?
                            && !(world
                                .is_instance(&row_id, &world.name("builtins:bool")?)
                                .await?)
                        {
                            call(
                                world,
                                "persistence.conversation.messages:MessageId",
                                Args::new([row_id.clone()]),
                            )
                            .await?
                        } else {
                            Val::None
                        },
                    )
                    .with(
                        "db_row_snapshot",
                        if world
                            .is_instance(&snapshot, &world.name("builtins:str")?)
                            .await?
                        {
                            snapshot.clone()
                        } else {
                            Val::None
                        },
                    )
                    .with(
                        "message_uid",
                        if world
                            .is_instance(&uid, &world.name("builtins:str")?)
                            .await?
                            && world.is_true(&uid).await?
                        {
                            uid.clone()
                        } else {
                            Val::None
                        },
                    )
                    .with(
                        "absorbed_message_uids",
                        if world
                            .is_instance(
                                &absorbed,
                                &Val::tuple([
                                    world.name("builtins:list")?,
                                    world.name("builtins:tuple")?,
                                ]),
                            )
                            .await?
                        {
                            call(world, "builtins:tuple", Args::new([absorbed.clone()])).await?
                        } else {
                            Val::tuple([])
                        },
                    )
                    .with(
                        "tool_call_uids",
                        if world
                            .is_instance(
                                &tool_call_uids,
                                &world
                                    .look_up("persistence.conversation.messages:Mapping")
                                    .await?,
                            )
                            .await?
                        {
                            tool_call_uids.clone()
                        } else {
                            Val::None
                        },
                    )
                    .with(
                        "tool_call_uid",
                        if world
                            .is_instance(&tool_call_uid, &world.name("builtins:str")?)
                            .await?
                            && world.is_true(&tool_call_uid).await?
                        {
                            tool_call_uid.clone()
                        } else {
                            Val::None
                        },
                    )
                    .with(
                        "token_count",
                        world
                            .call(&get, "__call__", Args::new([text("token_count")]))
                            .await?,
                    )
                    .with(
                        "data_use",
                        call(
                            world,
                            "builtins:tuple",
                            Args::new([{
                                let first_6 = world
                                    .call(&get, "__call__", Args::new([text("data_use")]))
                                    .await?;
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    Val::tuple([])
                                }
                            }]),
                        )
                        .await?,
                    )
                    .with(
                        "merged_durable_rows",
                        call(
                            world,
                            "persistence.conversation.messages:_count",
                            Args::new([world
                                .call(&get, "__call__", Args::new([text("_merged_durable_rows")]))
                                .await?]),
                        )
                        .await?,
                    )
                    .with(
                        "unnamed_durable_rows",
                        call(
                            world,
                            "persistence.conversation.messages:_count",
                            Args::new([world
                                .call(&get, "__call__", Args::new([text("_unnamed_durable_rows")]))
                                .await?]),
                        )
                        .await?,
                    )
                    .with(
                        "absorbed_row_ids",
                        if world
                            .is_instance(
                                &absorbed_ids,
                                &Val::tuple([
                                    world.name("builtins:list")?,
                                    world.name("builtins:tuple")?,
                                ]),
                            )
                            .await?
                        {
                            call(
                                world,
                                "builtins:tuple",
                                Args::new([list({
                                    let mut all_7 = Vec::new();
                                    let mut each_8 = Each::of(world, &absorbed_ids).await?;
                                    while let Some(thing_9) = each_8.next(world).await? {
                                        let i = thing_9;
                                        if !(world
                                            .is_true(
                                                &call(
                                                    world,
                                                    "persistence.conversation.messages:_count",
                                                    Args::new([i.clone()]),
                                                )
                                                .await?,
                                            )
                                            .await?)
                                        {
                                            continue;
                                        }
                                        all_7.push(
                                            call(
                                                world,
                                                "persistence.conversation.messages:MessageId",
                                                Args::new([i.clone()]),
                                            )
                                            .await?,
                                        );
                                    }
                                    all_7
                                })]),
                            )
                            .await?
                        } else {
                            Val::tuple([])
                        },
                    )
                    .with(
                        "restored_from_store",
                        Val::Bool(matches!(
                            world
                                .call(&get, "__call__", Args::new([text("_restored_from_store")]))
                                .await?,
                            Val::Bool(true)
                        )),
                    )
                    .with(
                        "tool_write_retry",
                        Val::Bool(matches!(
                            world
                                .call(&get, "__call__", Args::new([text("_tool_write_retry")]))
                                .await?,
                            Val::Bool(true)
                        )),
                    ),
            )
            .await
    })
}

/// `persistence.conversation.messages:RowOutcome.as_row_annotation`
fn row_outcome_as_row_annotation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut tool_call_uids = Val::None;
        if !world.get(&this, "tool_call_uids").await?.is_none() {
            tool_call_uids = NewDict::default().done();
            let mut uids_list = Val::None;
            let mut each_1 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&this, "tool_call_uids").await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let key = part_3;
                let value = part_4;
                if world
                    .is_instance(&value, &world.name("builtins:list")?)
                    .await?
                {
                    uids_list = call(world, "builtins:list", Args::new([value.clone()])).await?;
                    put_item(world, &tool_call_uids, &key, uids_list.clone()).await?;
                } else {
                    put_item(world, &tool_call_uids, &key, value.clone()).await?;
                }
            }
        }
        Ok({
            let new_5 = NewDict::default();
            new_5.put(
                text("_row_id"),
                call(
                    world,
                    "builtins:int",
                    Args::new([world.get(&this, "id").await?]),
                )
                .await?,
            );
            new_5.put(text("timestamp"), world.get(&this, "timestamp").await?);
            new_5.put(
                text("_db_row_snapshot"),
                world.get(&this, "db_row_snapshot").await?,
            );
            new_5.put(
                text("_canonical_row"),
                world.get(&this, "canonical_row").await?,
            );
            new_5.put(text("message_uid"), world.get(&this, "message_uid").await?);
            new_5.put(text("_tool_call_uids"), tool_call_uids.clone());
            new_5.put(
                text("_tool_call_uid"),
                world.get(&this, "tool_call_uid").await?,
            );
            new_5.done()
        })
    })
}

/// `persistence.conversation.messages:BatchAppendResult.inserted`
fn batch_append_result_inserted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &world.get(&this, "outcomes").await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let o = thing_3;
                    if !(is_same(
                        &world.get(&o, "disposition").await?,
                        &world
                            .get(
                                &world
                                    .look_up("persistence.conversation.messages:RowDisposition")
                                    .await?,
                                "APPENDED",
                            )
                            .await?,
                    )) {
                        continue;
                    }
                    all_1.push(Val::Int(1));
                }
                all_1
            })]),
        )
        .await
    })
}

/// `persistence.conversation.messages:batch_progress`
fn batch_progress(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        let progress = call(
            world,
            "builtins:getattr",
            Args::new([error.clone(), text("batch_progress"), Val::None]),
        )
        .await?;
        Ok(
            if world
                .is_instance(
                    &progress,
                    &world
                        .look_up("persistence.conversation.messages:BatchAppendProgress")
                        .await?,
                )
                .await?
            {
                progress.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.conversation.messages:HeldMessage.__post_init__`
fn held_message_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_instance(
                &world.get(&this, "role").await?,
                &world.name("builtins:str")?,
            )
            .await?)
            || !(world.is_true(&world.get(&this, "role").await?).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("HeldMessage.role must be a non-empty string")]),
                )
                .await?,
            )
            .await);
        }
        if (!world.get(&this, "tool_call_id").await?.is_none())
            && !(world
                .is_instance(
                    &world.get(&this, "tool_call_id").await?,
                    &world.name("builtins:str")?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("HeldMessage.tool_call_id must be a string or None")]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_instance(
                &world.get(&this, "tool_calls").await?,
                &world.name("builtins:tuple")?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("HeldMessage.tool_calls must be a tuple")]),
                )
                .await?,
            )
            .await);
        }
        if (!world.get(&this, "timestamp").await?.is_none())
            && (!contains(
                world,
                &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                &call(
                    world,
                    "builtins:type",
                    Args::new([world.get(&this, "timestamp").await?]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "HeldMessage.timestamp must be an epoch number or None",
                    )]),
                )
                .await?,
            )
            .await);
        }
        if (!world.get(&this, "row_id").await?.is_none())
            && ((!is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([world.get(&this, "row_id").await?]),
                )
                .await?,
                &world.name("builtins:int")?,
            )) || (ordered(
                world,
                &world.get(&this, "row_id").await?,
                &Val::Int(0),
                std::cmp::Ordering::is_le,
            )
            .await?))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "HeldMessage.row_id must be a positive MessageId or None",
                    )]),
                )
                .await?,
            )
            .await);
        }
        if !is_same(
            &call(
                world,
                "builtins:type",
                Args::new([world.get(&this, "persisted").await?]),
            )
            .await?,
            &world.name("builtins:bool")?,
        ) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("HeldMessage.persisted must be a bool")]),
                )
                .await?,
            )
            .await);
        }
        if (!is_same(
            &call(
                world,
                "builtins:type",
                Args::new([world.get(&this, "merged_durable_rows").await?]),
            )
            .await?,
            &world.name("builtins:int")?,
        )) || (ordered(
            world,
            &world.get(&this, "merged_durable_rows").await?,
            &Val::Int(0),
            std::cmp::Ordering::is_lt,
        )
        .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "HeldMessage.merged_durable_rows must be a non-negative int",
                    )]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_instance(
                &world.get(&this, "retired_durable_rows").await?,
                &world.name("builtins:tuple")?,
            )
            .await?)
            || {
                let mut found_1 = false;
                let mut each_3 =
                    Each::of(world, &world.get(&this, "retired_durable_rows").await?).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let row = thing_4;
                    if !(world
                        .is_instance(
                            &row,
                            &world
                                .look_up("persistence.conversation.messages:HeldMessage")
                                .await?,
                        )
                        .await?)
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
                    "builtins:ValueError",
                    Args::new([text(
                        "HeldMessage.retired_durable_rows must be a tuple of HeldMessage",
                    )]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_instance(
                &world.get(&this, "tool_call_ids").await?,
                &world.name("builtins:tuple")?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("HeldMessage.tool_call_ids must be a tuple")]),
                )
                .await?,
            )
            .await);
        }
        if (!is_same(
            &call(
                world,
                "builtins:type",
                Args::new([world.get(&this, "own_row").await?]),
            )
            .await?,
            &world.name("builtins:bool")?,
        )) || (!is_same(
            &call(
                world,
                "builtins:type",
                Args::new([world.get(&this, "retired_row").await?]),
            )
            .await?,
            &world.name("builtins:bool")?,
        )) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("HeldMessage.own_row and retired_row must be bools")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.conversation.messages:HeldCoverage.__post_init__`
fn held_coverage_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_instance(
                &world.get(&this, "covered_ids").await?,
                &world.name("builtins:tuple")?,
            )
            .await?)
            || {
                let mut found_1 = false;
                let mut each_3 = Each::of(world, &world.get(&this, "covered_ids").await?).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let i = thing_4;
                    if (!is_same(
                        &call(world, "builtins:type", Args::new([i.clone()])).await?,
                        &world.name("builtins:int")?,
                    )) || (ordered(world, &i, &Val::Int(0), std::cmp::Ordering::is_le).await?)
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
                    "builtins:ValueError",
                    Args::new([text(
                        "HeldCoverage.covered_ids must be a tuple of positive MessageIds",
                    )]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_instance(
                &world.get(&this, "unresolved").await?,
                &world.name("builtins:tuple")?,
            )
            .await?)
            || {
                let mut found_5 = false;
                let mut each_7 = Each::of(world, &world.get(&this, "unresolved").await?).await?;
                'search_6: while let Some(thing_8) = each_7.next(world).await? {
                    let m = thing_8;
                    if !(world
                        .is_instance(
                            &m,
                            &world
                                .look_up("persistence.conversation.messages:HeldMessage")
                                .await?,
                        )
                        .await?)
                    {
                        found_5 = true;
                        break 'search_6;
                    }
                }
                found_5
            }
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "HeldCoverage.unresolved must be a tuple of HeldMessage",
                    )]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.conversation.messages:ReplaceResult.survivor_ids`
fn replace_result_survivor_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &world.get(&this, "rows").await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let row = thing_3;
                    all_1.push(world.get(&row, "id").await?);
                }
                all_1
            })]),
        )
        .await
    })
}

/// `persistence.conversation.messages:stamp_live`
fn stamp_live(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        let mut result = locals.take("result");
        let mut message = Val::None;
        let mut each_1 = Each::of(world, &messages).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            message = thing_2;
            world
                .call(
                    &message,
                    "pop",
                    Args::new([text("_canonical_row"), Val::None]),
                )
                .await?;
        }
        if world
            .is_instance(
                &result,
                &world
                    .look_up("persistence.conversation.messages:BatchAppendProgress")
                    .await?,
            )
            .await?
        {
            let mut key = Val::None;
            let mut value = Val::None;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "builtins:zip",
                    Args::new([messages.clone(), world.get(&result, "uids").await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                message = part_5;
                let uids = part_6;
                let mut each_7 = Each::of(
                    world,
                    &Val::tuple([
                        Val::tuple([text("message_uid"), world.get(&uids, "message_uid").await?]),
                        Val::tuple([
                            text("_tool_call_uid"),
                            world.get(&uids, "tool_call_uid").await?,
                        ]),
                        Val::tuple([
                            text("_tool_call_uids"),
                            if world.get(&uids, "tool_call_uids").await?.is_none() {
                                Val::None
                            } else {
                                call(
                                    world,
                                    "builtins:dict",
                                    Args::new([world.get(&uids, "tool_call_uids").await?]),
                                )
                                .await?
                            },
                        ]),
                    ]),
                )
                .await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let [part_9, part_10] = unpack(world, &thing_8).await?;
                    key = part_9;
                    value = part_10;
                    if !value.is_none() {
                        put_item(world, &message, &key, value.clone()).await?;
                    }
                }
            }
            result = call(
                world,
                "persistence.conversation.messages:BatchAppendResult",
                Args::default().with("outcomes", world.get(&result, "outcomes").await?),
            )
            .await?;
        }
        if world
            .is_instance(
                &result,
                &world
                    .look_up("persistence.conversation.messages:BatchAppendResult")
                    .await?,
            )
            .await?
        {
            let mut each_11 = Each::of(
                world,
                &call(
                    world,
                    "builtins:zip",
                    Args::new([messages.clone(), world.get(&result, "outcomes").await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_12) = each_11.next(world).await? {
                let [part_13, part_14] = unpack(world, &thing_12).await?;
                message = part_13;
                let outcome = part_14;
                world
                    .call(
                        &message,
                        "update",
                        Args::new([list({
                            let mut all_15 = Vec::new();
                            let mut each_16 = Each::of(
                                world,
                                &world
                                    .call(
                                        &world
                                            .call(&outcome, "as_row_annotation", Args::default())
                                            .await?,
                                        "items",
                                        Args::default(),
                                    )
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_17) = each_16.next(world).await? {
                                let [part_18, part_19] = unpack(world, &thing_17).await?;
                                let key_2 = part_18;
                                let value_2 = part_19;
                                if !!value_2.is_none() {
                                    continue;
                                }
                                all_15.push(Val::tuple([key_2.clone(), value_2.clone()]));
                            }
                            all_15
                        })]),
                    )
                    .await?;
            }
            return Ok(Val::None);
        }
        let mut each_20 = Each::of(
            world,
            &call(
                world,
                "builtins:zip",
                Args::new([
                    messages.clone(),
                    if !result.is_none() {
                        world.get(&result, "rows").await?
                    } else {
                        Val::tuple([])
                    },
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_21) = each_20.next(world).await? {
            let [part_22, part_23] = unpack(world, &thing_21).await?;
            message = part_22;
            let row = part_23;
            put_item(
                world,
                &message,
                &text("_row_id"),
                call(
                    world,
                    "builtins:int",
                    Args::new([world.get(&row, "id").await?]),
                )
                .await?,
            )
            .await?;
            if world
                .is_true(&world.get(&row, "message_uid").await?)
                .await?
            {
                put_item(
                    world,
                    &message,
                    &text("message_uid"),
                    world.get(&row, "message_uid").await?,
                )
                .await?;
            }
            if world.get(&row, "db_row_snapshot").await?.is_none() {
                continue;
            }
            world
                .call(
                    &message,
                    "update",
                    Args::default()
                        .with("timestamp", world.get(&row, "timestamp").await?)
                        .with(
                            "_db_row_snapshot",
                            world.get(&row, "db_row_snapshot").await?,
                        ),
                )
                .await?;
            if !world.get(&row, "tool_call_uids").await?.is_none() {
                put_item(
                    world,
                    &message,
                    &text("_tool_call_uids"),
                    call(
                        world,
                        "builtins:dict",
                        Args::new([world.get(&row, "tool_call_uids").await?]),
                    )
                    .await?,
                )
                .await?;
            }
            if !world.get(&row, "tool_call_uid").await?.is_none() {
                put_item(
                    world,
                    &message,
                    &text("_tool_call_uid"),
                    world.get(&row, "tool_call_uid").await?,
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.conversation.messages:CompactionResult.row_ids`
fn compaction_result_row_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &world.get(&this, "rows").await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let row = thing_3;
                    all_1.push(world.get(&row, "id").await?);
                }
                all_1
            })]),
        )
        .await
    })
}

/// `persistence.conversation.messages:CompactionResult.row_snapshots`
fn compaction_result_row_snapshots(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &world.get(&this, "rows").await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let row = thing_3;
                    all_1.push(world.get(&row, "db_row_snapshot").await?);
                }
                all_1
            })]),
        )
        .await
    })
}

/// `persistence.conversation.messages:CooldownSnapshot.__post_init__`
fn cooldown_snapshot_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world.is_true(&world.get(&this, "present").await?).await?)
            && ((!world.get(&this, "until").await?.is_none())
                || (!world.get(&this, "error").await?.is_none()))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "an absent CooldownSnapshot cannot carry stored fields",
                    )]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.conversation.messages:_same`
fn same(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let value = locals.take("value");
        Ok(value.clone())
    })
}

/// `persistence.conversation.messages:<lambda>:654`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ids = locals.take("ids");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &ids).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let v = thing_3;
                all_1.push(call(world, "builtins:int", Args::new([v.clone()])).await?);
            }
            all_1
        }))
    })
}

/// `persistence.conversation.messages:<lambda>:659`
fn lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let v = locals.take("v");
        Ok(call(
            world,
            "persistence.conversation.messages:MessageId",
            Args::new([call(world, "builtins:int", Args::new([v.clone()])).await?]),
        )
        .await?)
    })
}

/// `persistence.conversation.messages:<lambda>:661`
fn lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ids = locals.take("ids");
        Ok(call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &ids).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let v = thing_3;
                    all_1.push(
                        call(
                            world,
                            "persistence.conversation.messages:MessageId",
                            Args::new([call(world, "builtins:int", Args::new([v.clone()])).await?]),
                        )
                        .await?,
                    );
                }
                all_1
            })]),
        )
        .await?)
    })
}

/// `persistence.conversation.messages:ConversationMessage.as_openai_message`
fn conversation_message_as_openai_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let out = {
            let new_1 = NewDict::default();
            new_1.put(text("role"), world.get(&this, "role").await?);
            new_1.put(text("content"), world.get(&this, "content").await?);
            new_1.done()
        };
        if world
            .is_true(&world.get(&this, "db_persisted").await?)
            .await?
        {
            let new_2 = Val::Bool(true);
            put_item(
                world,
                &out,
                &world
                    .look_up("persistence.conversation.messages:DB_PERSISTED_MARKER_KEY")
                    .await?,
                new_2,
            )
            .await?;
        }
        let mut each_3 = Each::of(
            world,
            &world
                .look_up("persistence.conversation.messages:_CONVERSATION_KEYS")
                .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let key = part_5;
            let field_name = part_6;
            if (equal(world, &key, &text("_tool_call_uid")).await?)
                && world
                    .is_true(&world.get(&this, "_tool_call_uid_stored").await?)
                    .await?
            {
                continue;
            }
            let value = call(
                world,
                "builtins:getattr",
                Args::new([this.clone(), field_name.clone()]),
            )
            .await?;
            if (equal(world, &key, &text("_absorbed_message_uids")).await?)
                && world
                    .is_true(&world.get(&this, "_tool_call_uid_stored").await?)
                    .await?
                && world
                    .is_true(&world.get(&this, "tool_call_uid").await?)
                    .await?
            {
                put_item(
                    world,
                    &out,
                    &text("_tool_call_uid"),
                    world.get(&this, "tool_call_uid").await?,
                )
                .await?;
            }
            if contains(
                world,
                &world
                    .look_up("persistence.conversation.messages:_PRESENT_WHEN_NOT_NONE")
                    .await?,
                &key,
            )
            .await?
            {
                if !value.is_none() {
                    put_item(world, &out, &key, value.clone()).await?;
                }
                continue;
            }
            if !world.is_true(&value).await? {
                continue;
            }
            put_item(
                world,
                &out,
                &key,
                world
                    .call(
                        &world
                            .call(
                                &world
                                    .look_up("persistence.conversation.messages:_TO_WIRE")
                                    .await?,
                                "get",
                                Args::new([
                                    key.clone(),
                                    world
                                        .look_up("persistence.conversation.messages:_same")
                                        .await?,
                                ]),
                            )
                            .await?,
                        "__call__",
                        Args::new([value.clone()]),
                    )
                    .await?,
            )
            .await?;
        }
        Ok(out.clone())
    })
}

/// `persistence.conversation.messages:ConversationMessage.from_openai_message`
fn conversation_message_from_openai_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let message = locals.take("message");
        if (contains(
            world,
            &message,
            &world
                .look_up("persistence.conversation.messages:DB_PERSISTED_MARKER_KEY")
                .await?,
        )
        .await?)
            && (!matches!(
                item(
                    world,
                    &message,
                    &world
                        .look_up("persistence.conversation.messages:DB_PERSISTED_MARKER_KEY")
                        .await?
                )
                .await?,
                Val::Bool(true)
            ))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("a present born-durable marker must be True")]),
                )
                .await?,
            )
            .await);
        }
        let fields = {
            let new_1 = NewDict::default();
            new_1.put(
                text("db_persisted"),
                Val::Bool(
                    contains(
                        world,
                        &message,
                        &world
                            .look_up("persistence.conversation.messages:DB_PERSISTED_MARKER_KEY")
                            .await?,
                    )
                    .await?,
                ),
            );
            new_1.done()
        };
        let keys = call(world, "builtins:list", Args::new([message.clone()])).await?;
        if contains(world, &message, &text("_tool_call_uid")).await? {
            let uid_at = world
                .call(&keys, "index", Args::new([text("_tool_call_uid")]))
                .await?;
            put_item(
                world,
                &fields,
                &text("_tool_call_uid_stored"),
                Val::Bool(
                    !({
                        let mut found_2 = false;
                        let mut each_4 = Each::of(
                            world,
                            &item(
                                world,
                                &keys,
                                &slice(world, Val::None, uid_at.clone(), Val::None).await?,
                            )
                            .await?,
                        )
                        .await?;
                        'search_3: while let Some(thing_5) = each_4.next(world).await? {
                            let key_2 = thing_5;
                            if contains(
                                world,
                                &world
                                    .look_up(
                                        "persistence.conversation.messages:_AFTER_IDENTITY_KEYS",
                                    )
                                    .await?,
                                &key_2,
                            )
                            .await?
                            {
                                found_2 = true;
                                break 'search_3;
                            }
                        }
                        found_2
                    }),
                ),
            )
            .await?;
        }
        let mut each_6 = Each::of(
            world,
            &world.call(&message, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let [part_8, part_9] = unpack(world, &thing_7).await?;
            let key = part_8;
            let value = part_9;
            if contains(
                world,
                &Val::tuple([
                    text("role"),
                    text("content"),
                    world
                        .look_up("persistence.conversation.messages:DB_PERSISTED_MARKER_KEY")
                        .await?,
                ]),
                &key,
            )
            .await?
            {
                continue;
            }
            let field_name = world
                .call(
                    &world
                        .look_up("persistence.conversation.messages:_CONVERSATION_FIELD_BY_KEY")
                        .await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?;
            if field_name.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_10 = String::new();
                            shown_10.push_str("unknown replay projection key ");
                            shown_10 += &shown(world, &key, 'r', "").await?;
                            Val::from(shown_10)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            put_item(
                world,
                &fields,
                &field_name,
                world
                    .call(
                        &world
                            .call(
                                &world
                                    .look_up("persistence.conversation.messages:_FROM_WIRE")
                                    .await?,
                                "get",
                                Args::new([
                                    key.clone(),
                                    world
                                        .look_up("persistence.conversation.messages:_same")
                                        .await?,
                                ]),
                            )
                            .await?,
                        "__call__",
                        Args::new([value.clone()]),
                    )
                    .await?,
            )
            .await?;
        }
        world
            .call(
                &cls,
                "__call__",
                Args::default()
                    .with(
                        "role",
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &message, &text("role")).await?]),
                        )
                        .await?,
                    )
                    .with(
                        "content",
                        world
                            .call(&message, "get", Args::new([text("content")]))
                            .await?,
                    )
                    .all_named(&fields, world)
                    .await?,
            )
            .await
    })
}

/// `persistence.conversation.messages:ConversationRevision.as_tuple`
fn conversation_revision_as_tuple(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::tuple([
            world.get(&this, "lineage_ids").await?,
            world.get(&this, "active_count").await?,
            world.get(&this, "max_active_id").await?,
            world.get(&this, "transcript_revision").await?,
        ]))
    })
}

/// `persistence.conversation.messages:ResumeTooLarge.__init__`
fn resume_too_large_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message_count = locals.take("message_count");
        let limit = locals.take("limit");
        let scope = locals.take("scope");
        let [part_1, part_2] =
            unpack(world, &Val::tuple([message_count.clone(), limit.clone()])).await?;
        world.set(&this, "message_count", part_1).await?;
        world.set(&this, "limit", part_2).await?;
        world.set(&this, "scope", scope.clone()).await?;
        world.call(&call(world, "builtins:super", Args::new([world.class_value("persistence.conversation.messages:ResumeTooLarge"), this.clone()])).await?, "__init__", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("This session is too long to reload safely (");
shown_3 += &shown(world, &message_count, ' ', "").await?;
shown_3.push_str(" messages; limit ");
shown_3 += &shown(world, &limit, ' ', "").await?;
shown_3.push_str("). Start a fresh chat and keep a copy with the dashboard Sessions page's Export action or `hermes sessions export --format md --session-id <id>` (neither is capped), or raise the limit with `hermes config set sessions.max_resume_messages 0`.");
Val::from(shown_3) }])).await?;
        Ok(Val::None)
    })
}

/// `persistence.conversation.messages:DelegationDelivery.__post_init__`
fn delegation_delivery_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "metadata").await?,
                        "get",
                        Args::new([text("delegation_id")]),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("Delegation delivery requires a stable delegation_id")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.conversation.messages:DelegationDelivery.identity`
fn delegation_delivery_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::tuple([
            item(
                world,
                &world.get(&this, "metadata").await?,
                &text("delegation_id"),
            )
            .await?,
            world
                .call(
                    &world.get(&this, "metadata").await?,
                    "get",
                    Args::new([text("delivery_notice"), text("")]),
                )
                .await?,
        ]))
    })
}

/// `persistence.conversation.messages:TranscriptCursor.lineage_tag_for`
fn transcript_cursor_lineage_tag_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        item(
            world,
            &world
                .call(
                    &call(
                        world,
                        "hashlib:sha256",
                        Args::new([world
                            .call(
                                &call(world, "builtins:str", Args::new([session_id.clone()]))
                                    .await?,
                                "encode",
                                Args::new([text("utf-8")]),
                            )
                            .await?]),
                    )
                    .await?,
                    "hexdigest",
                    Args::default(),
                )
                .await?,
            &slice(
                world,
                Val::None,
                world
                    .look_up("persistence.conversation.messages:_CURSOR_LINEAGE_TAG_LEN")
                    .await?,
                Val::None,
            )
            .await?,
        )
        .await
    })
}

/// `persistence.conversation.messages:TranscriptCursor.for_lineage`
fn transcript_cursor_for_lineage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let position = locals.take("position");
        let durable_id = locals.take("durable_id");
        let view = locals.take("view");
        let lineage_root = locals.take("lineage_root");
        world
            .call(
                &cls,
                "__call__",
                Args::default()
                    .with("position", position.clone())
                    .with("durable_id", durable_id.clone())
                    .with("view", view.clone())
                    .with(
                        "lineage_tag",
                        world
                            .call(&cls, "lineage_tag_for", Args::new([lineage_root.clone()]))
                            .await?,
                    ),
            )
            .await
    })
}

/// `persistence.conversation.messages:TranscriptCursor.matches_lineage`
fn transcript_cursor_matches_lineage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_ids = locals.take("session_ids");
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &session_ids).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let sid = thing_4;
                if equal(
                    world,
                    &world.get(&this, "lineage_tag").await?,
                    &world
                        .call(&this, "lineage_tag_for", Args::new([sid.clone()]))
                        .await?,
                )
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

/// `persistence.conversation.messages:TranscriptCursor.__post_init__`
fn transcript_cursor_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if (!is_same(
            &call(
                world,
                "builtins:type",
                Args::new([world.get(&this, "position").await?]),
            )
            .await?,
            &world.name("builtins:int")?,
        )) || !('compare: {
            let side_3 = Val::Int(1);
            let side_1 = world.get(&this, "position").await?;
            if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_2 = world
                .look_up("persistence.conversation.messages:_CURSOR_MAX_INT")
                .await?;
            if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_lt).await?) {
                break 'compare false;
            }
            true
        }) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("TranscriptCursor.position must be a positive int")]),
                )
                .await?,
            )
            .await);
        }
        if (!is_same(
            &call(
                world,
                "builtins:type",
                Args::new([call(
                    world,
                    "builtins:int",
                    Args::new([world.get(&this, "durable_id").await?]),
                )
                .await?]),
            )
            .await?,
            &world.name("builtins:int")?,
        )) || !('compare: {
            let side_6 = Val::Int(1);
            let side_4 = call(
                world,
                "builtins:int",
                Args::new([world.get(&this, "durable_id").await?]),
            )
            .await?;
            if !(ordered(world, &side_6, &side_4, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_5 = world
                .look_up("persistence.conversation.messages:_CURSOR_MAX_INT")
                .await?;
            if !(ordered(world, &side_4, &side_5, std::cmp::Ordering::is_lt).await?) {
                break 'compare false;
            }
            true
        }) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("TranscriptCursor.durable_id must be a positive int")]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_instance(
                &world.get(&this, "view").await?,
                &world
                    .look_up("persistence.conversation.messages:TranscriptView")
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("TranscriptCursor.view must be a TranscriptView")]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_instance(
                &world.get(&this, "lineage_tag").await?,
                &world.name("builtins:str")?,
            )
            .await?)
            || (!equal(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "lineage_tag").await?]),
                )
                .await?,
                &world
                    .look_up("persistence.conversation.messages:_CURSOR_LINEAGE_TAG_LEN")
                    .await?,
            )
            .await?)
            || {
                let mut found_7 = false;
                let mut each_9 = Each::of(world, &world.get(&this, "lineage_tag").await?).await?;
                'search_8: while let Some(thing_10) = each_9.next(world).await? {
                    let ch = thing_10;
                    if !contains(
                        world,
                        &world
                            .look_up("persistence.conversation.messages:_HEX_LOWER")
                            .await?,
                        &ch,
                    )
                    .await?
                    {
                        found_7 = true;
                        break 'search_8;
                    }
                }
                found_7
            }
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "TranscriptCursor.lineage_tag must be a 32-char lowercase hex tag",
                    )]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.conversation.messages:TranscriptCursor.encode`
fn transcript_cursor_encode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let payload = list(vec![
            world
                .look_up("persistence.conversation.messages:_CURSOR_VERSION")
                .await?,
            world.get(&this, "position").await?,
            call(
                world,
                "builtins:int",
                Args::new([world.get(&this, "durable_id").await?]),
            )
            .await?,
            world.get(&this, "view.value").await?,
            world.get(&this, "lineage_tag").await?,
        ]);
        let raw = world
            .call(
                &call(
                    world,
                    "json:dumps",
                    Args::new([payload.clone()])
                        .with("separators", Val::tuple([text(","), text(":")])),
                )
                .await?,
                "encode",
                Args::new([text("utf-8")]),
            )
            .await?;
        world
            .call(
                &world
                    .call(
                        &call(world, "base64:urlsafe_b64encode", Args::new([raw.clone()])).await?,
                        "decode",
                        Args::new([text("ascii")]),
                    )
                    .await?,
                "rstrip",
                Args::new([text("=")]),
            )
            .await
    })
}

/// `persistence.conversation.messages:TranscriptCursor.decode`
fn transcript_cursor_decode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let token = locals.take("token");
        if !(world
            .is_instance(&token, &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&token).await?
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([token.clone()])).await?,
                &world
                    .look_up("persistence.conversation.messages:_CURSOR_MAX_CHARS")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("invalid transcript cursor")]),
                )
                .await?,
            )
            .await);
        }
        let mut payload = Val::None;
        let mut done_1 = block(async {
            let padded = op(
                world,
                Op::Add,
                &token,
                &op(
                    world,
                    Op::Mul,
                    &text("="),
                    &op(
                        world,
                        Op::Mod,
                        &negative(
                            world,
                            &call(world, "builtins:len", Args::new([token.clone()])).await?,
                        )
                        .await?,
                        &Val::Int(4),
                    )
                    .await?,
                )
                .await?,
            )
            .await?;
            payload = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &call(
                            world,
                            "base64:urlsafe_b64decode",
                            Args::new([world
                                .call(&padded, "encode", Args::new([text("ascii")]))
                                .await?]),
                        )
                        .await?,
                        "decode",
                        Args::new([text("utf-8")]),
                    )
                    .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:UnicodeError")?,
                    world.look_up("binascii:Error").await?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([text("invalid transcript cursor")]),
                        )
                        .await?,
                        &Val::None,
                    )
                    .await);
                })
                .await;
            }
        }
        done_1?;
        if !(world
            .is_instance(&payload, &world.name("builtins:list")?)
            .await?)
            || (!equal(
                world,
                &call(world, "builtins:len", Args::new([payload.clone()])).await?,
                &Val::Int(5),
            )
            .await?)
            || (!equal(
                world,
                &item(world, &payload, &Val::Int(0)).await?,
                &world
                    .look_up("persistence.conversation.messages:_CURSOR_VERSION")
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("invalid transcript cursor")]),
                )
                .await?,
            )
            .await);
        }
        let [part_3, part_4, part_5, part_6, part_7] = unpack(world, &payload).await?;
        let _unused = part_3;
        let position = part_4;
        let durable_id = part_5;
        let view_raw = part_6;
        let tag_raw = part_7;
        if (!is_same(
            &call(world, "builtins:type", Args::new([position.clone()])).await?,
            &world.name("builtins:int")?,
        )) || (!is_same(
            &call(world, "builtins:type", Args::new([durable_id.clone()])).await?,
            &world.name("builtins:int")?,
        )) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("invalid transcript cursor")]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_instance(&view_raw, &world.name("builtins:str")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("invalid transcript cursor")]),
                )
                .await?,
            )
            .await);
        }
        let mut view = Val::None;
        let mut done_8 = block(async {
            view = call(
                world,
                "persistence.conversation.messages:TranscriptView",
                Args::new([view_raw.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_8 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:ValueError")?).await? {
                done_8 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([text("invalid transcript cursor")]),
                        )
                        .await?,
                        &Val::None,
                    )
                    .await);
                })
                .await;
            }
        }
        done_8?;
        if !(world
            .is_instance(&tag_raw, &world.name("builtins:str")?)
            .await?)
            || (!equal(
                world,
                &call(world, "builtins:len", Args::new([tag_raw.clone()])).await?,
                &world
                    .look_up("persistence.conversation.messages:_CURSOR_LINEAGE_TAG_LEN")
                    .await?,
            )
            .await?)
            || {
                let mut found_10 = false;
                let mut each_12 = Each::of(world, &tag_raw).await?;
                'search_11: while let Some(thing_13) = each_12.next(world).await? {
                    let ch = thing_13;
                    if !contains(
                        world,
                        &world
                            .look_up("persistence.conversation.messages:_HEX_LOWER")
                            .await?,
                        &ch,
                    )
                    .await?
                    {
                        found_10 = true;
                        break 'search_11;
                    }
                }
                found_10
            }
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("invalid transcript cursor")]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &cls,
                "__call__",
                Args::default()
                    .with("position", position.clone())
                    .with(
                        "durable_id",
                        call(
                            world,
                            "persistence.conversation.messages:MessageId",
                            Args::new([durable_id.clone()]),
                        )
                        .await?,
                    )
                    .with("view", view.clone())
                    .with("lineage_tag", tag_raw.clone()),
            )
            .await
    })
}

/// `persistence.conversation.messages:TranscriptRead.__post_init__`
fn transcript_read_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if (!world.get(&this, "after_id").await?.is_none())
            && (world.is_true(&world.get(&this, "latest").await?).await?
                || world.is_true(&world.get(&this, "offset").await?).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("after_id is incompatible with latest/offset paging")]),
                )
                .await?,
            )
            .await);
        }
        if (!world.get(&this, "after_id").await?.is_none())
            && (is_same(
                &world.get(&this, "view").await?,
                &world
                    .get(
                        &world
                            .look_up("persistence.conversation.messages:TranscriptView")
                            .await?,
                        "DISPLAY",
                    )
                    .await?,
            ))
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("after_id is incompatible with include_compacted (deduped display reads use offset paging)")])).await?).await);
        }
        if (!world.get(&this, "after_id").await?.is_none())
            && world
                .is_true(&world.get(&this, "include_lineage").await?)
                .await?
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("after_id is incompatible with include_ancestors (merged-lineage reads use offset paging)")])).await?).await);
        }
        if !world.get(&this, "before_cursor").await?.is_none() {
            if !(world
                .is_instance(
                    &world.get(&this, "before_cursor").await?,
                    &world
                        .look_up("persistence.conversation.messages:TranscriptCursor")
                        .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text("before_cursor must be a TranscriptCursor or None")]),
                    )
                    .await?,
                )
                .await);
            }
            if world.is_true(&world.get(&this, "offset").await?).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text("before_cursor is incompatible with offset paging")]),
                    )
                    .await?,
                )
                .await);
            }
            if !world.get(&this, "after_id").await?.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text("before_cursor is incompatible with after_id paging")]),
                    )
                    .await?,
                )
                .await);
            }
            if !(world.is_true(&world.get(&this, "latest").await?).await?) {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text("before_cursor requires latest=True")]),
                    )
                    .await?,
                )
                .await);
            }
            if !is_same(
                &world.get(&this, "before_cursor.view").await?,
                &world.get(&this, "view").await?,
            ) {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text(
                            "before_cursor view does not match TranscriptRead.view",
                        )]),
                    )
                    .await?,
                )
                .await);
            }
        }
        if (!world.get(&this, "tool_preview_chars").await?.is_none())
            && ((!is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([world.get(&this, "tool_preview_chars").await?]),
                )
                .await?,
                &world.name("builtins:int")?,
            )) || (ordered(
                world,
                &world.get(&this, "tool_preview_chars").await?,
                &Val::Int(0),
                std::cmp::Ordering::is_le,
            )
            .await?))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("tool_preview_chars must be a positive int or None")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.conversation.messages:TranscriptRow.as_wire_row`
fn transcript_row_as_wire_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let [part_2, part_3] = unpack(
            world,
            &item(
                world,
                &{
                    let new_1 = NewDict::default();
                    new_1.put(
                        world
                            .get(
                                &world
                                    .look_up("persistence.conversation.messages:RowVisibility")
                                    .await?,
                                "ACTIVE",
                            )
                            .await?,
                        Val::tuple([Val::Int(1), Val::Int(0)]),
                    );
                    new_1.put(
                        world
                            .get(
                                &world
                                    .look_up("persistence.conversation.messages:RowVisibility")
                                    .await?,
                                "COMPACTION_ARCHIVED",
                            )
                            .await?,
                        Val::tuple([Val::Int(0), Val::Int(1)]),
                    );
                    new_1.put(
                        world
                            .get(
                                &world
                                    .look_up("persistence.conversation.messages:RowVisibility")
                                    .await?,
                                "REWOUND",
                            )
                            .await?,
                        Val::tuple([Val::Int(0), Val::Int(0)]),
                    );
                    new_1.done()
                },
                &world.get(&this, "visibility").await?,
            )
            .await?,
        )
        .await?;
        let active = part_2;
        let compacted = part_3;
        let derived = {
            let new_4 = NewDict::default();
            new_4.put(
                text("id"),
                call(
                    world,
                    "builtins:int",
                    Args::new([world.get(&this, "id").await?]),
                )
                .await?,
            );
            new_4.put(
                text("session_id"),
                call(
                    world,
                    "builtins:str",
                    Args::new([world.get(&this, "session_id").await?]),
                )
                .await?,
            );
            new_4.put(
                text("observed"),
                if world.is_true(&world.get(&this, "observed").await?).await? {
                    Val::Int(1)
                } else {
                    Val::Int(0)
                },
            );
            new_4.put(text("active"), active.clone());
            new_4.put(text("compacted"), compacted.clone());
            new_4.done()
        };
        let out = {
            let new_5 = NewDict::default();
            let mut each_6 = Each::of(
                world,
                &world
                    .look_up("persistence.conversation.messages:_WIRE_ROW_KEYS")
                    .await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let key = thing_7;
                new_5.put(
                    key.clone(),
                    if contains(world, &derived, &key).await? {
                        item(world, &derived, &key).await?
                    } else {
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([this.clone(), key.clone()]),
                        )
                        .await?
                    },
                );
            }
            new_5.done()
        };
        if world
            .is_true(&world.get(&this, "compressed_summary").await?)
            .await?
        {
            put_item(world, &out, &text("_compressed_summary"), Val::Bool(true)).await?;
        }
        if world
            .is_true(&world.get(&this, "content_truncated").await?)
            .await?
        {
            put_item(world, &out, &text("content_truncated"), Val::Bool(true)).await?;
            if !world.get(&this, "content_bytes").await?.is_none() {
                put_item(
                    world,
                    &out,
                    &text("content_bytes"),
                    world.get(&this, "content_bytes").await?,
                )
                .await?;
            }
            if !world.get(&this, "content_chars").await?.is_none() {
                put_item(
                    world,
                    &out,
                    &text("content_chars"),
                    world.get(&this, "content_chars").await?,
                )
                .await?;
            }
        }
        Ok(out.clone())
    })
}

/// `persistence.conversation.messages:ReadCheck.__init__`
fn read_check_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let check = locals.take("check");
        let pinned = locals.take("pinned");
        let [part_1, part_2] = unpack(world, &Val::tuple([check.clone(), pinned.clone()])).await?;
        world.set(&this, "_check", part_1).await?;
        world.set(&this, "pinned", part_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.conversation.messages:ReadCheck.__call__`
fn read_check_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:bool",
            Args::new([world.call(&this, "_check", Args::default()).await?]),
        )
        .await
    })
}

/// `persistence.conversation.messages:MessageRepository.append`
fn message_repository_append(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.append_batch`
fn message_repository_append_batch(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.record_tool_attempt`
fn message_repository_record_tool_attempt(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.tool_attempt_counts`
fn message_repository_tool_attempt_counts(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.append_delegation_delivery`
fn message_repository_append_delegation_delivery(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.append_completion_note`
fn message_repository_append_completion_note(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.replace_transcript`
fn message_repository_replace_transcript(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.clear_transcript`
fn message_repository_clear_transcript(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.rewind_user_turn`
fn message_repository_rewind_user_turn(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.retain_refused_turn_for_display`
fn message_repository_retain_refused_turn_for_display(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.compact`
fn message_repository_compact(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.rewrite_pruned_rows`
fn message_repository_rewrite_pruned_rows(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.purge_stale_tool_call_markers`
fn message_repository_purge_stale_tool_call_markers(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.set_user_message_content`
fn message_repository_set_user_message_content(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.deactivate_message`
fn message_repository_deactivate_message(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.deactivate_messages_by_display_kind`
fn message_repository_deactivate_messages_by_display_kind(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.pending_reply_holds`
fn message_repository_pending_reply_holds(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.settle_reply_visibility`
fn message_repository_settle_reply_visibility(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.set_latest_matching_message_display_kind`
fn message_repository_set_latest_matching_message_display_kind(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.merge_message_display_metadata`
fn message_repository_merge_message_display_metadata(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.set_latest_user_api_content`
fn message_repository_set_latest_user_api_content(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.set_message_api_content`
fn message_repository_set_message_api_content(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.record_compression_cooldown`
fn message_repository_record_compression_cooldown(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.clear_compression_cooldown`
fn message_repository_clear_compression_cooldown(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.restore_compression_cooldown`
fn message_repository_restore_compression_cooldown(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.set_reaction`
fn message_repository_set_reaction(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.take_unseen_reactions`
fn message_repository_take_unseen_reactions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.read_transcript`
fn message_repository_read_transcript(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.read_transcript_page`
fn message_repository_read_transcript_page(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.active_message_ids`
fn message_repository_active_message_ids(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.active_watermark`
fn message_repository_active_watermark(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.count_all`
fn message_repository_count_all(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.display_count`
fn message_repository_display_count(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.conversation_revision`
fn message_repository_conversation_revision(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.read_conversation`
fn message_repository_read_conversation(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.read_resume_conversations`
fn message_repository_read_resume_conversations(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.read_resume_with_prefix`
fn message_repository_read_resume_with_prefix(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.assert_resume_safe`
fn message_repository_assert_resume_safe(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.read_around`
fn message_repository_read_around(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.read_anchored_view`
fn message_repository_read_anchored_view(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.find_pr_url_hits`
fn message_repository_find_pr_url_hits(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.latest_todo_result`
fn message_repository_latest_todo_result(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.read_session_timeline`
fn message_repository_read_session_timeline(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.read_prompt_page`
fn message_repository_read_prompt_page(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.read_display_message`
fn message_repository_read_display_message(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.latest_conversation_role`
fn message_repository_latest_conversation_role(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.latest_dialogue_message`
fn message_repository_latest_dialogue_message(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.message_storage_state`
fn message_repository_message_storage_state(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.latest_row_id`
fn message_repository_latest_row_id(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.message_role`
fn message_repository_message_role(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.resolve_active_row_id`
fn message_repository_resolve_active_row_id(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.rewritten_held_row_ids`
fn message_repository_rewritten_held_row_ids(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.plan_user_turn_rewind`
fn message_repository_plan_user_turn_rewind(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.has_platform_message_id`
fn message_repository_has_platform_message_id(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.has_gateway_input_owner`
fn message_repository_has_gateway_input_owner(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.gateway_input_owner_row`
fn message_repository_gateway_input_owner_row(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.latest_conversation_boundary`
fn message_repository_latest_conversation_boundary(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.read_compression_cooldown`
fn message_repository_read_compression_cooldown(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.read_compression_cooldown_snapshot`
fn message_repository_read_compression_cooldown_snapshot(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.terminal_tool_call_payloads`
fn message_repository_terminal_tool_call_payloads(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.blocked_tool_result_payloads`
fn message_repository_blocked_tool_result_payloads(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.has_any_message`
fn message_repository_has_any_message(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.spillover_reference_rows`
fn message_repository_spillover_reference_rows(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.read_snapshot`
fn message_repository_read_snapshot(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.display_index_complete`
fn message_repository_display_index_complete(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.ensure_display_index`
fn message_repository_ensure_display_index(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.display_generations`
fn message_repository_display_generations(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.transcript_segment_page`
fn message_repository_transcript_segment_page(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.transcript_handoff_rows`
fn message_repository_transcript_handoff_rows(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.transcript_handoffs_shown_before`
fn message_repository_transcript_handoffs_shown_before(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.transcript_tool_calls_before`
fn message_repository_transcript_tool_calls_before(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.messages:MessageRepository.transcript_cursor_state`
fn message_repository_transcript_cursor_state(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.conversation.messages:_live_or_column",
        live_or_column
    ),
    code!("persistence.conversation.messages:_count", count),
    code!("persistence.conversation.messages:_json_text", json_text),
    code!(
        "persistence.conversation.messages:NewMessage.__post_init__",
        new_message_post_init
    ),
    code!(
        "persistence.conversation.messages:NewMessage.from_live",
        new_message_from_live
    ),
    code!(
        "persistence.conversation.messages:RowOutcome.as_row_annotation",
        row_outcome_as_row_annotation
    ),
    code!(
        "persistence.conversation.messages:BatchAppendResult.inserted",
        batch_append_result_inserted
    ),
    code!(
        "persistence.conversation.messages:batch_progress",
        batch_progress
    ),
    code!(
        "persistence.conversation.messages:HeldMessage.__post_init__",
        held_message_post_init
    ),
    code!(
        "persistence.conversation.messages:HeldCoverage.__post_init__",
        held_coverage_post_init
    ),
    code!(
        "persistence.conversation.messages:ReplaceResult.survivor_ids",
        replace_result_survivor_ids
    ),
    code!("persistence.conversation.messages:stamp_live", stamp_live),
    code!(
        "persistence.conversation.messages:CompactionResult.row_ids",
        compaction_result_row_ids
    ),
    code!(
        "persistence.conversation.messages:CompactionResult.row_snapshots",
        compaction_result_row_snapshots
    ),
    code!(
        "persistence.conversation.messages:CooldownSnapshot.__post_init__",
        cooldown_snapshot_post_init
    ),
    code!("persistence.conversation.messages:_same", same),
    code!("persistence.conversation.messages:<lambda>:654", lambda),
    code!("persistence.conversation.messages:<lambda>:659", lambda_2),
    code!("persistence.conversation.messages:<lambda>:661", lambda_3),
    code!(
        "persistence.conversation.messages:ConversationMessage.as_openai_message",
        conversation_message_as_openai_message
    ),
    code!(
        "persistence.conversation.messages:ConversationMessage.from_openai_message",
        conversation_message_from_openai_message
    ),
    code!(
        "persistence.conversation.messages:ConversationRevision.as_tuple",
        conversation_revision_as_tuple
    ),
    code!(
        "persistence.conversation.messages:ResumeTooLarge.__init__",
        resume_too_large_init
    ),
    code!(
        "persistence.conversation.messages:DelegationDelivery.__post_init__",
        delegation_delivery_post_init
    ),
    code!(
        "persistence.conversation.messages:DelegationDelivery.identity",
        delegation_delivery_identity
    ),
    code!(
        "persistence.conversation.messages:TranscriptCursor.lineage_tag_for",
        transcript_cursor_lineage_tag_for
    ),
    code!(
        "persistence.conversation.messages:TranscriptCursor.for_lineage",
        transcript_cursor_for_lineage
    ),
    code!(
        "persistence.conversation.messages:TranscriptCursor.matches_lineage",
        transcript_cursor_matches_lineage
    ),
    code!(
        "persistence.conversation.messages:TranscriptCursor.__post_init__",
        transcript_cursor_post_init
    ),
    code!(
        "persistence.conversation.messages:TranscriptCursor.encode",
        transcript_cursor_encode
    ),
    code!(
        "persistence.conversation.messages:TranscriptCursor.decode",
        transcript_cursor_decode
    ),
    code!(
        "persistence.conversation.messages:TranscriptRead.__post_init__",
        transcript_read_post_init
    ),
    code!(
        "persistence.conversation.messages:TranscriptRow.as_wire_row",
        transcript_row_as_wire_row
    ),
    code!(
        "persistence.conversation.messages:ReadCheck.__init__",
        read_check_init
    ),
    code!(
        "persistence.conversation.messages:ReadCheck.__call__",
        read_check_call
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.append",
        message_repository_append
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.append_batch",
        message_repository_append_batch
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.record_tool_attempt",
        message_repository_record_tool_attempt
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.tool_attempt_counts",
        message_repository_tool_attempt_counts
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.append_delegation_delivery",
        message_repository_append_delegation_delivery
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.append_completion_note",
        message_repository_append_completion_note
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.replace_transcript",
        message_repository_replace_transcript
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.clear_transcript",
        message_repository_clear_transcript
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.rewind_user_turn",
        message_repository_rewind_user_turn
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.retain_refused_turn_for_display",
        message_repository_retain_refused_turn_for_display
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.compact",
        message_repository_compact
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.rewrite_pruned_rows",
        message_repository_rewrite_pruned_rows
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.purge_stale_tool_call_markers",
        message_repository_purge_stale_tool_call_markers
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.set_user_message_content",
        message_repository_set_user_message_content
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.deactivate_message",
        message_repository_deactivate_message
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.deactivate_messages_by_display_kind",
        message_repository_deactivate_messages_by_display_kind
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.pending_reply_holds",
        message_repository_pending_reply_holds
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.settle_reply_visibility",
        message_repository_settle_reply_visibility
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.set_latest_matching_message_display_kind",
        message_repository_set_latest_matching_message_display_kind
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.merge_message_display_metadata",
        message_repository_merge_message_display_metadata
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.set_latest_user_api_content",
        message_repository_set_latest_user_api_content
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.set_message_api_content",
        message_repository_set_message_api_content
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.record_compression_cooldown",
        message_repository_record_compression_cooldown
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.clear_compression_cooldown",
        message_repository_clear_compression_cooldown
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.restore_compression_cooldown",
        message_repository_restore_compression_cooldown
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.set_reaction",
        message_repository_set_reaction
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.take_unseen_reactions",
        message_repository_take_unseen_reactions
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.read_transcript",
        message_repository_read_transcript
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.read_transcript_page",
        message_repository_read_transcript_page
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.active_message_ids",
        message_repository_active_message_ids
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.active_watermark",
        message_repository_active_watermark
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.count_all",
        message_repository_count_all
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.display_count",
        message_repository_display_count
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.conversation_revision",
        message_repository_conversation_revision
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.read_conversation",
        message_repository_read_conversation
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.read_resume_conversations",
        message_repository_read_resume_conversations
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.read_resume_with_prefix",
        message_repository_read_resume_with_prefix
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.assert_resume_safe",
        message_repository_assert_resume_safe
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.read_around",
        message_repository_read_around
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.read_anchored_view",
        message_repository_read_anchored_view
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.find_pr_url_hits",
        message_repository_find_pr_url_hits
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.latest_todo_result",
        message_repository_latest_todo_result
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.read_session_timeline",
        message_repository_read_session_timeline
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.read_prompt_page",
        message_repository_read_prompt_page
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.read_display_message",
        message_repository_read_display_message
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.latest_conversation_role",
        message_repository_latest_conversation_role
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.latest_dialogue_message",
        message_repository_latest_dialogue_message
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.message_storage_state",
        message_repository_message_storage_state
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.latest_row_id",
        message_repository_latest_row_id
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.message_role",
        message_repository_message_role
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.resolve_active_row_id",
        message_repository_resolve_active_row_id
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.rewritten_held_row_ids",
        message_repository_rewritten_held_row_ids
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.plan_user_turn_rewind",
        message_repository_plan_user_turn_rewind
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.has_platform_message_id",
        message_repository_has_platform_message_id
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.has_gateway_input_owner",
        message_repository_has_gateway_input_owner
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.gateway_input_owner_row",
        message_repository_gateway_input_owner_row
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.latest_conversation_boundary",
        message_repository_latest_conversation_boundary
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.read_compression_cooldown",
        message_repository_read_compression_cooldown
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.read_compression_cooldown_snapshot",
        message_repository_read_compression_cooldown_snapshot
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.terminal_tool_call_payloads",
        message_repository_terminal_tool_call_payloads
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.blocked_tool_result_payloads",
        message_repository_blocked_tool_result_payloads
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.has_any_message",
        message_repository_has_any_message
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.spillover_reference_rows",
        message_repository_spillover_reference_rows
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.read_snapshot",
        message_repository_read_snapshot
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.display_index_complete",
        message_repository_display_index_complete
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.ensure_display_index",
        message_repository_ensure_display_index
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.display_generations",
        message_repository_display_generations
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.transcript_segment_page",
        message_repository_transcript_segment_page
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.transcript_handoff_rows",
        message_repository_transcript_handoff_rows
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.transcript_handoffs_shown_before",
        message_repository_transcript_handoffs_shown_before
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.transcript_tool_calls_before",
        message_repository_transcript_tool_calls_before
    ),
    code!(
        "persistence.conversation.messages:MessageRepository.transcript_cursor_state",
        message_repository_transcript_cursor_state
    ),
];
