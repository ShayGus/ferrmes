//! `persistence.sqlite.conversation.messages` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation.messages:_refusals`
fn refusals(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "persistence.sqlite.conversation.messages:refusals",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                locals.give(Val::None).await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_2, done_3).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &world
                    .look_up("persistence.sqlite.conversation.messages:PersistenceError")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_4.clone());
                done_1 = block(async {
if !session_id.is_none() && (equal(world, &call(world, "persistence.sqlite.conversation.messages:classify_persistence_error", Args::new([world.get(&exc, "__cause__").await?])).await?, &text("session_row_missing")).await?) {
return Err(raised_from(world, &call(world, "persistence.sqlite.conversation.messages:SessionRowMissing", Args::new([call(world, "persistence.sqlite.conversation.messages:SessionId", Args::new([session_id.clone()])).await?])).await?, &world.get(&exc, "__cause__").await?).await);
}
return Err(error_4.clone());
}).await;
            } else if takes(world, &error_4, &world.name("builtins:RuntimeError")?).await? {
                let exc = Val::from(error_4.clone());
                done_1 = block(async {
                    let reason = world
                        .call(
                            &world
                                .look_up(
                                    "persistence.sqlite.conversation.messages:_REWIND_REFUSALS",
                                )
                                .await?,
                            "get",
                            Args::new([
                                call(world, "builtins:str", Args::new([exc.clone()])).await?
                            ]),
                        )
                        .await?;
                    if reason.is_none() || session_id.is_none() {
                        return Err(error_4.clone());
                    }
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.conversation.messages:RewindRefused",
                            Args::new([
                                call(
                                    world,
                                    "persistence.sqlite.conversation.messages:SessionId",
                                    Args::new([session_id.clone()]),
                                )
                                .await?,
                                reason.clone(),
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            ]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:_visibility`
fn visibility(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let active = locals.take("active");
        let compacted = locals.take("compacted");
        if world.is_true(&active).await? {
            return world
                .get(
                    &world
                        .look_up("persistence.sqlite.conversation.messages:RowVisibility")
                        .await?,
                    "ACTIVE",
                )
                .await;
        }
        Ok(if world.is_true(&compacted).await? {
            world
                .get(
                    &world
                        .look_up("persistence.sqlite.conversation.messages:RowVisibility")
                        .await?,
                    "COMPACTION_ARCHIVED",
                )
                .await?
        } else {
            world
                .get(
                    &world
                        .look_up("persistence.sqlite.conversation.messages:RowVisibility")
                        .await?,
                    "REWOUND",
                )
                .await?
        })
    })
}

/// `persistence.sqlite.conversation.messages:_message_dict`
fn message_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let msg = {
            let new_1 = NewDict::default();
            new_1.put(text("role"), world.get(&message, "role").await?);
            new_1.put(text("content"), world.get(&message, "content").await?);
            new_1.done()
        };
        if !world.get(&message, "timestamp").await?.is_none() {
            put_item(
                world,
                &msg,
                &text("timestamp"),
                world.get(&message, "timestamp").await?,
            )
            .await?;
        }
        if world
            .is_true(&world.get(&message, "tool_calls").await?)
            .await?
        {
            put_item(
                world,
                &msg,
                &text("tool_calls"),
                call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&message, "tool_calls").await?]),
                )
                .await?,
            )
            .await?;
        }
        let mut each_2 = Each::of(
            world,
            &world
                .look_up("persistence.sqlite.conversation.messages:_MESSAGE_OPTIONALS")
                .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let name = thing_3;
            let value = call(
                world,
                "builtins:getattr",
                Args::new([message.clone(), name.clone()]),
            )
            .await?;
            if !value.is_none() {
                put_item(world, &msg, &name, value.clone()).await?;
            }
        }
        if !world.get(&message, "display_metadata").await?.is_none() {
            put_item(
                world,
                &msg,
                &text("display_metadata"),
                call(
                    world,
                    "builtins:dict",
                    Args::new([world.get(&message, "display_metadata").await?]),
                )
                .await?,
            )
            .await?;
        }
        if world
            .is_true(&world.get(&message, "compressed_summary").await?)
            .await?
        {
            put_item(world, &msg, &text("_compressed_summary"), Val::Bool(true)).await?;
        }
        if world
            .is_true(&world.get(&message, "observed").await?)
            .await?
        {
            put_item(world, &msg, &text("observed"), Val::Bool(true)).await?;
        }
        if !world.get(&message, "repair_target").await?.is_none() {
            put_item(
                world,
                &msg,
                &text("_row_id"),
                call(
                    world,
                    "builtins:int",
                    Args::new([world.get(&message, "repair_target").await?]),
                )
                .await?,
            )
            .await?;
        }
        if !world.get(&message, "db_row_snapshot").await?.is_none() {
            let new_4 = world.get(&message, "db_row_snapshot").await?;
            put_item(
                world,
                &msg,
                &world
                    .look_up("persistence.sqlite.conversation.messages:DB_ROW_SNAPSHOT")
                    .await?,
                new_4,
            )
            .await?;
        }
        if world
            .is_true(&world.get(&message, "absorbed_message_uids").await?)
            .await?
        {
            put_item(
                world,
                &msg,
                &text("_absorbed_message_uids"),
                call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&message, "absorbed_message_uids").await?]),
                )
                .await?,
            )
            .await?;
        }
        if !world.get(&message, "tool_call_uids").await?.is_none() {
            put_item(
                world,
                &msg,
                &text("_tool_call_uids"),
                call(
                    world,
                    "builtins:dict",
                    Args::new([world.get(&message, "tool_call_uids").await?]),
                )
                .await?,
            )
            .await?;
        }
        if !world.get(&message, "tool_call_uid").await?.is_none() {
            put_item(
                world,
                &msg,
                &text("_tool_call_uid"),
                world.get(&message, "tool_call_uid").await?,
            )
            .await?;
        }
        if world
            .is_true(&world.get(&message, "data_use").await?)
            .await?
        {
            put_item(
                world,
                &msg,
                &text("data_use"),
                call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&message, "data_use").await?]),
                )
                .await?,
            )
            .await?;
        }
        if world
            .is_true(&world.get(&message, "merged_durable_rows").await?)
            .await?
        {
            let new_5 = world.get(&message, "merged_durable_rows").await?;
            put_item(
                world,
                &msg,
                &world
                    .look_up("persistence.sqlite.conversation.messages:MERGED_DURABLE_ROWS")
                    .await?,
                new_5,
            )
            .await?;
        }
        if world
            .is_true(&world.get(&message, "unnamed_durable_rows").await?)
            .await?
        {
            let new_6 = world.get(&message, "unnamed_durable_rows").await?;
            put_item(
                world,
                &msg,
                &world
                    .look_up("persistence.sqlite.conversation.messages:UNNAMED_DURABLE_ROWS")
                    .await?,
                new_6,
            )
            .await?;
        }
        if world
            .is_true(&world.get(&message, "absorbed_row_ids").await?)
            .await?
        {
            put_item(
                world,
                &msg,
                &text("_absorbed_row_ids"),
                list({
                    let mut all_7 = Vec::new();
                    let mut each_8 =
                        Each::of(world, &world.get(&message, "absorbed_row_ids").await?).await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        let i = thing_9;
                        all_7.push(call(world, "builtins:int", Args::new([i.clone()])).await?);
                    }
                    all_7
                }),
            )
            .await?;
        }
        if world
            .is_true(&world.get(&message, "restored_from_store").await?)
            .await?
        {
            let new_10 = Val::Bool(true);
            put_item(
                world,
                &msg,
                &world
                    .look_up("persistence.sqlite.conversation.messages:RESTORED_FROM_STORE")
                    .await?,
                new_10,
            )
            .await?;
            if world
                .is_true(&world.get(&message, "tool_write_retry").await?)
                .await?
            {
                let new_11 = Val::Bool(true);
                put_item(
                    world,
                    &msg,
                    &world
                        .look_up("persistence.sqlite.conversation.messages:TOOL_WRITE_RETRY")
                        .await?,
                    new_11,
                )
                .await?;
            }
        }
        Ok(msg.clone())
    })
}

/// `persistence.sqlite.conversation.messages:_held_dict`
fn held_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let held = locals.take("held");
        let msg = {
            let new_1 = NewDict::default();
            new_1.put(text("role"), world.get(&held, "role").await?);
            new_1.put(text("content"), world.get(&held, "content").await?);
            new_1.done()
        };
        if !world.get(&held, "tool_call_id").await?.is_none() {
            put_item(
                world,
                &msg,
                &text("tool_call_id"),
                world.get(&held, "tool_call_id").await?,
            )
            .await?;
        }
        if world
            .is_true(&world.get(&held, "tool_calls").await?)
            .await?
        {
            put_item(
                world,
                &msg,
                &text("tool_calls"),
                call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&held, "tool_calls").await?]),
                )
                .await?,
            )
            .await?;
        }
        if !world.get(&held, "timestamp").await?.is_none() {
            put_item(
                world,
                &msg,
                &text("timestamp"),
                world.get(&held, "timestamp").await?,
            )
            .await?;
        }
        if !world.get(&held, "row_id").await?.is_none() {
            put_item(
                world,
                &msg,
                &text("_row_id"),
                call(
                    world,
                    "builtins:int",
                    Args::new([world.get(&held, "row_id").await?]),
                )
                .await?,
            )
            .await?;
        }
        if world.is_true(&world.get(&held, "persisted").await?).await? {
            put_item(world, &msg, &text("_db_persisted"), Val::Bool(true)).await?;
        }
        if !world.get(&held, "db_row_snapshot").await?.is_none() {
            let new_2 = world.get(&held, "db_row_snapshot").await?;
            put_item(
                world,
                &msg,
                &world
                    .look_up("persistence.sqlite.conversation.messages:DB_ROW_SNAPSHOT")
                    .await?,
                new_2,
            )
            .await?;
        }
        if !world.get(&held, "message_uid").await?.is_none() {
            put_item(
                world,
                &msg,
                &text("message_uid"),
                world.get(&held, "message_uid").await?,
            )
            .await?;
        }
        if world
            .is_true(&world.get(&held, "absorbed_row_ids").await?)
            .await?
        {
            put_item(
                world,
                &msg,
                &text("_absorbed_row_ids"),
                list({
                    let mut all_3 = Vec::new();
                    let mut each_4 =
                        Each::of(world, &world.get(&held, "absorbed_row_ids").await?).await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let i = thing_5;
                        all_3.push(call(world, "builtins:int", Args::new([i.clone()])).await?);
                    }
                    all_3
                }),
            )
            .await?;
        }
        if world
            .is_true(&world.get(&held, "merged_durable_rows").await?)
            .await?
        {
            let new_6 = world.get(&held, "merged_durable_rows").await?;
            put_item(
                world,
                &msg,
                &world
                    .look_up("persistence.sqlite.conversation.messages:MERGED_DURABLE_ROWS")
                    .await?,
                new_6,
            )
            .await?;
        }
        if world
            .is_true(&world.get(&held, "retired_durable_rows").await?)
            .await?
        {
            let new_10 = list({
                let mut all_7 = Vec::new();
                let mut each_8 =
                    Each::of(world, &world.get(&held, "retired_durable_rows").await?).await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let row = thing_9;
                    all_7.push(
                        call(
                            world,
                            "persistence.sqlite.conversation.messages:_held_dict",
                            Args::new([row.clone()]),
                        )
                        .await?,
                    );
                }
                all_7
            });
            put_item(
                world,
                &msg,
                &world
                    .look_up("persistence.sqlite.conversation.messages:RETIRED_DURABLE_ROWS")
                    .await?,
                new_10,
            )
            .await?;
        }
        if world
            .is_true(&world.get(&held, "tool_call_ids").await?)
            .await?
        {
            put_item(
                world,
                &msg,
                &text("tool_call_ids"),
                call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&held, "tool_call_ids").await?]),
                )
                .await?,
            )
            .await?;
        }
        if world.is_true(&world.get(&held, "own_row").await?).await? {
            let new_11 = Val::Bool(true);
            put_item(
                world,
                &msg,
                &world
                    .look_up("persistence.sqlite.conversation.messages:OWN_ROW")
                    .await?,
                new_11,
            )
            .await?;
        }
        if world
            .is_true(&world.get(&held, "retired_row").await?)
            .await?
        {
            let new_12 = Val::Bool(true);
            put_item(
                world,
                &msg,
                &world
                    .look_up("persistence.sqlite.conversation.messages:RETIRED_ROW")
                    .await?,
                new_12,
            )
            .await?;
        }
        Ok(msg.clone())
    })
}

/// `persistence.sqlite.conversation.messages:_pruned_original`
fn pruned_original(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let change_ = locals.take("change");
        let before = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "persistence.sqlite.conversation.messages:_message_dict",
                            Args::new([world.get(&change_, "before").await?]),
                        )
                        .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let key = part_4;
                let value = part_5;
                if !(!contains(
                    world,
                    &Val::tuple([
                        text("_row_id"),
                        world
                            .look_up("persistence.sqlite.conversation.messages:DB_ROW_SNAPSHOT")
                            .await?,
                    ]),
                    &key,
                )
                .await?)
                {
                    continue;
                }
                new_1.put(key.clone(), value.clone());
            }
            new_1.done()
        };
        Ok({
            let new_6 = NewDict::default();
            new_6.all(&before, world).await?;
            new_6
                .all(
                    &call(
                        world,
                        "persistence.sqlite.conversation.messages:_held_dict",
                        Args::new([world.get(&change_, "original").await?]),
                    )
                    .await?,
                    world,
                )
                .await?;
            new_6.done()
        })
    })
}

/// `persistence.sqlite.conversation.messages:_transcript_row`
fn transcript_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        call(
            world,
            "persistence.sqlite.conversation.messages:TranscriptRow",
            Args::default()
                .with(
                    "id",
                    call(
                        world,
                        "persistence.sqlite.conversation.messages:MessageId",
                        Args::new([call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &row, &text("id")).await?]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .with(
                    "session_id",
                    call(
                        world,
                        "persistence.sqlite.conversation.messages:SessionId",
                        Args::new([item(world, &row, &text("session_id")).await?]),
                    )
                    .await?,
                )
                .with("role", item(world, &row, &text("role")).await?)
                .with(
                    "content",
                    world
                        .call(&row, "get", Args::new([text("content")]))
                        .await?,
                )
                .with("timestamp", item(world, &row, &text("timestamp")).await?)
                .with(
                    "visibility",
                    call(
                        world,
                        "persistence.sqlite.conversation.messages:_visibility",
                        Args::new([
                            world.call(&row, "get", Args::new([text("active")])).await?,
                            world
                                .call(&row, "get", Args::new([text("compacted")]))
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .with(
                    "tool_call_id",
                    world
                        .call(&row, "get", Args::new([text("tool_call_id")]))
                        .await?,
                )
                .with(
                    "tool_calls",
                    world
                        .call(&row, "get", Args::new([text("tool_calls")]))
                        .await?,
                )
                .with(
                    "tool_name",
                    world
                        .call(&row, "get", Args::new([text("tool_name")]))
                        .await?,
                )
                .with(
                    "effect_disposition",
                    world
                        .call(&row, "get", Args::new([text("effect_disposition")]))
                        .await?,
                )
                .with(
                    "token_count",
                    world
                        .call(&row, "get", Args::new([text("token_count")]))
                        .await?,
                )
                .with(
                    "finish_reason",
                    world
                        .call(&row, "get", Args::new([text("finish_reason")]))
                        .await?,
                )
                .with(
                    "reasoning",
                    world
                        .call(&row, "get", Args::new([text("reasoning")]))
                        .await?,
                )
                .with(
                    "reasoning_content",
                    world
                        .call(&row, "get", Args::new([text("reasoning_content")]))
                        .await?,
                )
                .with(
                    "reasoning_details",
                    world
                        .call(&row, "get", Args::new([text("reasoning_details")]))
                        .await?,
                )
                .with(
                    "codex_reasoning_items",
                    world
                        .call(&row, "get", Args::new([text("codex_reasoning_items")]))
                        .await?,
                )
                .with(
                    "codex_message_items",
                    world
                        .call(&row, "get", Args::new([text("codex_message_items")]))
                        .await?,
                )
                .with(
                    "platform_message_id",
                    world
                        .call(&row, "get", Args::new([text("platform_message_id")]))
                        .await?,
                )
                .with(
                    "observed",
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(&row, "get", Args::new([text("observed")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "compressed_summary",
                    Val::Bool(matches!(
                        world
                            .call(&row, "get", Args::new([text("_compressed_summary")]))
                            .await?,
                        Val::Bool(true)
                    )),
                )
                .with(
                    "api_content",
                    world
                        .call(&row, "get", Args::new([text("api_content")]))
                        .await?,
                )
                .with(
                    "display_kind",
                    world
                        .call(&row, "get", Args::new([text("display_kind")]))
                        .await?,
                )
                .with(
                    "display_metadata",
                    world
                        .call(&row, "get", Args::new([text("display_metadata")]))
                        .await?,
                )
                .with(
                    "message_uid",
                    world
                        .call(&row, "get", Args::new([text("message_uid")]))
                        .await?,
                )
                .with(
                    "absorbed_message_uids",
                    world
                        .call(&row, "get", Args::new([text("absorbed_message_uids")]))
                        .await?,
                )
                .with(
                    "tool_call_uids",
                    world
                        .call(&row, "get", Args::new([text("tool_call_uids")]))
                        .await?,
                )
                .with(
                    "tool_call_uid",
                    world
                        .call(&row, "get", Args::new([text("tool_call_uid")]))
                        .await?,
                )
                .with(
                    "content_truncated",
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(&row, "get", Args::new([text("content_truncated")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "content_bytes",
                    world
                        .call(&row, "get", Args::new([text("content_bytes")]))
                        .await?,
                )
                .with(
                    "content_chars",
                    world
                        .call(&row, "get", Args::new([text("content_chars")]))
                        .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:_sidecar`
fn sidecar(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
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
                    return Ok(Flow::Return(value.clone()));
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

/// `persistence.sqlite.conversation.messages:_message_record`
fn message_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let mut metadata = world
            .call(&row, "get", Args::new([text("display_metadata")]))
            .await?;
        if world
            .is_instance(&metadata, &world.name("builtins:dict")?)
            .await?
        {
            metadata = {
                let first_1 = {
                    let new_2 = NewDict::default();
                    let mut each_3 = Each::of(
                        world,
                        &world.call(&metadata, "items", Args::default()).await?,
                    )
                    .await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let [part_5, part_6] = unpack(world, &thing_4).await?;
                        let key = part_5;
                        let value = part_6;
                        if !(!equal(world, &key, &text("reactions")).await?) {
                            continue;
                        }
                        new_2.put(key.clone(), value.clone());
                    }
                    new_2.done()
                };
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::None
                }
            };
        }
        call(
            world,
            "persistence.sqlite.conversation.messages:MessageRecord",
            Args::default()
                .with(
                    "id",
                    call(
                        world,
                        "persistence.sqlite.conversation.messages:MessageId",
                        Args::new([call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &row, &text("id")).await?]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .with("role", item(world, &row, &text("role")).await?)
                .with(
                    "content",
                    world
                        .call(&row, "get", Args::new([text("content")]))
                        .await?,
                )
                .with(
                    "timestamp",
                    call(
                        world,
                        "builtins:float",
                        Args::new([item(world, &row, &text("timestamp")).await?]),
                    )
                    .await?,
                )
                .with(
                    "tool_calls",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([{
                            let first_7 = world
                                .call(&row, "get", Args::new([text("tool_calls")]))
                                .await?;
                            if world.is_true(&first_7).await? {
                                first_7
                            } else {
                                Val::tuple([])
                            }
                        }]),
                    )
                    .await?,
                )
                .with(
                    "tool_name",
                    world
                        .call(&row, "get", Args::new([text("tool_name")]))
                        .await?,
                )
                .with(
                    "tool_call_id",
                    world
                        .call(&row, "get", Args::new([text("tool_call_id")]))
                        .await?,
                )
                .with(
                    "display_kind",
                    world
                        .call(&row, "get", Args::new([text("display_kind")]))
                        .await?,
                )
                .with(
                    "compressed_summary",
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(&row, "get", Args::new([text("_compressed_summary")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "visibility",
                    call(
                        world,
                        "persistence.sqlite.conversation.messages:_visibility",
                        Args::new([
                            world.call(&row, "get", Args::new([text("active")])).await?,
                            world
                                .call(&row, "get", Args::new([text("compacted")]))
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .with(
                    "api_content",
                    world
                        .call(&row, "get", Args::new([text("api_content")]))
                        .await?,
                )
                .with("display_metadata", metadata.clone())
                .with(
                    "platform_message_id",
                    world
                        .call(&row, "get", Args::new([text("platform_message_id")]))
                        .await?,
                )
                .with(
                    "observed",
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(&row, "get", Args::new([text("observed")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "effect_disposition",
                    world
                        .call(&row, "get", Args::new([text("effect_disposition")]))
                        .await?,
                )
                .with(
                    "finish_reason",
                    world
                        .call(&row, "get", Args::new([text("finish_reason")]))
                        .await?,
                )
                .with(
                    "reasoning",
                    world
                        .call(&row, "get", Args::new([text("reasoning")]))
                        .await?,
                )
                .with(
                    "reasoning_content",
                    world
                        .call(&row, "get", Args::new([text("reasoning_content")]))
                        .await?,
                )
                .all_named(
                    &{
                        let new_8 = NewDict::default();
                        let mut each_9 = Each::of(
                            world,
                            &world
                                .look_up("persistence.sqlite.conversation.messages:_SIDECARS")
                                .await?,
                        )
                        .await?;
                        while let Some(thing_10) = each_9.next(world).await? {
                            let name = thing_10;
                            new_8.put(
                                name.clone(),
                                call(
                                    world,
                                    "persistence.sqlite.conversation.messages:_sidecar",
                                    Args::new([world
                                        .call(&row, "get", Args::new([name.clone()]))
                                        .await?]),
                                )
                                .await?,
                            );
                        }
                        new_8.done()
                    },
                    world,
                )
                .await?
                .with(
                    "message_uid",
                    world
                        .call(&row, "get", Args::new([text("message_uid")]))
                        .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:_conversation`
fn conversation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        call(world, "builtins:tuple", Args::new([list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &messages).await?;
while let Some(thing_3) = each_2.next(world).await? {
let m = thing_3;
all_1.push(world.call(&world.look_up("persistence.sqlite.conversation.messages:ConversationMessage").await?, "from_openai_message", Args::new([m.clone()])).await?);
}
all_1 })])).await
    })
}

/// `persistence.sqlite.conversation.messages:_stamp`
fn stamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let stored = locals.take("stored");
        let row_id = call(
            world,
            "builtins:int",
            Args::new([item(world, &msg, &text("_row_id")).await?]),
        )
        .await?;
        let mut timestamp = world
            .call(&msg, "get", Args::new([text("timestamp")]))
            .await?;
        if timestamp.is_none() {
            timestamp = item(
                world,
                &item(world, &stored, &row_id).await?,
                &text("timestamp"),
            )
            .await?;
        }
        call(
            world,
            "persistence.sqlite.conversation.messages:RowStamp",
            Args::default()
                .with(
                    "id",
                    call(
                        world,
                        "persistence.sqlite.conversation.messages:MessageId",
                        Args::new([row_id.clone()]),
                    )
                    .await?,
                )
                .with(
                    "timestamp",
                    call(world, "builtins:float", Args::new([timestamp.clone()])).await?,
                )
                .with(
                    "db_row_snapshot",
                    world
                        .call(
                            &msg,
                            "get",
                            Args::new([world
                                .look_up("persistence.sqlite.conversation.messages:DB_ROW_SNAPSHOT")
                                .await?]),
                        )
                        .await?,
                )
                .with("message_uid", {
                    let first_2 = world
                        .call(&msg, "get", Args::new([text("message_uid")]))
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        {
                            let first_1 = world
                                .call(
                                    &world
                                        .call(
                                            &stored,
                                            "get",
                                            Args::new([row_id.clone(), NewDict::default().done()]),
                                        )
                                        .await?,
                                    "get",
                                    Args::new([text("message_uid")]),
                                )
                                .await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        }
                    }
                })
                .with(
                    "tool_call_uids",
                    world
                        .call(&msg, "get", Args::new([text("_tool_call_uids")]))
                        .await?,
                )
                .with(
                    "tool_call_uid",
                    world
                        .call(&msg, "get", Args::new([text("_tool_call_uid")]))
                        .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:_append_chunk`
fn append_chunk(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let messages = locals.shared("messages");
        let guards = locals.shared("guards");
        if !world.is_true(&messages.get()).await? {
            return Ok(Val::Int(0));
        }
        let do_ = world.closure(
            "persistence.sqlite.conversation.messages:_append_chunk.<locals>._do",
            &[],
            append_chunk_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("guards", &guards),
                ("holder", &holder),
                ("messages", &messages),
                ("session_id", &session_id),
            ],
        );
        call(
            world,
            "persistence.sqlite.conversation.messages:_execute_transcript_write",
            Args::new([holder.get(), do_.clone(), messages.get()]).with(
                "patience_s",
                world
                    .get(&holder.get(), "_TRANSCRIPT_WRITE_PATIENCE_S")
                    .await?,
            ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:_append_chunk.<locals>._do`
fn append_chunk_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let guards = locals.shared("guards");
        let holder = locals.shared("holder");
        let messages = locals.shared("messages");
        let session_id = locals.shared("session_id");
        let inserted = call(
            world,
            "persistence.sqlite.conversation.messages:_append_messages_in_transaction",
            Args::new([holder.get(), conn.clone(), session_id.get(), messages.get()])
                .all_named(&guards.get(), world)
                .await?,
        )
        .await?;
        let mut row = Val::None;
        let mut each_1 = Each::of(world, &messages.get()).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let msg = thing_2;
            if world.is_true(&world.call(&msg, "get", Args::new([world.look_up("persistence.sqlite.conversation.messages:RESTORED_FROM_STORE").await?])).await?).await? && world.is_true(&world.call(&msg, "get", Args::new([world.look_up("persistence.sqlite.conversation.messages:_DB_PERSISTED_MARKER").await?])).await?).await? && (!contains(world, &msg, &text("_row_id")).await?) {
row = call(world, "persistence.sqlite.conversation.messages:_active_logical_message_row", Args::new([conn.clone(), session_id.get(), item(world, &msg, &text("role")).await?, call(world, "persistence.sqlite.conversation.messages:message_uid_or_none", Args::new([msg.clone()])).await?])).await?;
if !row.is_none() {
world.call(&msg, "update", Args::new([{ let new_3 = NewDict::default();
new_3.put(text("_row_id"), call(world, "builtins:int", Args::new([item(world, &row, &text("id")).await?])).await?);
new_3.put(text("timestamp"), item(world, &row, &text("timestamp")).await?);
new_3.put(world.look_up("persistence.sqlite.conversation.messages:DB_ROW_SNAPSHOT").await?, call(world, "persistence.sqlite.conversation.messages:transcript_row_snapshot", Args::new([row.clone()])).await?);
new_3.done() }])).await?;
call(world, "persistence.sqlite.conversation.messages:_restore_row_identity", Args::new([row.clone(), msg.clone()])).await?;
}
}
        }
        Ok(inserted.clone())
    })
}

/// `persistence.sqlite.conversation.messages:_row_outcomes`
fn row_outcomes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let count = locals.take("count");
        let fresh = call(
            world,
            "builtins:set",
            Args::new([item(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([set(world, {
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(world, &rows).await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let row_2 = thing_3;
                            all_1.push(
                                call(
                                    world,
                                    "builtins:int",
                                    Args::new([item(world, &row_2, &text("_row_id")).await?]),
                                )
                                .await?,
                            );
                        }
                        all_1
                    })
                    .await?])
                    .with("reverse", Val::Bool(true)),
                )
                .await?,
                &slice(world, Val::None, count.clone(), Val::None).await?,
            )
            .await?]),
        )
        .await?;
        let outcomes = list(vec![]);
        let mut disposition = Val::None;
        let mut each_4 = Each::of(world, &rows).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let row = thing_5;
            let [part_6, part_7] = unpack(
                world,
                &Val::tuple([
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &row, &text("_row_id")).await?]),
                    )
                    .await?,
                    world
                        .call(&row, "get", Args::new([text("_canonical_row")]))
                        .await?,
                ]),
            )
            .await?;
            let row_id = part_6;
            let canonical = part_7;
            if contains(world, &fresh, &row_id).await? {
                disposition = world
                    .get(
                        &world
                            .look_up("persistence.sqlite.conversation.messages:RowDisposition")
                            .await?,
                        "APPENDED",
                    )
                    .await?;
            } else if !canonical.is_none()
                && !(world
                    .is_true(
                        &world
                            .call(&canonical, "get", Args::new([text("_metadata_only")]))
                            .await?,
                    )
                    .await?)
            {
                disposition = world
                    .get(
                        &world
                            .look_up("persistence.sqlite.conversation.messages:RowDisposition")
                            .await?,
                        "ADOPTED",
                    )
                    .await?;
            } else {
                disposition = world
                    .get(
                        &world
                            .look_up("persistence.sqlite.conversation.messages:RowDisposition")
                            .await?,
                        "REPAIRED",
                    )
                    .await?;
            }
            world.call(&outcomes, "append", Args::new([call(world, "persistence.sqlite.conversation.messages:RowOutcome", Args::default().with("id", call(world, "persistence.sqlite.conversation.messages:MessageId", Args::new([row_id.clone()])).await?).with("disposition", disposition.clone()).with("timestamp", call(world, "builtins:float", Args::new([item(world, &row, &text("timestamp")).await?])).await?).with("db_row_snapshot", call(world, "builtins:str", Args::new([{ let first_8 = world.call(&row, "get", Args::new([world.look_up("persistence.sqlite.conversation.messages:DB_ROW_SNAPSHOT").await?])).await?;
if world.is_true(&first_8).await? { first_8 } else { text("") } }])).await?).with("canonical_row", canonical.clone()).with("message_uid", world.call(&row, "get", Args::new([text("message_uid")])).await?).with("tool_call_uids", world.call(&row, "get", Args::new([text("_tool_call_uids")])).await?).with("tool_call_uid", world.call(&row, "get", Args::new([text("_tool_call_uid")])).await?)).await?])).await?;
        }
        call(world, "builtins:tuple", Args::new([outcomes.clone()])).await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.__init__`
fn sqlite_message_repository_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = locals.take("store");
        world.set(&this, "_store", store.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.append`
fn sqlite_message_repository_append(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let message = locals.take("message");
        let turn_lease_holder = locals.take("turn_lease_holder");
        let turn_lease_ttl_seconds = locals.take("turn_lease_ttl_seconds");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let msg = call(
            world,
            "persistence.sqlite.conversation.messages:_message_dict",
            Args::new([message.clone()]),
        )
        .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.messages:MessageId",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.messages:append_message",
                        Args::new([
                            holder.clone(),
                            session_id.clone(),
                            world.get(&message, "role").await?,
                        ])
                        .with("content", world.get(&message, "content").await?)
                        .with("tool_name", world.get(&message, "tool_name").await?)
                        .with(
                            "tool_calls",
                            world
                                .call(&msg, "get", Args::new([text("tool_calls")]))
                                .await?,
                        )
                        .with("tool_call_id", world.get(&message, "tool_call_id").await?)
                        .with("token_count", world.get(&message, "token_count").await?)
                        .with("finish_reason", world.get(&message, "finish_reason").await?)
                        .with("reasoning", world.get(&message, "reasoning").await?)
                        .with(
                            "reasoning_content",
                            world.get(&message, "reasoning_content").await?,
                        )
                        .with(
                            "reasoning_details",
                            world.get(&message, "reasoning_details").await?,
                        )
                        .with(
                            "codex_reasoning_items",
                            world.get(&message, "codex_reasoning_items").await?,
                        )
                        .with(
                            "codex_message_items",
                            world.get(&message, "codex_message_items").await?,
                        )
                        .with(
                            "platform_message_id",
                            world.get(&message, "platform_message_id").await?,
                        )
                        .with("observed", world.get(&message, "observed").await?)
                        .with(
                            "effect_disposition",
                            world.get(&message, "effect_disposition").await?,
                        )
                        .with(
                            "_compressed_summary",
                            world.get(&message, "compressed_summary").await?,
                        )
                        .with("timestamp", world.get(&message, "timestamp").await?)
                        .with("api_content", world.get(&message, "api_content").await?)
                        .with("display_kind", world.get(&message, "display_kind").await?)
                        .with(
                            "display_metadata",
                            world
                                .call(&msg, "get", Args::new([text("display_metadata")]))
                                .await?,
                        )
                        .with("turn_lease_holder", turn_lease_holder.clone())
                        .with("turn_lease_ttl_seconds", turn_lease_ttl_seconds.clone())
                        .with("message_uid", world.get(&message, "message_uid").await?),
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.append_batch`
fn sqlite_message_repository_append_batch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let messages = locals.take("messages");
        let turn_lease_holder = locals.take("turn_lease_holder");
        let chunk_rows = locals.take("chunk_rows");
        let turn_lease_ttl_seconds = locals.take("turn_lease_ttl_seconds");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let dicts = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &messages).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let m = thing_3;
                all_1.push(
                    call(
                        world,
                        "persistence.sqlite.conversation.messages:_message_dict",
                        Args::new([m.clone()]),
                    )
                    .await?,
                );
            }
            all_1
        });
        let mut chunks = list(vec![dicts.clone()]);
        if !chunk_rows.is_none()
            && (ordered(
                world,
                &call(world, "builtins:len", Args::new([dicts.clone()])).await?,
                &chunk_rows,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            let tool_uid_index = NewDict::default().done();
            let mut each_4 = Each::of(world, &dicts).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let msg = thing_5;
                call(
                    world,
                    "persistence.sqlite.conversation.messages:_stamp_tool_call_uids",
                    Args::new([
                        msg.clone(),
                        call(
                            world,
                            "persistence.sqlite.conversation.messages:_parse_tool_calls",
                            Args::new([world
                                .call(&msg, "get", Args::new([text("tool_calls")]))
                                .await?]),
                        )
                        .await?,
                        tool_uid_index.clone(),
                    ]),
                )
                .await?;
            }
            chunks = list({
                let mut all_6 = Vec::new();
                let mut each_7 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:range",
                        Args::new([
                            Val::Int(0),
                            call(world, "builtins:len", Args::new([dicts.clone()])).await?,
                            chunk_rows.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let start = thing_8;
                    all_6.push(
                        item(
                            world,
                            &dicts,
                            &slice(
                                world,
                                start.clone(),
                                op(world, Op::Add, &start, &chunk_rows).await?,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                    );
                }
                all_6
            });
        }
        let committed = list(vec![]);
        let mut done_9 = block(async {
            let scope_10 = call(
                world,
                "persistence.sqlite.conversation.messages:_refusals",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
            enter(world, &scope_10).await?;
            let done_11 = block(async {
                let mut each_12 = Each::of(world, &chunks).await?;
                while let Some(thing_13) = each_12.next(world).await? {
                    let chunk = thing_13;
                    let inserted = call(
                        world,
                        "persistence.sqlite.conversation.messages:_append_chunk",
                        Args::new([holder.clone(), session_id.clone(), chunk.clone()])
                            .with("turn_lease_holder", turn_lease_holder.clone())
                            .with("turn_lease_ttl_seconds", turn_lease_ttl_seconds.clone()),
                    )
                    .await?;
                    world
                        .call(
                            &committed,
                            "extend",
                            Args::new([call(
                                world,
                                "persistence.sqlite.conversation.messages:_row_outcomes",
                                Args::new([chunk.clone(), inserted.clone()]),
                            )
                            .await?]),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_10, done_11).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_14) = &done_9 {
            let error_14 = error_14.clone();
            if takes(world, &error_14, &world.name("builtins:BaseException")?).await? {
                let exc = Val::from(error_14.clone());
                done_9 = block(async {
world.set(&exc, "batch_progress", call(world, "persistence.sqlite.conversation.messages:BatchAppendProgress", Args::default().with("outcomes", call(world, "builtins:tuple", Args::new([committed.clone()])).await?).with("uids", call(world, "builtins:tuple", Args::new([list({ let mut all_15 = Vec::new();
let mut each_16 = Each::of(world, &dicts).await?;
while let Some(thing_17) = each_16.next(world).await? {
let msg_2 = thing_17;
all_15.push(call(world, "persistence.sqlite.conversation.messages:RowUids", Args::default().with("message_uid", { let first_18 = world.call(&msg_2, "get", Args::new([text("message_uid")])).await?;
if world.is_true(&first_18).await? { first_18 } else { Val::None } }).with("tool_call_uids", world.call(&msg_2, "get", Args::new([text("_tool_call_uids")])).await?).with("tool_call_uid", world.call(&msg_2, "get", Args::new([text("_tool_call_uid")])).await?)).await?);
}
all_15 })])).await?)).await?).await?;
return Err(error_14.clone());
}).await;
            }
        }
        done_9?;
        call(
            world,
            "persistence.sqlite.conversation.messages:BatchAppendResult",
            Args::default().with(
                "outcomes",
                call(world, "builtins:tuple", Args::new([committed.clone()])).await?,
            ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.record_tool_attempt`
fn sqlite_message_repository_record_tool_attempt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.shared("session_id");
        let message_uid = locals.shared("message_uid");
        let call_id = locals.shared("call_id");
        let call_uid = locals.shared("call_uid");
        let attempt_uid = locals.shared("attempt_uid");
        let turn_lease_holder = locals.shared("turn_lease_holder");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:all",
                    Args::new([Val::tuple([
                        message_uid.get(),
                        call_id.get(),
                        call_uid.get(),
                        attempt_uid.get(),
                        turn_lease_holder.get(),
                    ])]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let holder = Shared::of(
            world
                .call(
                    &world.get(&this, "_store").await?,
                    "holder",
                    Args::default(),
                )
                .await?,
        );
        let do_ = world.closure("persistence.sqlite.conversation.messages:SQLiteMessageRepository.record_tool_attempt.<locals>._do", &[], sqlite_message_repository_record_tool_attempt_do, vec![Param { name: "conn", kind: "", default: None }], &[("attempt_uid", &attempt_uid), ("call_id", &call_id), ("call_uid", &call_uid), ("holder", &holder), ("message_uid", &message_uid), ("session_id", &session_id), ("turn_lease_holder", &turn_lease_holder)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.get(), session_id.get()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&holder.get(), "_execute_write", Args::new([do_.clone()]))
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.record_tool_attempt.<locals>._do`
fn sqlite_message_repository_record_tool_attempt_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let attempt_uid = locals.shared("attempt_uid");
        let call_id = locals.shared("call_id");
        let call_uid = locals.shared("call_uid");
        let holder = locals.shared("holder");
        let message_uid = locals.shared("message_uid");
        let session_id = locals.shared("session_id");
        let turn_lease_holder = locals.shared("turn_lease_holder");
        call(
            world,
            "persistence.sqlite.conversation.messages:_check_transcript_write_guards",
            Args::new([holder.get(), conn.clone(), session_id.get(), Val::None])
                .with("turn_lease_holder", turn_lease_holder.get()),
        )
        .await?;
        let row = call(
            world,
            "persistence.sqlite.conversation.messages:_active_logical_message_row",
            Args::new([
                conn.clone(),
                session_id.get(),
                text("assistant"),
                message_uid.get(),
            ]),
        )
        .await?;
        if row.is_none()
            || (!equal(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "persistence.sqlite.conversation.messages:_uid_map",
                            Args::new([item(world, &row, &text("tool_call_uids")).await?]),
                        )
                        .await?,
                        "get",
                        Args::new([call_id.get()]),
                    )
                    .await?,
                &call_uid.get(),
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(equal(world, &world.get(&world.call(&conn, "execute", Args::new([text("INSERT INTO tool_attempts(request_row, call_uid, attempt_uid) VALUES (?, ?, ?) ON CONFLICT DO NOTHING"), Val::tuple([item(world, &row, &text("id")).await?, call_uid.get(), attempt_uid.get()])])).await?, "rowcount").await?, &Val::Int(1)).await?))
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.tool_attempt_counts`
fn sqlite_message_repository_tool_attempt_counts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.shared("session_id");
        let message_uid = locals.shared("message_uid");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let read = world.closure("persistence.sqlite.conversation.messages:SQLiteMessageRepository.tool_attempt_counts.<locals>._read", &[], sqlite_message_repository_tool_attempt_counts_read, vec![Param { name: "conn", kind: "", default: None }], &[("message_uid", &message_uid), ("session_id", &session_id)]);
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.get()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = world
                .call(&holder, "_read_retrying_ioerr", Args::new([read.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok({
            let new_3 = NewDict::default();
            let mut each_4 = Each::of(world, &rows).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let uid = part_6;
                let count = part_7;
                new_3.put(uid.clone(), count.clone());
            }
            new_3.done()
        })
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.tool_attempt_counts.<locals>._read`
fn sqlite_message_repository_tool_attempt_counts_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let message_uid = locals.shared("message_uid");
        let session_id = locals.shared("session_id");
        let row = call(
            world,
            "persistence.sqlite.conversation.messages:_active_logical_message_row",
            Args::new([
                conn.clone(),
                session_id.get(),
                text("assistant"),
                message_uid.get(),
            ]),
        )
        .await?;
        if row.is_none() {
            return Ok(list(vec![]));
        }
        world.call(&world.call(&conn, "execute", Args::new([text("SELECT call_uid, COUNT(*) FROM tool_attempts WHERE request_row = ? GROUP BY call_uid"), Val::tuple([item(world, &row, &text("id")).await?])])).await?, "fetchall", Args::default()).await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.append_delegation_delivery`
fn sqlite_message_repository_append_delegation_delivery(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let delivery = locals.take("delivery");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.messages:MessageId",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.messages:append_delegation_delivery",
                        Args::new([
                            holder.clone(),
                            session_id.clone(),
                            world.get(&delivery, "content").await?,
                            call(
                                world,
                                "builtins:dict",
                                Args::new([world.get(&delivery, "metadata").await?]),
                            )
                            .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.append_completion_note`
fn sqlite_message_repository_append_completion_note(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let admission_id = locals.take("admission_id");
        let content = locals.take("content");
        let display_kind = locals.take("display_kind");
        let metadata = locals.take("metadata");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.messages:MessageId",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.messages:append_completion_note",
                        Args::new([
                            holder.clone(),
                            session_id.clone(),
                            admission_id.clone(),
                            content.clone(),
                            display_kind.clone(),
                            call(world, "builtins:dict", Args::new([metadata.clone()])).await?,
                        ]),
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.replace_transcript`
fn sqlite_message_repository_replace_transcript(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let messages = locals.take("messages");
        let mode = locals.take("mode");
        let reject_active_turn_lease = locals.take("reject_active_turn_lease");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let dicts = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &messages).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let m = thing_3;
                all_1.push(
                    call(
                        world,
                        "persistence.sqlite.conversation.messages:_message_dict",
                        Args::new([m.clone()]),
                    )
                    .await?,
                );
            }
            all_1
        });
        let mut each_4 = Each::of(world, &dicts).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let msg = thing_5;
            world
                .call(
                    &msg,
                    "pop",
                    Args::new([
                        world
                            .look_up("persistence.sqlite.conversation.messages:DB_ROW_SNAPSHOT")
                            .await?,
                        Val::None,
                    ]),
                )
                .await?;
        }
        let mut stored = Val::None;
        let scope_6 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_6).await?;
        let done_7 = block(async {
            call(
                world,
                "persistence.sqlite.conversation.messages:replace_messages",
                Args::new([holder.clone(), session_id.clone(), dicts.clone()])
                    .with(
                        "active_only",
                        Val::Bool(is_same(
                            &mode,
                            &world
                                .get(
                                    &world
                                        .look_up(
                                            "persistence.sqlite.conversation.messages:ReplaceMode",
                                        )
                                        .await?,
                                    "PRESERVE_EXISTING_ARCHIVE",
                                )
                                .await?,
                        )),
                    )
                    .with(
                        "archive_dropped",
                        Val::Bool(is_same(
                            &mode,
                            &world
                                .get(
                                    &world
                                        .look_up(
                                            "persistence.sqlite.conversation.messages:ReplaceMode",
                                        )
                                        .await?,
                                    "ARCHIVE_DROPPED",
                                )
                                .await?,
                        )),
                    )
                    .with("reject_active_turn_lease", reject_active_turn_lease.clone()),
            )
            .await?;
            let kept = Val::Bool({
                let mut found_8 = false;
                let mut each_10 = Each::of(world, &dicts).await?;
                'search_9: while let Some(thing_11) = each_10.next(world).await? {
                    let m = thing_11;
                    if (world
                        .call(&m, "get", Args::new([text("timestamp")]))
                        .await?
                        .is_none())
                        || !(world
                            .is_true(
                                &world
                                    .call(&m, "get", Args::new([text("message_uid")]))
                                    .await?,
                            )
                            .await?)
                    {
                        found_8 = true;
                        break 'search_9;
                    }
                }
                found_8
            });
            stored = if world.is_true(&kept).await? {
                {
                    let new_12 = NewDict::default();
                    let mut each_13 = Each::of(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.conversation.messages:get_messages",
                            Args::new([holder.clone(), session_id.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_14) = each_13.next(world).await? {
                        let r = thing_14;
                        new_12.put(
                            call(
                                world,
                                "builtins:int",
                                Args::new([item(world, &r, &text("id")).await?]),
                            )
                            .await?,
                            r.clone(),
                        );
                    }
                    new_12.done()
                }
            } else {
                NewDict::default().done()
            };
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_6, done_7).await?;
        call(
            world,
            "persistence.sqlite.conversation.messages:ReplaceResult",
            Args::default().with(
                "rows",
                call(
                    world,
                    "builtins:tuple",
                    Args::new([list({
                        let mut all_15 = Vec::new();
                        let mut each_16 = Each::of(world, &dicts).await?;
                        while let Some(thing_17) = each_16.next(world).await? {
                            let m = thing_17;
                            all_15.push(
                                call(
                                    world,
                                    "persistence.sqlite.conversation.messages:_stamp",
                                    Args::new([m.clone(), stored.clone()]),
                                )
                                .await?,
                            );
                        }
                        all_15
                    })]),
                )
                .await?,
            ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.clear_transcript`
fn sqlite_message_repository_clear_transcript(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "persistence.sqlite.conversation.messages:clear_messages",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.rewind_user_turn`
fn sqlite_message_repository_rewind_user_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let user_ordinal = locals.take("user_ordinal");
        let warm_history = locals.take("warm_history");
        let require_retryable = locals.take("require_retryable");
        let require_composite = locals.take("require_composite");
        let adopt_row_ids = locals.take("adopt_row_ids");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut outcome = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            outcome = call(
                world,
                "persistence.sqlite.conversation.messages:rewind_user_turn",
                Args::new([holder.clone(), session_id.clone(), user_ordinal.clone()])
                    .with(
                        "warm_history",
                        if warm_history.is_none() {
                            Val::None
                        } else {
                            list({
                                let mut all_3 = Vec::new();
                                let mut each_4 = Each::of(world, &warm_history).await?;
                                while let Some(thing_5) = each_4.next(world).await? {
                                    let m = thing_5;
                                    all_3.push(
                                        call(world, "builtins:dict", Args::new([m.clone()]))
                                            .await?,
                                    );
                                }
                                all_3
                            })
                        },
                    )
                    .with("require_retryable", require_retryable.clone())
                    .with("require_composite", require_composite.clone())
                    .with("adopt_row_ids", adopt_row_ids.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.conversation.messages:UserTurnRewind",
            Args::default()
                .with(
                    "prefix",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([world.get(&outcome, "prefix").await?]),
                    )
                    .await?,
                )
                .with("live_view", world.get(&outcome, "live_view").await?)
                .with("live_text", world.get(&outcome, "live_text").await?)
                .with("rewound_count", world.get(&outcome, "rewound_count").await?)
                .with("turns_undone", world.get(&outcome, "turns_undone").await?),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.retain_refused_turn_for_display`
fn sqlite_message_repository_retain_refused_turn_for_display(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let notice = locals.take("notice");
        let boundary_row_id = locals.take("boundary_row_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.messages:retain_refused_turn_for_display",
                    Args::new([holder.clone(), session_id.clone()])
                        .with("notice", notice.clone())
                        .with("boundary_row_id", boundary_row_id.clone()),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.compact`
fn sqlite_message_repository_compact(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let replacement = locals.take("replacement");
        let watermark = locals.take("watermark");
        let carried_tail_count = locals.take("carried_tail_count");
        let lock_holder = locals.take("lock_holder");
        let model_config_patch = locals.take("model_config_patch");
        let carried = locals.take("carried");
        let coverage = locals.take("coverage");
        let held_for_cas = locals.take("held_for_cas");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let dicts = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &replacement).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let m = thing_3;
                all_1.push(
                    call(
                        world,
                        "persistence.sqlite.conversation.messages:_message_dict",
                        Args::new([m.clone()]),
                    )
                    .await?,
                );
            }
            all_1
        });
        let mut active = Val::None;
        let scope_4 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            active = call(
                world,
                "persistence.sqlite.conversation.messages:archive_and_compact",
                Args::new([holder.clone(), session_id.clone(), dicts.clone()])
                    .with(
                        "model_config_patch",
                        if model_config_patch.is_none() {
                            Val::None
                        } else {
                            call(
                                world,
                                "builtins:dict",
                                Args::new([model_config_patch.clone()]),
                            )
                            .await?
                        },
                    )
                    .with(
                        "watermark",
                        if watermark.is_none() {
                            Val::None
                        } else {
                            call(
                                world,
                                "builtins:int",
                                Args::new([{
                                    let first_6 = world.get(&watermark, "last_active").await?;
                                    if world.is_true(&first_6).await? {
                                        first_6
                                    } else {
                                        Val::Int(0)
                                    }
                                }]),
                            )
                            .await?
                        },
                    )
                    .with("lock_holder", lock_holder.clone())
                    .with("tail_count", carried_tail_count.clone())
                    .with("carried_messages", {
                        let first_7 = list({
                            let mut all_8 = Vec::new();
                            let mut each_9 = Each::of(world, &carried).await?;
                            while let Some(thing_10) = each_9.next(world).await? {
                                let m = thing_10;
                                all_8.push(
                                    call(
                                        world,
                                        "persistence.sqlite.conversation.messages:_held_dict",
                                        Args::new([m.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_8
                        });
                        if world.is_true(&first_7).await? {
                            first_7
                        } else {
                            Val::None
                        }
                    })
                    .with(
                        "covered_ids",
                        if coverage.is_none() {
                            Val::None
                        } else {
                            list({
                                let mut all_11 = Vec::new();
                                let mut each_12 =
                                    Each::of(world, &world.get(&coverage, "covered_ids").await?)
                                        .await?;
                                while let Some(thing_13) = each_12.next(world).await? {
                                    let i = thing_13;
                                    all_11.push(
                                        call(world, "builtins:int", Args::new([i.clone()])).await?,
                                    );
                                }
                                all_11
                            })
                        },
                    )
                    .with(
                        "unresolved_held",
                        if coverage.is_none() {
                            Val::None
                        } else {
                            list({
                                let mut all_14 = Vec::new();
                                let mut each_15 =
                                    Each::of(world, &world.get(&coverage, "unresolved").await?)
                                        .await?;
                                while let Some(thing_16) = each_15.next(world).await? {
                                    let m = thing_16;
                                    all_14.push(
                                        call(
                                            world,
                                            "persistence.sqlite.conversation.messages:_held_dict",
                                            Args::new([m.clone()]),
                                        )
                                        .await?,
                                    );
                                }
                                all_14
                            })
                        },
                    )
                    .with(
                        "held_for_cas",
                        if held_for_cas.is_none() {
                            Val::None
                        } else {
                            list({
                                let mut all_17 = Vec::new();
                                let mut each_18 = Each::of(world, &held_for_cas).await?;
                                while let Some(thing_19) = each_18.next(world).await? {
                                    let m = thing_19;
                                    all_17.push(
                                        call(
                                            world,
                                            "persistence.sqlite.conversation.messages:_held_dict",
                                            Args::new([m.clone()]),
                                        )
                                        .await?,
                                    );
                                }
                                all_17
                            })
                        },
                    ),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_4, done_5).await?;
        call(
            world,
            "persistence.sqlite.conversation.messages:CompactionResult",
            Args::default().with("active_count", active.clone()).with(
                "rows",
                call(
                    world,
                    "builtins:tuple",
                    Args::new([list({
                        let mut all_20 = Vec::new();
                        let mut each_21 = Each::of(world, &dicts).await?;
                        while let Some(thing_22) = each_21.next(world).await? {
                            let m = thing_22;
                            all_20.push(
                                call(
                                    world,
                                    "persistence.sqlite.conversation.messages:_stamp",
                                    Args::new([m.clone(), NewDict::default().done()]),
                                )
                                .await?,
                            );
                        }
                        all_20
                    })]),
                )
                .await?,
            ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.rewrite_pruned_rows`
fn sqlite_message_repository_rewrite_pruned_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let changes = locals.take("changes");
        let model_config_patch = locals.take("model_config_patch");
        let turn_lease_holder = locals.take("turn_lease_holder");
        let turn_lease_ttl_seconds = locals.take("turn_lease_ttl_seconds");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let pairs = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &changes).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let c = thing_3;
                all_1.push(Val::tuple([
                    call(
                        world,
                        "persistence.sqlite.conversation.messages:_pruned_original",
                        Args::new([c.clone()]),
                    )
                    .await?,
                    call(
                        world,
                        "persistence.sqlite.conversation.messages:_message_dict",
                        Args::new([world.get(&c, "replacement").await?]),
                    )
                    .await?,
                ]));
            }
            all_1
        });
        let mut each_4 = Each::of(world, &pairs).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7] = unpack(world, &thing_5).await?;
            let _unused = part_6;
            let replacement = part_7;
            world
                .call(
                    &replacement,
                    "pop",
                    Args::new([
                        world
                            .look_up("persistence.sqlite.conversation.messages:DB_ROW_SNAPSHOT")
                            .await?,
                        Val::None,
                    ]),
                )
                .await?;
        }
        let mut rewritten = Val::None;
        let scope_8 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_8).await?;
        let done_9 = block(async {
            rewritten = call(
                world,
                "persistence.sqlite.conversation.messages:rewrite_pruned_rows",
                Args::new([holder.clone(), session_id.clone(), pairs.clone()])
                    .with(
                        "model_config_patch",
                        if model_config_patch.is_none() {
                            Val::None
                        } else {
                            call(
                                world,
                                "builtins:dict",
                                Args::new([model_config_patch.clone()]),
                            )
                            .await?
                        },
                    )
                    .with("turn_lease_holder", turn_lease_holder.clone())
                    .with("turn_lease_ttl_seconds", turn_lease_ttl_seconds.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_8, done_9).await?;
        call(world, "persistence.sqlite.conversation.messages:PruneRewriteResult", Args::default().with("rewritten", rewritten.clone()).with("snapshots", call(world, "builtins:tuple", Args::new([list({ let mut all_10 = Vec::new();
let mut each_11 = Each::of(world, &pairs).await?;
while let Some(thing_12) = each_11.next(world).await? {
let [part_13, part_14] = unpack(world, &thing_12).await?;
let _unused = part_13;
let replacement_2 = part_14;
all_10.push(world.call(&replacement_2, "get", Args::new([world.look_up("persistence.sqlite.conversation.messages:DB_ROW_SNAPSHOT").await?])).await?);
}
all_10 })])).await?)).await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.purge_stale_tool_call_markers`
fn sqlite_message_repository_purge_stale_tool_call_markers(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let dry_run = locals.take("dry_run");
        let backup = locals.take("backup");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut report = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            report = call(
                world,
                "persistence.sqlite.conversation.messages:purge_stale_tool_call_markers",
                Args::new([holder.clone()])
                    .with("dry_run", dry_run.clone())
                    .with("backup", backup.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.conversation.messages:MarkerPurgeReport",
            Args::default()
                .with("dry_run", item(world, &report, &text("dry_run")).await?)
                .with(
                    "rows_affected",
                    item(world, &report, &text("rows_affected")).await?,
                )
                .with(
                    "row_ids",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_3 = Vec::new();
                            let mut each_4 =
                                Each::of(world, &item(world, &report, &text("row_ids")).await?)
                                    .await?;
                            while let Some(thing_5) = each_4.next(world).await? {
                                let i = thing_5;
                                all_3.push(
                                    call(
                                        world,
                                        "persistence.sqlite.conversation.messages:MessageId",
                                        Args::new([i.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_3
                        })]),
                    )
                    .await?,
                )
                .with(
                    "backup_path",
                    item(world, &report, &text("backup_path")).await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.set_user_message_content`
fn sqlite_message_repository_set_user_message_content(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let message_id = locals.take("message_id");
        let content = locals.take("content");
        let display_metadata = locals.take("display_metadata");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let metadata = if !display_metadata.is_none() {
            call(
                world,
                "builtins:dict",
                Args::new([display_metadata.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.messages:set_user_message_content",
                        Args::new([
                            holder.clone(),
                            session_id.clone(),
                            message_id.clone(),
                            content.clone(),
                            metadata.clone(),
                        ]),
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.deactivate_message`
fn sqlite_message_repository_deactivate_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let message_id = locals.take("message_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.messages:deactivate_message",
                        Args::new([holder.clone(), session_id.clone(), message_id.clone()]),
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.deactivate_messages_by_display_kind`
fn sqlite_message_repository_deactivate_messages_by_display_kind(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let display_kind = locals.take("display_kind");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.messages:deactivate_messages_by_display_kind",
                    Args::new([holder.clone(), session_id.clone(), display_kind.clone()]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.pending_reply_holds`
fn sqlite_message_repository_pending_reply_holds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        call(
            world,
            "persistence.sqlite.conversation.messages:pending_reply_holds",
            Args::new([
                world
                    .call(
                        &world.get(&this, "_store").await?,
                        "holder",
                        Args::default(),
                    )
                    .await?,
                session_id.clone(),
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.settle_reply_visibility`
fn sqlite_message_repository_settle_reply_visibility(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let message_id = locals.take("message_id");
        let turn_id = locals.take("turn_id");
        let hidden = locals.take("hidden");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.messages:settle_reply_visibility",
                    Args::new([holder.clone(), session_id.clone(), message_id.clone()])
                        .with("turn_id", turn_id.clone())
                        .with("hidden", hidden.clone()),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.set_latest_matching_message_display_kind`
fn sqlite_message_repository_set_latest_matching_message_display_kind(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let role = locals.take("role");
        let content = locals.take("content");
        let display_kind = locals.take("display_kind");
        let display_metadata = locals.take("display_metadata");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
return Ok(Flow::Return(call(world, "persistence.sqlite.conversation.messages:set_latest_matching_message_display_kind", Args::new([holder.clone(), session_id.clone()]).with("role", role.clone()).with("content", content.clone()).with("display_kind", display_kind.clone()).with("display_metadata", if display_metadata.is_none() { Val::None } else { call(world, "builtins:dict", Args::new([display_metadata.clone()])).await? })).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.merge_message_display_metadata`
fn sqlite_message_repository_merge_message_display_metadata(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let message_id = locals.take("message_id");
        let display_kind = locals.take("display_kind");
        let display_metadata = locals.take("display_metadata");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.messages:merge_message_display_metadata",
                        Args::new([holder.clone(), session_id.clone(), message_id.clone()])
                            .with("display_kind", display_kind.clone())
                            .with(
                                "display_metadata",
                                if display_metadata.is_none() {
                                    Val::None
                                } else {
                                    call(
                                        world,
                                        "builtins:dict",
                                        Args::new([display_metadata.clone()]),
                                    )
                                    .await?
                                },
                            ),
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.set_latest_user_api_content`
fn sqlite_message_repository_set_latest_user_api_content(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let content = locals.take("content");
        let api_content = locals.take("api_content");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.messages:set_latest_user_api_content",
                        Args::new([
                            holder.clone(),
                            session_id.clone(),
                            content.clone(),
                            api_content.clone(),
                        ]),
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.set_message_api_content`
fn sqlite_message_repository_set_message_api_content(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let message_id = locals.take("message_id");
        let content = locals.take("content");
        let api_content = locals.take("api_content");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.messages:set_message_api_content",
                        Args::new([
                            holder.clone(),
                            session_id.clone(),
                            message_id.clone(),
                            content.clone(),
                            api_content.clone(),
                        ]),
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.record_compression_cooldown`
fn sqlite_message_repository_record_compression_cooldown(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let until = locals.take("until");
        let error = locals.take("error");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "persistence.sqlite.conversation.messages:record_compression_failure_cooldown",
                Args::new([
                    holder.clone(),
                    session_id.clone(),
                    until.clone(),
                    error.clone(),
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.clear_compression_cooldown`
fn sqlite_message_repository_clear_compression_cooldown(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "persistence.sqlite.conversation.messages:clear_compression_failure_cooldown",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.restore_compression_cooldown`
fn sqlite_message_repository_restore_compression_cooldown(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let snapshot = locals.take("snapshot");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let row = {
            let new_1 = NewDict::default();
            new_1.put(
                text("session_exists"),
                world.get(&snapshot, "present").await?,
            );
            new_1.put(text("cooldown_until"), world.get(&snapshot, "until").await?);
            new_1.put(text("error"), world.get(&snapshot, "error").await?);
            new_1.done()
        };
        let mut done_2 = block(async {
let scope_3 = call(world, "persistence.sqlite.conversation.messages:_refusals", Args::new([holder.clone(), session_id.clone()])).await?;
enter(world, &scope_3).await?;
let done_4 = block(async {
call(world, "persistence.sqlite.conversation.messages:restore_compression_failure_cooldown_row", Args::new([holder.clone(), session_id.clone(), row.clone()])).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_3, done_4).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_5) = &done_2 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:RuntimeError")?).await? {
                let exc = Val::from(error_5.clone());
                done_2 = block(async {
                    if world
                        .is_instance(
                            &exc,
                            &world
                                .look_up(
                                    "persistence.sqlite.conversation.messages:PersistenceError",
                                )
                                .await?,
                        )
                        .await?
                    {
                        return Err(error_5.clone());
                    }
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.conversation.messages:CooldownRestoreRefused",
                            Args::new([
                                session_id.clone(),
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            ]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        done_2?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.set_reaction`
fn sqlite_message_repository_set_reaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let message_id = locals.take("message_id");
        let emoji = locals.take("emoji");
        let author = locals.take("author");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut reactions = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            reactions = call(
                world,
                "persistence.sqlite.conversation.messages:set_message_reaction",
                Args::new([
                    holder.clone(),
                    session_id.clone(),
                    message_id.clone(),
                    emoji.clone(),
                ])
                .with("author", author.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if reactions.is_none() {
            return Ok(Val::None);
        }
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &reactions).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let r = thing_5;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.conversation.messages:Reaction",
                            Args::default()
                                .with(
                                    "emoji",
                                    call(
                                        world,
                                        "builtins:str",
                                        Args::new([{
                                            let first_6 = world
                                                .call(&r, "get", Args::new([text("emoji")]))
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
                                    "author",
                                    call(
                                        world,
                                        "builtins:str",
                                        Args::new([{
                                            let first_7 = world
                                                .call(&r, "get", Args::new([text("author")]))
                                                .await?;
                                            if world.is_true(&first_7).await? {
                                                first_7
                                            } else {
                                                text("")
                                            }
                                        }]),
                                    )
                                    .await?,
                                )
                                .with(
                                    "at",
                                    call(
                                        world,
                                        "builtins:float",
                                        Args::new([{
                                            let first_8 = world
                                                .call(&r, "get", Args::new([text("at")]))
                                                .await?;
                                            if world.is_true(&first_8).await? {
                                                first_8
                                            } else {
                                                Val::Float(0.0)
                                            }
                                        }]),
                                    )
                                    .await?,
                                )
                                .with(
                                    "seen",
                                    call(
                                        world,
                                        "builtins:bool",
                                        Args::new([world
                                            .call(&r, "get", Args::new([text("seen")]))
                                            .await?]),
                                    )
                                    .await?,
                                ),
                        )
                        .await?,
                    );
                }
                all_3
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.take_unseen_reactions`
fn sqlite_message_repository_take_unseen_reactions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let author = locals.take("author");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut pending = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            pending = call(
                world,
                "persistence.sqlite.conversation.messages:take_unseen_reactions",
                Args::new([holder.clone(), session_id.clone()]).with("author", author.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &pending).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let p = thing_5;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.conversation.messages:UnseenReaction",
                            Args::default()
                                .with(
                                    "row_id",
                                    call(
                                        world,
                                        "persistence.sqlite.conversation.messages:MessageId",
                                        Args::new([item(world, &p, &text("row_id")).await?]),
                                    )
                                    .await?,
                                )
                                .with("role", item(world, &p, &text("role")).await?)
                                .with("emoji", item(world, &p, &text("emoji")).await?)
                                .with("text", item(world, &p, &text("text")).await?),
                        )
                        .await?,
                    );
                }
                all_3
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_transcript`
fn sqlite_message_repository_read_transcript(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let request = locals.take("request");
        world
            .get(
                &world
                    .call(
                        &this,
                        "read_transcript_page",
                        Args::new([session_id.clone(), request.clone()]),
                    )
                    .await?,
                "rows",
            )
            .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_transcript_page`
fn sqlite_message_repository_read_transcript_page(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let request = locals.take("request");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut rows = Val::None;
        let mut has_more = Val::None;
        let mut next_cursor = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4, part_5] = unpack(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation.messages:get_messages_page",
                    Args::new([holder.clone(), session_id.clone()])
                        .with("view", world.get(&request, "view").await?)
                        .with("limit", world.get(&request, "limit").await?)
                        .with("offset", world.get(&request, "offset").await?)
                        .with("latest", world.get(&request, "latest").await?)
                        .with(
                            "after_id",
                            if world.get(&request, "after_id").await?.is_none() {
                                Val::None
                            } else {
                                call(
                                    world,
                                    "builtins:int",
                                    Args::new([world.get(&request, "after_id").await?]),
                                )
                                .await?
                            },
                        )
                        .with("before_cursor", world.get(&request, "before_cursor").await?)
                        .with(
                            "include_ancestors",
                            world.get(&request, "include_lineage").await?,
                        )
                        .with(
                            "tool_preview_chars",
                            world.get(&request, "tool_preview_chars").await?,
                        )
                        .with(
                            "extra_whole_tool_names",
                            world.get(&request, "extra_whole_tool_names").await?,
                        ),
                )
                .await?,
            )
            .await?;
            rows = part_3;
            has_more = part_4;
            next_cursor = part_5;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.conversation.messages:TranscriptPage",
            Args::default()
                .with(
                    "rows",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_6 = Vec::new();
                            let mut each_7 = Each::of(world, &rows).await?;
                            while let Some(thing_8) = each_7.next(world).await? {
                                let row = thing_8;
                                all_6.push(
                                    call(
                                        world,
                                        "persistence.sqlite.conversation.messages:_transcript_row",
                                        Args::new([row.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_6
                        })]),
                    )
                    .await?,
                )
                .with("has_more", has_more.clone())
                .with("next_cursor", next_cursor.clone()),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.active_message_ids`
fn sqlite_message_repository_active_message_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:tuple",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.conversation.messages:get_active_message_ids",
                                Args::new([holder.clone(), session_id.clone()]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let i = thing_5;
                            all_3.push(
                                call(
                                    world,
                                    "persistence.sqlite.conversation.messages:MessageId",
                                    Args::new([i.clone()]),
                                )
                                .await?,
                            );
                        }
                        all_3
                    })]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.active_watermark`
fn sqlite_message_repository_active_watermark(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut last = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            last = call(
                world,
                "persistence.sqlite.conversation.messages:get_active_message_watermark",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.conversation.messages:Watermark",
            Args::new([if world.is_true(&last).await? {
                call(
                    world,
                    "persistence.sqlite.conversation.messages:MessageId",
                    Args::new([last.clone()]),
                )
                .await?
            } else {
                Val::None
            }]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.count_all`
fn sqlite_message_repository_count_all(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.messages:message_count",
                    Args::new([holder.clone()]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.display_count`
fn sqlite_message_repository_display_count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.messages:display_message_count",
                    Args::new([holder.clone(), session_id.clone()]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.conversation_revision`
fn sqlite_message_repository_conversation_revision(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let include_lineage = locals.take("include_lineage");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut ids = Val::None;
        let mut count = Val::None;
        let mut max_id = Val::None;
        let mut revision = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4, part_5, part_6] = unpack(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation.messages:conversation_revision",
                    Args::new([holder.clone(), session_id.clone()])
                        .with("include_ancestors", include_lineage.clone()),
                )
                .await?,
            )
            .await?;
            ids = part_3;
            count = part_4;
            max_id = part_5;
            revision = part_6;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.conversation.messages:ConversationRevision",
            Args::default()
                .with(
                    "lineage_ids",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_7 = Vec::new();
                            let mut each_8 = Each::of(world, &ids).await?;
                            while let Some(thing_9) = each_8.next(world).await? {
                                let i = thing_9;
                                all_7.push(
                                    call(
                                        world,
                                        "persistence.sqlite.conversation.messages:SessionId",
                                        Args::new([i.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_7
                        })]),
                    )
                    .await?,
                )
                .with("active_count", count.clone())
                .with("max_active_id", max_id.clone())
                .with("transcript_revision", revision.clone()),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_conversation`
fn sqlite_message_repository_read_conversation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let request = locals.take("request");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut messages = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
messages = call(world, "persistence.sqlite.conversation.messages:get_messages_as_conversation", Args::new([holder.clone(), session_id.clone()]).with("include_ancestors", world.get(&request, "include_lineage").await?).with("include_inactive", Val::Bool(is_same(&world.get(&request, "view").await?, &world.get(&world.look_up("persistence.sqlite.conversation.messages:TranscriptView").await?, "ALL").await?))).with("repair_alternation", world.get(&request, "repair_alternation").await?).with("include_row_ids", world.get(&request, "include_row_ids").await?).with("include_compacted", Val::Bool(is_same(&world.get(&request, "view").await?, &world.get(&world.look_up("persistence.sqlite.conversation.messages:TranscriptView").await?, "DISPLAY").await?)))).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.conversation.messages:_conversation",
            Args::new([messages.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_resume_conversations`
fn sqlite_message_repository_read_resume_conversations(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        world
            .call(
                &this,
                "_read_resume",
                Args::new([session_id.clone()]).with("with_ancestor_prefix", Val::Bool(false)),
            )
            .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_resume_with_prefix`
fn sqlite_message_repository_read_resume_with_prefix(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        world
            .call(
                &this,
                "_read_resume",
                Args::new([session_id.clone()]).with("with_ancestor_prefix", Val::Bool(true)),
            )
            .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository._read_resume`
fn sqlite_message_repository_read_resume(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let with_ancestor_prefix = locals.take("with_ancestor_prefix");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut model = Val::None;
        let mut display = Val::None;
        let mut prefix = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4, part_5] = unpack(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation.messages:resume_projections",
                    Args::new([holder.clone(), session_id.clone()])
                        .with("with_ancestor_prefix", with_ancestor_prefix.clone()),
                )
                .await?,
            )
            .await?;
            model = part_3;
            display = part_4;
            prefix = part_5;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.conversation.messages:ResumeConversations",
            Args::default()
                .with(
                    "model",
                    call(
                        world,
                        "persistence.sqlite.conversation.messages:_conversation",
                        Args::new([model.clone()]),
                    )
                    .await?,
                )
                .with(
                    "display",
                    call(
                        world,
                        "persistence.sqlite.conversation.messages:_conversation",
                        Args::new([display.clone()]),
                    )
                    .await?,
                )
                .with(
                    "ancestor_prefix",
                    if !prefix.is_none() {
                        call(
                            world,
                            "persistence.sqlite.conversation.messages:_conversation",
                            Args::new([prefix.clone()]),
                        )
                        .await?
                    } else {
                        Val::None
                    },
                ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.assert_resume_safe`
fn sqlite_message_repository_assert_resume_safe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let max_messages = locals.take("max_messages");
        let tip_only = locals.take("tip_only");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.messages:assert_resume_safe",
                    Args::new([holder.clone(), session_id.clone(), max_messages.clone()])
                        .with("tip_only", tip_only.clone()),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_around`
fn sqlite_message_repository_read_around(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let anchor = locals.take("anchor");
        let window = locals.take("window");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut around = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            around = call(
                world,
                "persistence.sqlite.conversation.messages:get_messages_around",
                Args::new([holder.clone(), session_id.clone(), anchor.clone()])
                    .with("window", window.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.conversation.messages:AnchoredWindow",
            Args::default()
                .with(
                    "window",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_3 = Vec::new();
                            let mut each_4 =
                                Each::of(world, &item(world, &around, &text("window")).await?)
                                    .await?;
                            while let Some(thing_5) = each_4.next(world).await? {
                                let r = thing_5;
                                all_3.push(
                                    call(
                                        world,
                                        "persistence.sqlite.conversation.messages:_message_record",
                                        Args::new([r.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_3
                        })]),
                    )
                    .await?,
                )
                .with(
                    "before",
                    item(world, &around, &text("messages_before")).await?,
                )
                .with(
                    "after",
                    item(world, &around, &text("messages_after")).await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_anchored_view`
fn sqlite_message_repository_read_anchored_view(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let anchor = locals.take("anchor");
        let window = locals.take("window");
        let bookend = locals.take("bookend");
        let keep_roles = locals.take("keep_roles");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut view = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            view = call(
                world,
                "persistence.sqlite.conversation.messages:get_anchored_view",
                Args::new([holder.clone(), session_id.clone(), anchor.clone()])
                    .with("window", window.clone())
                    .with("bookend", bookend.clone())
                    .with("keep_roles", keep_roles.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.conversation.messages:AnchoredView",
            Args::default()
                .with(
                    "window",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_3 = Vec::new();
                            let mut each_4 =
                                Each::of(world, &item(world, &view, &text("window")).await?)
                                    .await?;
                            while let Some(thing_5) = each_4.next(world).await? {
                                let r = thing_5;
                                all_3.push(
                                    call(
                                        world,
                                        "persistence.sqlite.conversation.messages:_message_record",
                                        Args::new([r.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_3
                        })]),
                    )
                    .await?,
                )
                .with(
                    "before",
                    item(world, &view, &text("messages_before")).await?,
                )
                .with("after", item(world, &view, &text("messages_after")).await?)
                .with(
                    "bookend_start",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_6 = Vec::new();
                            let mut each_7 =
                                Each::of(world, &item(world, &view, &text("bookend_start")).await?)
                                    .await?;
                            while let Some(thing_8) = each_7.next(world).await? {
                                let r = thing_8;
                                all_6.push(
                                    call(
                                        world,
                                        "persistence.sqlite.conversation.messages:_message_record",
                                        Args::new([r.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_6
                        })]),
                    )
                    .await?,
                )
                .with(
                    "bookend_end",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_9 = Vec::new();
                            let mut each_10 =
                                Each::of(world, &item(world, &view, &text("bookend_end")).await?)
                                    .await?;
                            while let Some(thing_11) = each_10.next(world).await? {
                                let r = thing_11;
                                all_9.push(
                                    call(
                                        world,
                                        "persistence.sqlite.conversation.messages:_message_record",
                                        Args::new([r.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_9
                        })]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.find_pr_url_hits`
fn sqlite_message_repository_find_pr_url_hits(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_ids = locals.take("session_ids");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut hits = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            hits = call(
                world,
                "persistence.sqlite.conversation.messages:find_pr_url_messages",
                Args::new([
                    holder.clone(),
                    call(world, "builtins:list", Args::new([session_ids.clone()])).await?,
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &hits).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let h = thing_5;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.conversation.messages:PrUrlHit",
                            Args::default()
                                .with(
                                    "session_id",
                                    call(
                                        world,
                                        "persistence.sqlite.conversation.messages:SessionId",
                                        Args::new([item(world, &h, &text("session_id")).await?]),
                                    )
                                    .await?,
                                )
                                .with("content", item(world, &h, &text("content")).await?),
                        )
                        .await?,
                    );
                }
                all_3
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.latest_todo_result`
fn sqlite_message_repository_latest_todo_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let max_chars = locals.take("max_chars");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.messages:get_latest_todo_result",
                    Args::new([holder.clone(), session_id.clone()])
                        .with("max_chars", max_chars.clone()),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_session_timeline`
fn sqlite_message_repository_read_session_timeline(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let limit = locals.take("limit");
        let after_row_id = locals.take("after_row_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut result = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            result = world
                .call(
                    &world
                        .look_up("persistence.sqlite.conversation.messages:timeline")
                        .await?,
                    "get_session_timeline",
                    Args::new([holder.clone(), session_id.clone()])
                        .with("limit", limit.clone())
                        .with("after_row_id", after_row_id.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        let page = item(world, &result, &text("pagination")).await?;
        call(world, "persistence.sqlite.conversation.messages:SessionTimeline", Args::default().with("entries", call(world, "builtins:tuple", Args::new([list({ let mut all_3 = Vec::new();
let mut each_4 = Each::of(world, &item(world, &result, &text("entries")).await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
let e = thing_5;
all_3.push(call(world, "persistence.sqlite.conversation.messages:TimelineEntry", Args::default().with("row_id", call(world, "persistence.sqlite.conversation.messages:MessageId", Args::new([item(world, &e, &text("row_id")).await?])).await?).with("preview", item(world, &e, &text("preview")).await?).with("timestamp", item(world, &e, &text("timestamp")).await?)).await?);
}
all_3 })])).await?).with("limit", item(world, &page, &text("limit")).await?).with("after_row_id", item(world, &page, &text("after_row_id")).await?).with("returned", item(world, &page, &text("returned")).await?).with("total", item(world, &page, &text("total")).await?).with("has_more", item(world, &page, &text("has_more")).await?).with("next_cursor", item(world, &page, &text("next_cursor")).await?)).await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_prompt_page`
fn sqlite_message_repository_read_prompt_page(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let row_id = locals.take("row_id");
        let limit = locals.take("limit");
        let tool_preview_chars = locals.take("tool_preview_chars");
        let extra_whole_tool_names = locals.take("extra_whole_tool_names");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut result = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            result = world
                .call(
                    &world
                        .look_up("persistence.sqlite.conversation.messages:timeline")
                        .await?,
                    "get_session_messages_around",
                    Args::new([holder.clone(), session_id.clone(), row_id.clone()])
                        .with("limit", limit.clone())
                        .with("tool_preview_chars", tool_preview_chars.clone())
                        .with("extra_whole_tool_names", extra_whole_tool_names.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if result.is_none() {
            return Ok(Val::None);
        }
        let page = item(world, &result, &text("pagination")).await?;
        call(
            world,
            "persistence.sqlite.conversation.messages:PromptPage",
            Args::default()
                .with(
                    "messages",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_3 = Vec::new();
                            let mut each_4 =
                                Each::of(world, &item(world, &result, &text("messages")).await?)
                                    .await?;
                            while let Some(thing_5) = each_4.next(world).await? {
                                let r = thing_5;
                                all_3.push(
                                    call(
                                        world,
                                        "persistence.sqlite.conversation.messages:_transcript_row",
                                        Args::new([r.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_3
                        })]),
                    )
                    .await?,
                )
                .with(
                    "row_id",
                    call(
                        world,
                        "persistence.sqlite.conversation.messages:MessageId",
                        Args::new([item(world, &page, &text("row_id")).await?]),
                    )
                    .await?,
                )
                .with("limit", item(world, &page, &text("limit")).await?)
                .with("returned", item(world, &page, &text("returned")).await?)
                .with("offset", item(world, &page, &text("offset")).await?)
                .with("total", item(world, &page, &text("total")).await?)
                .with("has_older", item(world, &page, &text("has_older")).await?)
                .with("has_newer", item(world, &page, &text("has_newer")).await?),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_display_message`
fn sqlite_message_repository_read_display_message(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let message_id = locals.take("message_id");
        let include_lineage = locals.take("include_lineage");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            row = call(
                world,
                "persistence.sqlite.conversation.messages:get_display_message",
                Args::new([
                    holder.clone(),
                    session_id.clone(),
                    call(world, "builtins:int", Args::new([message_id.clone()])).await?,
                ])
                .with("include_ancestors", include_lineage.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if row.is_none() {
            Val::None
        } else {
            call(
                world,
                "persistence.sqlite.conversation.messages:_transcript_row",
                Args::new([row.clone()]),
            )
            .await?
        })
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.latest_conversation_role`
fn sqlite_message_repository_latest_conversation_role(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.messages:latest_conversation_role",
                    Args::new([holder.clone(), session_id.clone()]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.latest_dialogue_message`
fn sqlite_message_repository_latest_dialogue_message(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&holder, "_read_ctx_with_timeout", Args::new([Val::Float(1.0)])).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT content FROM messages WHERE session_id = ? AND role IN ('user', 'assistant') AND active = 1 AND content IS NOT NULL AND TRIM(content) != '' ORDER BY id DESC LIMIT 1"), Val::tuple([session_id.clone()])])).await?, "fetchone", Args::default()).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_3, done_4).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(if world.is_true(&row).await? {
            item(world, &row, &Val::Int(0)).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.message_storage_state`
fn sqlite_message_repository_message_storage_state(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message_id = locals.take("message_id");
        if !world.is_true(&message_id).await? {
            return Ok(Val::None);
        }
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&holder, "_read_ctx_with_timeout", Args::new([Val::Float(1.0)])).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
row = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("SELECT m.session_id, m.active, m.compacted, ");
shown_6 += &shown(world, &world.look_up("persistence.sqlite.conversation.messages:SUPERSEDED_ORIGINAL_SQL").await?, ' ', "").await?;
shown_6.push_str(" AS superseded FROM messages m WHERE m.id = ?");
Val::from(shown_6) }, Val::tuple([message_id.clone()])])).await?, "fetchone", Args::default()).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_3, done_4).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        if row.is_none() {
            return Ok(Val::None);
        }
        call(
            world,
            "persistence.sqlite.conversation.messages:MessageStorageState",
            Args::default()
                .with(
                    "session_id",
                    call(
                        world,
                        "persistence.sqlite.conversation.messages:SessionId",
                        Args::new([item(world, &row, &text("session_id")).await?]),
                    )
                    .await?,
                )
                .with(
                    "visibility",
                    call(
                        world,
                        "persistence.sqlite.conversation.messages:_visibility",
                        Args::new([
                            item(world, &row, &text("active")).await?,
                            item(world, &row, &text("compacted")).await?,
                        ]),
                    )
                    .await?,
                )
                .with(
                    "superseded",
                    call(
                        world,
                        "builtins:bool",
                        Args::new([item(world, &row, &text("superseded")).await?]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.latest_row_id`
fn sqlite_message_repository_latest_row_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let role = locals.take("role");
        let offset = locals.take("offset");
        let require_text = locals.take("require_text");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut row_id = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            row_id = call(
                world,
                "persistence.sqlite.conversation.messages:latest_message_row_id",
                Args::new([holder.clone(), session_id.clone()])
                    .with("role", role.clone())
                    .with("offset", offset.clone())
                    .with("require_text", require_text.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if row_id.is_none() {
            Val::None
        } else {
            call(
                world,
                "persistence.sqlite.conversation.messages:MessageId",
                Args::new([row_id.clone()]),
            )
            .await?
        })
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.message_role`
fn sqlite_message_repository_message_role(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let message_id = locals.take("message_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.messages:get_message_role",
                    Args::new([holder.clone(), session_id.clone(), message_id.clone()]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.resolve_active_row_id`
fn sqlite_message_repository_resolve_active_row_id(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let message_id = locals.take("message_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut row_id = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            row_id = call(
                world,
                "persistence.sqlite.conversation.messages:resolve_active_row_id",
                Args::new([holder.clone(), session_id.clone(), message_id.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if row_id.is_none() {
            Val::None
        } else {
            call(
                world,
                "persistence.sqlite.conversation.messages:MessageId",
                Args::new([row_id.clone()]),
            )
            .await?
        })
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.rewritten_held_row_ids`
fn sqlite_message_repository_rewritten_held_row_ids(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let held = locals.take("held");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
return Ok(Flow::Return(call(world, "builtins:tuple", Args::new([list({ let mut all_3 = Vec::new();
let mut each_4 = Each::of(world, &call(world, "persistence.sqlite.conversation.messages:rewritten_held_row_ids", Args::new([holder.clone(), session_id.clone(), list({ let mut all_6 = Vec::new();
let mut each_7 = Each::of(world, &held).await?;
while let Some(thing_8) = each_7.next(world).await? {
let m = thing_8;
all_6.push(call(world, "persistence.sqlite.conversation.messages:_held_dict", Args::new([m.clone()])).await?);
}
all_6 })])).await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
let i = thing_5;
all_3.push(call(world, "persistence.sqlite.conversation.messages:MessageId", Args::new([i.clone()])).await?);
}
all_3 })])).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.plan_user_turn_rewind`
fn sqlite_message_repository_plan_user_turn_rewind(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let user_ordinal = locals.take("user_ordinal");
        let warm_history = locals.take("warm_history");
        let require_retryable = locals.take("require_retryable");
        let require_composite = locals.take("require_composite");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut plan = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            plan = call(
                world,
                "persistence.sqlite.conversation.messages:plan_user_turn_rewind",
                Args::new([holder.clone(), session_id.clone(), user_ordinal.clone()])
                    .with(
                        "warm_history",
                        if warm_history.is_none() {
                            Val::None
                        } else {
                            list({
                                let mut all_3 = Vec::new();
                                let mut each_4 = Each::of(world, &warm_history).await?;
                                while let Some(thing_5) = each_4.next(world).await? {
                                    let m = thing_5;
                                    all_3.push(
                                        call(world, "builtins:dict", Args::new([m.clone()]))
                                            .await?,
                                    );
                                }
                                all_3
                            })
                        },
                    )
                    .with("require_retryable", require_retryable.clone())
                    .with("require_composite", require_composite.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.conversation.messages:RewindPlan",
            Args::default()
                .with(
                    "target_row_id",
                    call(
                        world,
                        "persistence.sqlite.conversation.messages:MessageId",
                        Args::new([world.get(&plan, "target_row_id").await?]),
                    )
                    .await?,
                )
                .with(
                    "expected_active_ids",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_6 = Vec::new();
                            let mut each_7 =
                                Each::of(world, &world.get(&plan, "expected_active_ids").await?)
                                    .await?;
                            while let Some(thing_8) = each_7.next(world).await? {
                                let i = thing_8;
                                all_6.push(
                                    call(
                                        world,
                                        "persistence.sqlite.conversation.messages:MessageId",
                                        Args::new([i.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_6
                        })]),
                    )
                    .await?,
                )
                .with(
                    "expected_target_content",
                    world.get(&plan, "expected_target_content").await?,
                )
                .with("scaffold", world.get(&plan, "scaffold").await?)
                .with(
                    "prefix",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([world.get(&plan, "prefix").await?]),
                    )
                    .await?,
                )
                .with(
                    "durable_prefix",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([world.get(&plan, "durable_prefix").await?]),
                    )
                    .await?,
                )
                .with("live_view", world.get(&plan, "live_view").await?)
                .with("live_text", world.get(&plan, "live_text").await?)
                .with(
                    "durable_user",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([world.get(&plan, "durable_user").await?]),
                    )
                    .await?,
                )
                .with("user_ordinal", world.get(&plan, "user_ordinal").await?),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.has_platform_message_id`
fn sqlite_message_repository_has_platform_message_id(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let platform_message_id = locals.take("platform_message_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.messages:has_platform_message_id",
                    Args::new([
                        holder.clone(),
                        session_id.clone(),
                        platform_message_id.clone(),
                    ]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.has_gateway_input_owner`
fn sqlite_message_repository_has_gateway_input_owner(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let owner = locals.take("owner");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.messages:has_gateway_input_owner",
                    Args::new([holder.clone(), session_id.clone(), owner.clone()]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.gateway_input_owner_row`
fn sqlite_message_repository_gateway_input_owner_row(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let owner = locals.take("owner");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut row_id = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            row_id = call(
                world,
                "persistence.sqlite.conversation.messages:gateway_input_owner_row",
                Args::new([holder.clone(), session_id.clone(), owner.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if row_id.is_none() {
            Val::None
        } else {
            call(
                world,
                "persistence.sqlite.conversation.messages:MessageId",
                Args::new([row_id.clone()]),
            )
            .await?
        })
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.latest_conversation_boundary`
fn sqlite_message_repository_latest_conversation_boundary(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let peer = locals.take("peer");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.messages:latest_conversation_boundary",
                    Args::new([
                        holder.clone(),
                        world.get(&peer, "session_key").await?,
                        world.get(&peer, "source").await?,
                    ]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_compression_cooldown`
fn sqlite_message_repository_read_compression_cooldown(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let at = locals.take("at");
        let snapshot = world
            .call(
                &this,
                "read_compression_cooldown_snapshot",
                Args::new([session_id.clone()]),
            )
            .await?;
        if (world.get(&snapshot, "until").await?.is_none())
            || (ordered(
                world,
                &call(
                    world,
                    "builtins:float",
                    Args::new([world.get(&snapshot, "until").await?]),
                )
                .await?,
                &at,
                std::cmp::Ordering::is_le,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "persistence.sqlite.conversation.messages:CompressionCooldown",
            Args::default()
                .with(
                    "until",
                    call(
                        world,
                        "builtins:float",
                        Args::new([world.get(&snapshot, "until").await?]),
                    )
                    .await?,
                )
                .with("error", world.get(&snapshot, "error").await?),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_compression_cooldown_snapshot`
fn sqlite_message_repository_read_compression_cooldown_snapshot(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            row = call(
                world,
                "persistence.sqlite.conversation.messages:get_compression_failure_cooldown_row",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if !(world
            .is_true(&item(world, &row, &text("session_exists")).await?)
            .await?)
        {
            return call(
                world,
                "persistence.sqlite.conversation.messages:CooldownSnapshot",
                Args::default().with("present", Val::Bool(false)),
            )
            .await;
        }
        call(
            world,
            "persistence.sqlite.conversation.messages:CooldownSnapshot",
            Args::default()
                .with("present", Val::Bool(true))
                .with("until", item(world, &row, &text("cooldown_until")).await?)
                .with("error", item(world, &row, &text("error")).await?),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.terminal_tool_call_payloads`
fn sqlite_message_repository_terminal_tool_call_payloads(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let since_ts = locals.take("since_ts");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
let cur = world.call(&conn, "execute", Args::new([text("SELECT session_id, tool_calls FROM messages WHERE role='assistant' AND tool_calls IS NOT NULL AND tool_calls LIKE '%terminal%' AND timestamp >= ?"), Val::tuple([since_ts.clone()])])).await?;
let mut rows = Val::None;
while world.is_true(&{ rows = world.call(&cur, "fetchmany", Args::new([Val::Int(2000)])).await?; rows.clone() }).await? {
drop({ let mut each_6 = Each::of(world, &world.iterator(&list({ let mut all_8 = Vec::new();
let mut each_9 = Each::of(world, &rows).await?;
while let Some(thing_10) = each_9.next(world).await? {
let [part_11, part_12] = unpack(world, &thing_10).await?;
let session_id = part_11;
let raw = part_12;
all_8.push(Val::tuple([session_id.clone(), raw.clone()]));
}
all_8 })).await?).await?;
while let Some(thing_7) = each_6.next(world).await? { locals.give(thing_7).await?; } Val::None });
}
Ok(Flow::Next)
}).await;
leave(world, &scope_3, done_4).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.blocked_tool_result_payloads`
fn sqlite_message_repository_blocked_tool_result_payloads(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let since_ts = locals.take("since_ts");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
let cur = world.call(&conn, "execute", Args::new([text("SELECT session_id, tool_call_id, tool_name, content FROM messages WHERE role='tool' AND tool_call_id IS NOT NULL AND timestamp >= ? AND (content LIKE '%BLOCKED%' OR content LIKE '%approval%')"), Val::tuple([since_ts.clone()])])).await?;
let mut rows = Val::None;
while world.is_true(&{ rows = world.call(&cur, "fetchmany", Args::new([Val::Int(2000)])).await?; rows.clone() }).await? {
drop({ let mut each_6 = Each::of(world, &world.iterator(&list({ let mut all_8 = Vec::new();
let mut each_9 = Each::of(world, &rows).await?;
while let Some(thing_10) = each_9.next(world).await? {
let row = thing_10;
all_8.push(call(world, "builtins:tuple", Args::new([row.clone()])).await?);
}
all_8 })).await?).await?;
while let Some(thing_7) = each_6.next(world).await? { locals.give(thing_7).await?; } Val::None });
}
Ok(Flow::Next)
}).await;
leave(world, &scope_3, done_4).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.has_any_message`
fn sqlite_message_repository_has_any_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
if world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM sqlite_master WHERE type='table' AND name='messages'")])).await?, "fetchone", Args::default()).await?.is_none() {
return Ok(Flow::Return(Val::Bool(false)));
}
return Ok(Flow::Return(Val::Bool(!world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM messages LIMIT 1")])).await?, "fetchone", Args::default()).await?.is_none())));
}).await;
match leave(world, &scope_3, done_4).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.spillover_reference_rows`
fn sqlite_message_repository_spillover_reference_rows(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
let cur = world.call(&conn, "execute", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("SELECT content, api_content FROM messages WHERE ");
shown_6 += &shown(world, &world.look_up("persistence.sqlite.conversation.messages:SPILLOVER_SQL_FILTER").await?, ' ', "").await?;
Val::from(shown_6) }])).await?;
let mut rows = Val::None;
while world.is_true(&{ rows = world.call(&cur, "fetchmany", Args::new([Val::Int(2000)])).await?; rows.clone() }).await? {
drop({ let mut each_7 = Each::of(world, &world.iterator(&list({ let mut all_9 = Vec::new();
let mut each_10 = Each::of(world, &rows).await?;
while let Some(thing_11) = each_10.next(world).await? {
let [part_12, part_13] = unpack(world, &thing_11).await?;
let content = part_12;
let api_content = part_13;
all_9.push(Val::tuple([content.clone(), api_content.clone()]));
}
all_9 })).await?).await?;
while let Some(thing_8) = each_7.next(world).await? { locals.give(thing_8).await?; } Val::None });
}
Ok(Flow::Next)
}).await;
leave(world, &scope_3, done_4).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_snapshot`
fn sqlite_message_repository_read_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world
                    .call(
                        &world.get(&this, "_store").await?,
                        "holder",
                        Args::default(),
                    )
                    .await?,
                "transcript_read_snapshot",
                Args::default(),
            )
            .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.display_index_complete`
fn sqlite_message_repository_display_index_complete(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.conversation.messages:stored_reads")
                            .await?,
                        "transcript_display_index_complete",
                        Args::new([holder.clone(), session_id.clone()]),
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.ensure_display_index`
fn sqlite_message_repository_ensure_display_index(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.messages:_ensure_display_order",
                    Args::new([holder.clone(), session_id.clone()]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.display_generations`
fn sqlite_message_repository_display_generations(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let lineage_ids = locals.take("lineage_ids");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut found = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            found = world
                .call(
                    &world
                        .look_up("persistence.sqlite.conversation.messages:stored_reads")
                        .await?,
                    "display_generations",
                    Args::new([
                        holder.clone(),
                        session_id.clone(),
                        list({
                            let mut all_3 = Vec::new();
                            let mut each_4 = Each::of(world, &lineage_ids).await?;
                            while let Some(thing_5) = each_4.next(world).await? {
                                let sid = thing_5;
                                all_3.push(
                                    call(world, "builtins:str", Args::new([sid.clone()])).await?,
                                );
                            }
                            all_3
                        }),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(world, "builtins:tuple", Args::new([list({ let mut all_6 = Vec::new();
let mut each_7 = Each::of(world, &found).await?;
while let Some(thing_8) = each_7.next(world).await? {
let [part_9, part_10] = unpack(world, &thing_8).await?;
let message = part_9;
let durable = part_10;
all_6.push(call(world, "persistence.sqlite.conversation.messages:PagedMessage", Args::default().with("message", world.call(&world.look_up("persistence.sqlite.conversation.messages:ConversationMessage").await?, "from_openai_message", Args::new([message.clone()])).await?).with("position", call(world, "builtins:int", Args::new([durable.clone()])).await?).with("durable_id", call(world, "persistence.sqlite.conversation.messages:MessageId", Args::new([call(world, "builtins:int", Args::new([durable.clone()])).await?])).await?)).await?);
}
all_6 })])).await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.transcript_segment_page`
fn sqlite_message_repository_transcript_segment_page(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let latest = locals.take("latest");
        let after = locals.take("after");
        let count = locals.take("count");
        let inclusive = locals.take("inclusive");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut found = Val::None;
        let mut full = Val::None;
        let mut edge = Val::None;
        let mut start = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4, part_5, part_6] = unpack(
                world,
                &world
                    .call(
                        &world
                            .look_up("persistence.sqlite.conversation.messages:stored_reads")
                            .await?,
                        "segment_page_messages",
                        Args::new([holder.clone(), session_id.clone()])
                            .with("latest", latest.clone())
                            .with(
                                "after",
                                if after.is_none() {
                                    Val::None
                                } else {
                                    Val::tuple([
                                        call(
                                            world,
                                            "builtins:int",
                                            Args::new([item(world, &after, &Val::Int(0)).await?]),
                                        )
                                        .await?,
                                        call(
                                            world,
                                            "builtins:int",
                                            Args::new([item(world, &after, &Val::Int(1)).await?]),
                                        )
                                        .await?,
                                    ])
                                },
                            )
                            .with("count", count.clone())
                            .with("inclusive", inclusive.clone()),
                    )
                    .await?,
            )
            .await?;
            found = part_3;
            full = part_4;
            edge = part_5;
            start = part_6;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(world, "persistence.sqlite.conversation.messages:SegmentPage", Args::default().with("messages", call(world, "builtins:tuple", Args::new([list({ let mut all_7 = Vec::new();
let mut each_8 = Each::of(world, &found).await?;
while let Some(thing_9) = each_8.next(world).await? {
let [part_10, part_11] = unpack(world, &thing_9).await?;
let message = part_10;
let [part_12, part_13] = unpack(world, &part_11).await?;
let position = part_12;
let durable = part_13;
all_7.push(call(world, "persistence.sqlite.conversation.messages:PagedMessage", Args::default().with("message", world.call(&world.look_up("persistence.sqlite.conversation.messages:ConversationMessage").await?, "from_openai_message", Args::new([message.clone()])).await?).with("position", call(world, "builtins:int", Args::new([position.clone()])).await?).with("durable_id", call(world, "persistence.sqlite.conversation.messages:MessageId", Args::new([call(world, "builtins:int", Args::new([durable.clone()])).await?])).await?)).await?);
}
all_7 })])).await?).with("full", full.clone()).with("edge", if edge.is_none() { Val::None } else { Val::tuple([call(world, "builtins:int", Args::new([item(world, &edge, &Val::Int(0)).await?])).await?, call(world, "builtins:int", Args::new([item(world, &edge, &Val::Int(1)).await?])).await?]) }).with("start", start.clone())).await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.transcript_handoff_rows`
fn sqlite_message_repository_transcript_handoff_rows(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let shown_ids = locals.take("shown_ids");
        let segment_ids = locals.take("segment_ids");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut found = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            found = world
                .call(
                    &world
                        .look_up("persistence.sqlite.conversation.messages:stored_reads")
                        .await?,
                    "transcript_handoff_rows",
                    Args::new([
                        holder.clone(),
                        list({
                            let mut all_3 = Vec::new();
                            let mut each_4 = Each::of(world, &shown_ids).await?;
                            while let Some(thing_5) = each_4.next(world).await? {
                                let i = thing_5;
                                all_3.push(
                                    call(world, "builtins:int", Args::new([i.clone()])).await?,
                                );
                            }
                            all_3
                        }),
                        list({
                            let mut all_6 = Vec::new();
                            let mut each_7 = Each::of(world, &segment_ids).await?;
                            while let Some(thing_8) = each_7.next(world).await? {
                                let s = thing_8;
                                all_6.push(
                                    call(world, "builtins:str", Args::new([s.clone()])).await?,
                                );
                            }
                            all_6
                        }),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok({
            let new_9 = NewDict::default();
            let mut each_10 =
                Each::of(world, &world.call(&found, "items", Args::default()).await?).await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let [part_12, part_13] = unpack(world, &thing_11).await?;
                let shown_ = part_12;
                let rows = part_13;
                new_9.put(
                    call(
                        world,
                        "persistence.sqlite.conversation.messages:MessageId",
                        Args::new([shown_.clone()]),
                    )
                    .await?,
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_14 = Vec::new();
                            let mut each_15 = Each::of(world, &rows).await?;
                            while let Some(thing_16) = each_15.next(world).await? {
                                let row = thing_16;
                                all_14.push(
                                    call(
                                        world,
                                        "persistence.sqlite.conversation.messages:_transcript_row",
                                        Args::new([row.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_14
                        })]),
                    )
                    .await?,
                );
            }
            new_9.done()
        })
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.transcript_handoffs_shown_before`
fn sqlite_message_repository_transcript_handoffs_shown_before(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let before = locals.take("before");
        let handoffs = locals.take("handoffs");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = world
                .call(
                    &world
                        .look_up("persistence.sqlite.conversation.messages:stored_reads")
                        .await?,
                    "transcript_handoffs_shown_before",
                    Args::new([
                        holder.clone(),
                        session_id.clone(),
                        before.clone(),
                        handoffs.clone(),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &rows).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let row = thing_5;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.conversation.messages:_transcript_row",
                            Args::new([row.clone()]),
                        )
                        .await?,
                    );
                }
                all_3
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.transcript_tool_calls_before`
fn sqlite_message_repository_transcript_tool_calls_before(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let segment_ids = locals.take("segment_ids");
        let before_id = locals.take("before_id");
        let limit = locals.take("limit");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:tuple",
                    Args::new([world
                        .call(
                            &world
                                .look_up("persistence.sqlite.conversation.messages:stored_reads")
                                .await?,
                            "transcript_tool_calls_before",
                            Args::new([
                                holder.clone(),
                                list({
                                    let mut all_3 = Vec::new();
                                    let mut each_4 = Each::of(world, &segment_ids).await?;
                                    while let Some(thing_5) = each_4.next(world).await? {
                                        let s = thing_5;
                                        all_3.push(
                                            call(world, "builtins:str", Args::new([s.clone()]))
                                                .await?,
                                        );
                                    }
                                    all_3
                                }),
                                call(world, "builtins:int", Args::new([before_id.clone()])).await?,
                                limit.clone(),
                            ]),
                        )
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.messages:SQLiteMessageRepository.transcript_cursor_state`
fn sqlite_message_repository_transcript_cursor_state(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let through_id = locals.take("through_id");
        let lineage_ids = locals.take("lineage_ids");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.messages:_refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.conversation.messages:stored_reads")
                            .await?,
                        "transcript_cursor_state",
                        Args::new([
                            holder.clone(),
                            session_id.clone(),
                            call(world, "builtins:int", Args::new([through_id.clone()])).await?,
                            list({
                                let mut all_3 = Vec::new();
                                let mut each_4 = Each::of(world, &lineage_ids).await?;
                                while let Some(thing_5) = each_4.next(world).await? {
                                    let s = thing_5;
                                    all_3.push(
                                        call(world, "builtins:str", Args::new([s.clone()])).await?,
                                    );
                                }
                                all_3
                            }),
                        ]),
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation.messages:_refusals",
        refusals
    ),
    code!(
        "persistence.sqlite.conversation.messages:_visibility",
        visibility
    ),
    code!(
        "persistence.sqlite.conversation.messages:_message_dict",
        message_dict
    ),
    code!(
        "persistence.sqlite.conversation.messages:_held_dict",
        held_dict
    ),
    code!(
        "persistence.sqlite.conversation.messages:_pruned_original",
        pruned_original
    ),
    code!(
        "persistence.sqlite.conversation.messages:_transcript_row",
        transcript_row
    ),
    code!("persistence.sqlite.conversation.messages:_sidecar", sidecar),
    code!(
        "persistence.sqlite.conversation.messages:_message_record",
        message_record
    ),
    code!(
        "persistence.sqlite.conversation.messages:_conversation",
        conversation
    ),
    code!("persistence.sqlite.conversation.messages:_stamp", stamp),
    code!(
        "persistence.sqlite.conversation.messages:_append_chunk",
        append_chunk
    ),
    code!(
        "persistence.sqlite.conversation.messages:_append_chunk.<locals>._do",
        append_chunk_do
    ),
    code!(
        "persistence.sqlite.conversation.messages:_row_outcomes",
        row_outcomes
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.__init__",
        sqlite_message_repository_init
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.append",
        sqlite_message_repository_append
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.append_batch",
        sqlite_message_repository_append_batch
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.record_tool_attempt",
        sqlite_message_repository_record_tool_attempt
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.record_tool_attempt.<locals>._do",
        sqlite_message_repository_record_tool_attempt_do
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.tool_attempt_counts",
        sqlite_message_repository_tool_attempt_counts
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.tool_attempt_counts.<locals>._read",
        sqlite_message_repository_tool_attempt_counts_read
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.append_delegation_delivery",
        sqlite_message_repository_append_delegation_delivery
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.append_completion_note",
        sqlite_message_repository_append_completion_note
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.replace_transcript",
        sqlite_message_repository_replace_transcript
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.clear_transcript",
        sqlite_message_repository_clear_transcript
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.rewind_user_turn",
        sqlite_message_repository_rewind_user_turn
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.retain_refused_turn_for_display",
        sqlite_message_repository_retain_refused_turn_for_display
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.compact",
        sqlite_message_repository_compact
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.rewrite_pruned_rows",
        sqlite_message_repository_rewrite_pruned_rows
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.purge_stale_tool_call_markers",
        sqlite_message_repository_purge_stale_tool_call_markers
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.set_user_message_content",
        sqlite_message_repository_set_user_message_content
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.deactivate_message",
        sqlite_message_repository_deactivate_message
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.deactivate_messages_by_display_kind",
        sqlite_message_repository_deactivate_messages_by_display_kind
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.pending_reply_holds",
        sqlite_message_repository_pending_reply_holds
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.settle_reply_visibility",
        sqlite_message_repository_settle_reply_visibility
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.set_latest_matching_message_display_kind",
        sqlite_message_repository_set_latest_matching_message_display_kind
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.merge_message_display_metadata",
        sqlite_message_repository_merge_message_display_metadata
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.set_latest_user_api_content",
        sqlite_message_repository_set_latest_user_api_content
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.set_message_api_content",
        sqlite_message_repository_set_message_api_content
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.record_compression_cooldown",
        sqlite_message_repository_record_compression_cooldown
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.clear_compression_cooldown",
        sqlite_message_repository_clear_compression_cooldown
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.restore_compression_cooldown",
        sqlite_message_repository_restore_compression_cooldown
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.set_reaction",
        sqlite_message_repository_set_reaction
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.take_unseen_reactions",
        sqlite_message_repository_take_unseen_reactions
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_transcript",
        sqlite_message_repository_read_transcript
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_transcript_page",
        sqlite_message_repository_read_transcript_page
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.active_message_ids",
        sqlite_message_repository_active_message_ids
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.active_watermark",
        sqlite_message_repository_active_watermark
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.count_all",
        sqlite_message_repository_count_all
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.display_count",
        sqlite_message_repository_display_count
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.conversation_revision",
        sqlite_message_repository_conversation_revision
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_conversation",
        sqlite_message_repository_read_conversation
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_resume_conversations",
        sqlite_message_repository_read_resume_conversations
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_resume_with_prefix",
        sqlite_message_repository_read_resume_with_prefix
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository._read_resume",
        sqlite_message_repository_read_resume
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.assert_resume_safe",
        sqlite_message_repository_assert_resume_safe
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_around",
        sqlite_message_repository_read_around
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_anchored_view",
        sqlite_message_repository_read_anchored_view
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.find_pr_url_hits",
        sqlite_message_repository_find_pr_url_hits
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.latest_todo_result",
        sqlite_message_repository_latest_todo_result
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_session_timeline",
        sqlite_message_repository_read_session_timeline
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_prompt_page",
        sqlite_message_repository_read_prompt_page
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_display_message",
        sqlite_message_repository_read_display_message
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.latest_conversation_role",
        sqlite_message_repository_latest_conversation_role
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.latest_dialogue_message",
        sqlite_message_repository_latest_dialogue_message
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.message_storage_state",
        sqlite_message_repository_message_storage_state
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.latest_row_id",
        sqlite_message_repository_latest_row_id
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.message_role",
        sqlite_message_repository_message_role
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.resolve_active_row_id",
        sqlite_message_repository_resolve_active_row_id
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.rewritten_held_row_ids",
        sqlite_message_repository_rewritten_held_row_ids
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.plan_user_turn_rewind",
        sqlite_message_repository_plan_user_turn_rewind
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.has_platform_message_id",
        sqlite_message_repository_has_platform_message_id
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.has_gateway_input_owner",
        sqlite_message_repository_has_gateway_input_owner
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.gateway_input_owner_row",
        sqlite_message_repository_gateway_input_owner_row
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.latest_conversation_boundary",
        sqlite_message_repository_latest_conversation_boundary
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_compression_cooldown",
        sqlite_message_repository_read_compression_cooldown
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_compression_cooldown_snapshot",
        sqlite_message_repository_read_compression_cooldown_snapshot
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.terminal_tool_call_payloads",
        sqlite_message_repository_terminal_tool_call_payloads
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.blocked_tool_result_payloads",
        sqlite_message_repository_blocked_tool_result_payloads
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.has_any_message",
        sqlite_message_repository_has_any_message
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.spillover_reference_rows",
        sqlite_message_repository_spillover_reference_rows
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.read_snapshot",
        sqlite_message_repository_read_snapshot
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.display_index_complete",
        sqlite_message_repository_display_index_complete
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.ensure_display_index",
        sqlite_message_repository_ensure_display_index
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.display_generations",
        sqlite_message_repository_display_generations
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.transcript_segment_page",
        sqlite_message_repository_transcript_segment_page
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.transcript_handoff_rows",
        sqlite_message_repository_transcript_handoff_rows
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.transcript_handoffs_shown_before",
        sqlite_message_repository_transcript_handoffs_shown_before
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.transcript_tool_calls_before",
        sqlite_message_repository_transcript_tool_calls_before
    ),
    code!(
        "persistence.sqlite.conversation.messages:SQLiteMessageRepository.transcript_cursor_state",
        sqlite_message_repository_transcript_cursor_state
    ),
];
