//! `persistence.sqlite.conversation._store.transcript_repair` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.transcript_repair:transcript_row_snapshot`
fn transcript_row_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let digest = call(
            world,
            "hashlib:blake2b",
            Args::default().with("digest_size", Val::Int(16)),
        )
        .await?;
        let mut tag = Val::None;
        let mut data = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("persistence.sqlite.conversation._store.transcript_repair:_OWNED_COLUMNS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let column = thing_2;
            let value = item(world, &row, &column).await?;
            if value.is_none() {
                world
                    .call(&digest, "update", Args::new([Val::from(vec![78])]))
                    .await?;
                continue;
            }
            if world
                .is_instance(
                    &value,
                    &Val::tuple([
                        world.name("builtins:bytes")?,
                        world.name("builtins:bytearray")?,
                        world.name("builtins:memoryview")?,
                    ]),
                )
                .await?
            {
                let [part_3, part_4] = unpack(
                    world,
                    &Val::tuple([
                        Val::from(vec![66]),
                        call(world, "builtins:bytes", Args::new([value.clone()])).await?,
                    ]),
                )
                .await?;
                tag = part_3;
                data = part_4;
            } else if world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
            {
                let [part_5, part_6] = unpack(
                    world,
                    &Val::tuple([
                        Val::from(vec![83]),
                        world
                            .call(
                                &value,
                                "encode",
                                Args::new([text("utf-8"), text("surrogatepass")]),
                            )
                            .await?,
                    ]),
                )
                .await?;
                tag = part_5;
                data = part_6;
            } else {
                let [part_7, part_8] = unpack(
                    world,
                    &Val::tuple([
                        if world
                            .is_instance(&value, &world.name("builtins:float")?)
                            .await?
                        {
                            Val::from(vec![70])
                        } else {
                            Val::from(vec![73])
                        },
                        world
                            .call(
                                &call(world, "builtins:repr", Args::new([value.clone()])).await?,
                                "encode",
                                Args::new([text("ascii")]),
                            )
                            .await?,
                    ]),
                )
                .await?;
                tag = part_7;
                data = part_8;
            }
            world
                .call(
                    &digest,
                    "update",
                    Args::new([op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &tag,
                            &world
                                .call(
                                    &call(world, "builtins:len", Args::new([data.clone()])).await?,
                                    "to_bytes",
                                    Args::new([Val::Int(8), text("big")]),
                                )
                                .await?,
                        )
                        .await?,
                        &data,
                    )
                    .await?]),
                )
                .await?;
        }
        world.call(&digest, "hexdigest", Args::default()).await
    })
}

/// `persistence.sqlite.conversation._store.transcript_repair:stamp_inserted_row_snapshots`
fn stamp_inserted_row_snapshots(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let messages = locals.take("messages");
        let by_id = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &messages).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let msg = thing_3;
                if !(world
                    .is_instance(
                        &world
                            .call(&msg, "get", Args::new([text("_row_id")]))
                            .await?,
                        &world.name("builtins:int")?,
                    )
                    .await?)
                {
                    continue;
                }
                new_1.put(item(world, &msg, &text("_row_id")).await?, msg.clone());
            }
            new_1.done()
        };
        let mut row = Val::None;
        let mut each_4 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.transcript_repair:_id_chunks",
                Args::new([by_id.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let chunk = thing_5;
            let mut each_6 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_8 = String::new();
shown_8.push_str("SELECT * FROM messages WHERE session_id = ? AND id IN (");
shown_8 += &shown(world, &call(world, "persistence.sqlite.conversation._store.transcript_repair:_placeholders", Args::new([chunk.clone()])).await?, ' ', "").await?;
shown_8.push_str(")");
Val::from(shown_8) }, Val::tuple({ let mut all_9 = Vec::new();
all_9.push(session_id.clone());
all_9.extend(world.items(&chunk).await?);
all_9 })])).await?, "fetchall", Args::default()).await?).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                row = thing_7;
                let new_10 = call(world, "persistence.sqlite.conversation._store.transcript_repair:transcript_row_snapshot", Args::new([row.clone()])).await?;
                put_item(world, &item(world, &by_id, &call(world, "builtins:int", Args::new([item(world, &row, &text("id")).await?])).await?).await?, &world.look_up("persistence.sqlite.conversation._store.transcript_repair:DB_ROW_SNAPSHOT").await?, new_10).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.transcript_repair:_active_logical_message_row`
fn active_logical_message_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let role = locals.take("role");
        let message_uid = locals.take("message_uid");
        if message_uid.is_none() {
            return Ok(Val::None);
        }
        world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM messages WHERE session_id = ? AND active = 1 AND role = ? AND message_uid = ? ORDER BY id DESC LIMIT 1"), Val::tuple([session_id.clone(), role.clone(), message_uid.clone()])])).await?, "fetchone", Args::default()).await
    })
}

/// `persistence.sqlite.conversation._store.transcript_repair:_active_uid_dedupe`
fn active_uid_dedupe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let messages = locals.take("messages");
        let mut uid = Val::None;
        let candidate_uids = call(world, "builtins:sorted", Args::new([set(world, { let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &messages).await?;
while let Some(thing_3) = each_2.next(world).await? {
let msg = thing_3;
if !(world.is_instance(&msg, &world.name("builtins:dict")?).await? && matches!(world.call(&msg, "get", Args::new([world.look_up("persistence.sqlite.conversation._store.transcript_repair:RESTORED_FROM_STORE").await?])).await?, Val::Bool(true)) && !(world.is_instance(&world.call(&msg, "get", Args::new([text("_row_id")])).await?, &world.name("builtins:int")?).await?) && !(world.is_instance(&world.call(&msg, "get", Args::new([world.look_up("persistence.sqlite.conversation._store.transcript_repair:DB_ROW_SNAPSHOT").await?])).await?, &world.name("builtins:str")?).await?) && world.is_true(&{ uid = call(world, "persistence.sqlite.conversation._store.transcript_repair:message_uid_or_none", Args::new([msg.clone()])).await?; uid.clone() }).await?) { continue; }
all_1.push(uid.clone());
}
all_1 }).await?])).await?;
        let durable = NewDict::default().done();
        let mut row = Val::None;
        let mut each_4 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.transcript_repair:_id_chunks",
                Args::new([candidate_uids.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let chunk = thing_5;
            let mut each_6 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_8 = String::new();
shown_8.push_str("SELECT * FROM messages WHERE session_id = ? AND active = 1 AND message_uid IN (");
shown_8 += &shown(world, &call(world, "persistence.sqlite.conversation._store.transcript_repair:_placeholders", Args::new([chunk.clone()])).await?, ' ', "").await?;
shown_8.push_str(")");
Val::from(shown_8) }, Val::tuple({ let mut all_9 = Vec::new();
all_9.push(session_id.clone());
all_9.extend(world.items(&chunk).await?);
all_9 })])).await?, "fetchall", Args::default()).await?).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                row = thing_7;
                world
                    .call(
                        &world
                            .call(
                                &durable,
                                "setdefault",
                                Args::new([
                                    item(world, &row, &text("message_uid")).await?,
                                    list(vec![]),
                                ]),
                            )
                            .await?,
                        "append",
                        Args::new([row.clone()]),
                    )
                    .await?;
            }
        }
        Ok(durable.clone())
    })
}

/// `persistence.sqlite.conversation._store.transcript_repair:_retry_checkpoint_limits`
fn retry_checkpoint_limits(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        let durable = locals.take("durable");
        let limits = NewDict::default().done();
        let mut newest = Val::Int(0);
        let mut row = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:reversed", Args::new([messages.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let msg = thing_2;
            if !(world.is_instance(&msg, &world.name("builtins:dict")?).await? && matches!(world.call(&msg, "get", Args::new([world.look_up("persistence.sqlite.conversation._store.transcript_repair:TOOL_WRITE_RETRY").await?])).await?, Val::Bool(true)) && (equal(world, &world.call(&msg, "get", Args::new([text("role")])).await?, &text("assistant")).await?)) {
continue;
}
            let items = world
                .call(&msg, "get", Args::new([text("codex_reasoning_items")]))
                .await?;
            if world.is_true(&newest).await? {
                let new_3 = newest.clone();
                put_item(
                    world,
                    &limits,
                    &call(world, "builtins:id", Args::new([msg.clone()])).await?,
                    new_3,
                )
                .await?;
            }
            if !(world.is_true(&call(world, "persistence.sqlite.conversation._store.transcript_repair:has_compaction_checkpoint", Args::new([items.clone()])).await?).await?) {
continue;
}
            let raw = call(
                world,
                "persistence.sqlite.conversation._store.transcript_repair:_reasoning_json_text",
                Args::new([items.clone()]),
            )
            .await?;
            let mut each_4 = Each::of(world, &world.call(&durable, "get", Args::new([{ let first_6 = call(world, "persistence.sqlite.conversation._store.transcript_repair:message_uid_or_none", Args::new([msg.clone()])).await?;
if world.is_true(&first_6).await? { first_6 } else { text("") } }, Val::tuple([])])).await?).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                row = thing_5;
                if (equal(
                    world,
                    &item(world, &row, &text("role")).await?,
                    &text("assistant"),
                )
                .await?)
                    && (equal(
                        world,
                        &item(world, &row, &text("codex_reasoning_items")).await?,
                        &raw,
                    )
                    .await?)
                {
                    newest = call(
                        world,
                        "builtins:max",
                        Args::new([newest.clone(), item(world, &row, &text("id")).await?]),
                    )
                    .await?;
                }
            }
        }
        Ok(limits.clone())
    })
}

/// `persistence.sqlite.conversation._store.transcript_repair:_same_as_stored`
fn same_as_stored(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let rows = locals.take("rows");
        let serialize_message_fn = locals.take("serialize_message_fn");
        let encode_content_fn = locals.take("encode_content_fn");
        let decode_content_fn = locals.take("decode_content_fn");
        let checkpoint_row_id = locals.take("checkpoint_row_id");
        let mut kept = Val::None;
        let mut column = Val::None;
        let mut key = Val::None;
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            let serialized = call(
                world,
                "builtins:dict",
                Args::new([world
                    .call(
                        &serialize_message_fn,
                        "__call__",
                        Args::new([
                            msg.clone(),
                            call(
                                world,
                                "builtins:float",
                                Args::new([item(world, &row, &text("timestamp")).await?]),
                            )
                            .await?,
                        ]),
                    )
                    .await?]),
            )
            .await?;
            let items = world
                .call(&msg, "get", Args::new([text("codex_reasoning_items")]))
                .await?;
            if (ordered(
                world,
                &item(world, &row, &text("id")).await?,
                &checkpoint_row_id,
                std::cmp::Ordering::is_lt,
            )
            .await?)
                && (equal(
                    world,
                    &item(world, &row, &text("role")).await?,
                    &text("assistant"),
                )
                .await?)
                && world
                    .is_instance(&items, &world.name("builtins:list")?)
                    .await?
                && (!equal(
                    world,
                    &item(world, &serialized, &text("codex_reasoning_items")).await?,
                    &item(world, &row, &text("codex_reasoning_items")).await?,
                )
                .await?)
            {
                kept = call(
                    world,
                    "persistence.sqlite.conversation._store.transcript_repair:without_checkpoints",
                    Args::new([items.clone()]),
                )
                .await?;
                if !kept.is_none() {
                    put_item(world, &serialized, &text("codex_reasoning_items"), call(world, "persistence.sqlite.conversation._store.transcript_repair:_reasoning_json_text", Args::new([kept.clone()])).await?).await?;
                }
            }
            let mut each_3 = Each::of(world, &world.look_up("persistence.sqlite.conversation._store.transcript_repair:_RESTORE_MAY_OMIT").await?).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                column = part_5;
                key = part_6;
                if !(world
                    .is_true(&world.call(&msg, "get", Args::new([key.clone()])).await?)
                    .await?)
                {
                    put_item(
                        world,
                        &serialized,
                        &column,
                        item(world, &row, &column).await?,
                    )
                    .await?;
                }
            }
            if equal(world, &item(world, &serialized, &text("content")).await?, &world.call(&encode_content_fn, "__call__", Args::new([call(world, "persistence.sqlite.conversation._store.transcript_repair:_loaded_view_content", Args::new([item(world, &row, &text("role")).await?, world.call(&decode_content_fn, "__call__", Args::new([item(world, &row, &text("content")).await?])).await?])).await?])).await?).await? {
put_item(world, &serialized, &text("content"), item(world, &row, &text("content")).await?).await?;
}
            if {
                let mut found_7 = true;
                let mut each_9 = Each::of(world, &world.look_up("persistence.sqlite.conversation._store.transcript_repair:_REPLAY_COLUMNS").await?).await?;
                'search_8: while let Some(thing_10) = each_9.next(world).await? {
                    let column_2 = thing_10;
                    if !(equal(
                        world,
                        &item(world, &row, &column_2).await?,
                        &item(world, &serialized, &column_2).await?,
                    )
                    .await?)
                    {
                        found_7 = false;
                        break 'search_8;
                    }
                }
                found_7
            } {
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `persistence.sqlite.conversation._store.transcript_repair:resolve_and_repair_transcript_batch`
fn resolve_and_repair_transcript_batch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let messages = locals.take("messages");
        let encode_content_fn = locals.take("encode_content_fn");
        let decode_content_fn = locals.take("decode_content_fn");
        let serialize_message_fn = locals.take("serialize_message_fn");
        let decode_row_fn = locals.take("decode_row_fn");
        let persist_after_admission_interrupt = world
            .look_up(
                "persistence.sqlite.conversation._store.rules:_PERSIST_AFTER_ADMISSION_INTERRUPT",
            )
            .await?;
        let inserted_rows = list(vec![]);
        let durable_uids = call(
            world,
            "persistence.sqlite.conversation._store.transcript_repair:_active_uid_dedupe",
            Args::new([conn.clone(), session_id.clone(), messages.clone()]),
        )
        .await?;
        let checkpoint_limits = call(
            world,
            "persistence.sqlite.conversation._store.transcript_repair:_retry_checkpoint_limits",
            Args::new([messages.clone(), durable_uids.clone()]),
        )
        .await?;
        let mut stored = Val::None;
        let mut serialized = Val::None;
        let mut missing = Val::None;
        let mut decoded = Val::None;
        let mut each_1 = Each::of(world, &messages).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let msg = thing_2;
            let existing_row_id = if world
                .is_instance(&msg, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&msg, "get", Args::new([text("_row_id")]))
                    .await?
            } else {
                Val::None
            };
            let role = if world
                .is_instance(&msg, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&msg, "get", Args::new([text("role"), text("unknown")]))
                    .await?
            } else {
                text("unknown")
            };
            let expected = if world
                .is_instance(&msg, &world.name("builtins:dict")?)
                .await?
            {
                world.call(&msg, "get", Args::new([world.look_up("persistence.sqlite.conversation._store.transcript_repair:DB_ROW_SNAPSHOT").await?])).await?
            } else {
                Val::None
            };
            let mut target_row = Val::None;
            if world
                .is_instance(&existing_row_id, &world.name("builtins:int")?)
                .await?
            {
                target_row = call(
                    world,
                    "persistence.sqlite.conversation._store.transcript_repair:_active_message_row",
                    Args::new([
                        conn.clone(),
                        session_id.clone(),
                        existing_row_id.clone(),
                        role.clone(),
                    ]),
                )
                .await?;
            } else if world
                .is_instance(&expected, &world.name("builtins:str")?)
                .await?
            {
                target_row = call(world, "persistence.sqlite.conversation._store.transcript_repair:_active_logical_message_row", Args::new([conn.clone(), session_id.clone(), role.clone(), call(world, "persistence.sqlite.conversation._store.transcript_repair:message_uid_or_none", Args::new([msg.clone()])).await?])).await?;
            }
            if target_row.is_none() {
                if world.is_instance(&msg, &world.name("builtins:dict")?).await? && world.is_true(&{ stored = world.call(&durable_uids, "get", Args::new([{ let first_4 = call(world, "persistence.sqlite.conversation._store.transcript_repair:message_uid_or_none", Args::new([msg.clone()])).await?;
if world.is_true(&first_4).await? { first_4 } else { text("") } }])).await?; stored.clone() }).await? && !(world.is_true(&world.call(&msg, "get", Args::new([persist_after_admission_interrupt.clone()])).await?).await?) && world.is_true(&call(world, "persistence.sqlite.conversation._store.transcript_repair:_same_as_stored", Args::new([msg.clone(), stored.clone(), serialize_message_fn.clone(), encode_content_fn.clone(), decode_content_fn.clone(), world.call(&checkpoint_limits, "get", Args::new([call(world, "builtins:id", Args::new([msg.clone()])).await?, Val::Int(0)])).await?])).await?).await? {
let new_3 = Val::Bool(true);
put_item(world, &msg, &world.look_up("persistence.sqlite.conversation._store.transcript_repair:_DB_PERSISTED_MARKER").await?, new_3).await?;
continue;
}
                world
                    .call(&inserted_rows, "append", Args::new([msg.clone()]))
                    .await?;
                continue;
            }
            let target_id = call(
                world,
                "builtins:int",
                Args::new([item(world, &target_row, &text("id")).await?]),
            )
            .await?;
            put_item(world, &msg, &text("_row_id"), target_id.clone()).await?;
            call(world, "persistence.sqlite.conversation._store.transcript_repair:_fill_missing_tool_call_uids", Args::new([target_row.clone(), msg.clone()])).await?;
            let mut canonical = Val::None;
            let value_5 = Val::Bool(false);
            let mut adopt = value_5.clone();
            let mut wrote = value_5.clone();
            let mut hand_back = value_5.clone();
            if world.is_instance(&expected, &world.name("builtins:str")?).await? {
adopt = Val::Bool(!equal(world, &call(world, "persistence.sqlite.conversation._store.transcript_repair:transcript_row_snapshot", Args::new([target_row.clone()])).await?, &expected).await?);
if !world.is_true(&adopt).await? {
serialized = world.call(&serialize_message_fn, "__call__", Args::new([msg.clone(), call(world, "builtins:float", Args::new([item(world, &target_row, &text("timestamp")).await?])).await?])).await?;
if item(world, &serialized, &text("token_count")).await?.is_none() {
serialized = { let new_6 = NewDict::default();
new_6.all(&serialized, world).await?;
new_6.put(text("token_count"), item(world, &target_row, &text("token_count")).await?);
new_6.done() };
}
if { let mut found_7 = false;
let mut each_9 = Each::of(world, &world.look_up("persistence.sqlite.conversation._store.transcript_repair:_OWNED_COLUMNS").await?).await?;
'search_8: while let Some(thing_10) = each_9.next(world).await? {
let column = thing_10;
if !equal(world, &item(world, &target_row, &column).await?, &item(world, &serialized, &column).await?).await? {
found_7 = true;
break 'search_8;
}
}
found_7 } {
call(world, "persistence.sqlite.conversation._store.transcript_repair:_rewrite_row", Args::new([conn.clone(), session_id.clone(), target_row.clone(), serialized.clone()])).await?;
wrote = Val::Bool(true);
}
hand_back = Val::Bool(true);
}
} else if (equal(world, &role, &text("assistant")).await?) && world.is_true(&call(world, "persistence.sqlite.conversation._store.transcript_repair:is_content_blank", Args::new([world.call(&decode_content_fn, "__call__", Args::new([item(world, &target_row, &text("content")).await?])).await?])).await?).await? {
wrote = Val::Bool(ordered(world, &world.get(&world.call(&conn, "execute", Args::new([text("UPDATE messages SET content = ? WHERE id = ? AND session_id = ? AND content IS ?"), Val::tuple([world.call(&encode_content_fn, "__call__", Args::new([world.call(&msg, "get", Args::new([text("content")])).await?])).await?, target_id.clone(), session_id.clone(), item(world, &target_row, &text("content")).await?])])).await?, "rowcount").await?, &Val::Int(0), std::cmp::Ordering::is_gt).await?);
} else if equal(world, &role, &text("assistant")).await? {
canonical = { let new_11 = NewDict::default();
new_11.put(text("content"), world.call(&decode_content_fn, "__call__", Args::new([item(world, &target_row, &text("content")).await?])).await?);
new_11.put(world.look_up("persistence.sqlite.conversation._store.transcript_repair:_CONTENT_ONLY").await?, Val::Bool(true));
new_11.done() };
}
            let final_row = if world.is_true(&wrote).await? {
                world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    text("SELECT * FROM messages WHERE id = ? AND session_id = ?"),
                                    Val::tuple([target_id.clone(), session_id.clone()]),
                                ]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?
            } else {
                target_row.clone()
            };
            if world.is_true(&hand_back).await? {
                missing = {
                    let new_12 = NewDict::default();
                    let mut each_13 = Each::of(world, &world.look_up("persistence.sqlite.conversation._store.transcript_repair:_LIVE_MISSING_METADATA").await?).await?;
                    while let Some(thing_14) = each_13.next(world).await? {
                        let c = thing_14;
                        if !(world
                            .call(&msg, "get", Args::new([c.clone()]))
                            .await?
                            .is_none())
                        {
                            continue;
                        }
                        new_12.put(c.clone(), item(world, &final_row, &c).await?);
                    }
                    new_12.done()
                };
                if {
                    let mut found_19 = false;
                    let mut each_21 = Each::of(
                        world,
                        &world.call(&missing, "values", Args::default()).await?,
                    )
                    .await?;
                    'search_20: while let Some(thing_22) = each_21.next(world).await? {
                        let value = thing_22;
                        if !value.is_none() {
                            found_19 = true;
                            break 'search_20;
                        }
                    }
                    found_19
                } {
                    decoded = world
                        .call(&decode_row_fn, "__call__", Args::new([final_row.clone()]))
                        .await?;
                    canonical = {
                        let new_15 = NewDict::default();
                        let mut each_16 = Each::of(world, &missing).await?;
                        while let Some(thing_17) = each_16.next(world).await? {
                            let c = thing_17;
                            if !(contains(world, &decoded, &c).await?) {
                                continue;
                            }
                            new_15.put(c.clone(), item(world, &decoded, &c).await?);
                        }
                        new_15.done()
                    };
                    let new_18 = Val::Bool(true);
                    put_item(world, &canonical, &world.look_up("persistence.sqlite.conversation._store.transcript_repair:_METADATA_ONLY").await?, new_18).await?;
                }
            }
            put_item(
                world,
                &msg,
                &text("timestamp"),
                item(world, &final_row, &text("timestamp")).await?,
            )
            .await?;
            call(
                world,
                "persistence.sqlite.conversation._store.transcript_repair:_restore_row_identity",
                Args::new([final_row.clone(), msg.clone()]),
            )
            .await?;
            let new_23 = call(
                world,
                "persistence.sqlite.conversation._store.transcript_repair:transcript_row_snapshot",
                Args::new([final_row.clone()]),
            )
            .await?;
            put_item(
                world,
                &msg,
                &world
                    .look_up(
                        "persistence.sqlite.conversation._store.transcript_repair:DB_ROW_SNAPSHOT",
                    )
                    .await?,
                new_23,
            )
            .await?;
            if world.is_true(&adopt).await? {
                canonical = world
                    .call(&decode_row_fn, "__call__", Args::new([final_row.clone()]))
                    .await?;
            }
            if world.is_true(&canonical).await? {
                let new_24 = canonical.clone();
                put_item(world, &msg, &world.look_up("persistence.sqlite.conversation._store.transcript_repair:CANONICAL_ROW").await?, new_24).await?;
            } else {
                world.call(&msg, "pop", Args::new([world.look_up("persistence.sqlite.conversation._store.transcript_repair:CANONICAL_ROW").await?, Val::None])).await?;
            }
        }
        Ok(inserted_rows.clone())
    })
}

/// `persistence.sqlite.conversation._store.transcript_repair:_rewrite_row`
fn rewrite_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let target_row = locals.take("target_row");
        let serialized = locals.take("serialized");
        let old_identity = item(world, &target_row, &text("display_identity")).await?;
        let old_peer_ids = if !old_identity.is_none() {
            list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT id FROM messages WHERE session_id = ? AND id != ? AND (active = 1 OR compacted = 1) AND display_identity IS ?"), Val::tuple([session_id.clone(), item(world, &target_row, &text("id")).await?, old_identity.clone()])])).await?, "fetchall", Args::default()).await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let row = thing_3;
                    all_1.push(
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &row, &text("id")).await?]),
                        )
                        .await?,
                    );
                }
                all_1
            })
        } else {
            list(vec![])
        };
        let assignments = world.call(&text(", "), "join", Args::new([list({ let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &world.look_up("persistence.sqlite.conversation._store.transcript_repair:_OWNED_COLUMNS").await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let column = thing_6;
all_4.push({ let mut shown_7 = String::new();
shown_7 += &shown(world, &column, ' ', "").await?;
shown_7.push_str(" = ?");
Val::from(shown_7) });
}
all_4 })])).await?;
        let ask = {
            let mut shown_8 = String::new();
            shown_8.push_str("'$.");
            shown_8 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite.conversation._store.transcript_repair:TYPED_ASK")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_8.push_str("'");
            Val::from(shown_8)
        };
        let stamp_outlived_content = {
            let mut shown_9 = String::new();
            shown_9.push_str("json_valid(display_metadata) AND json_extract(display_metadata, ");
            shown_9 += &shown(world, &ask, ' ', "").await?;
            shown_9.push_str(
                ") IS NOT NULL AND content IS NOT ? AND json_extract(COALESCE(?, '{}'), ",
            );
            shown_9 += &shown(world, &ask, ' ', "").await?;
            shown_9.push_str(") IS NULL");
            Val::from(shown_9)
        };
        world.call(&conn, "execute", Args::new([{ let mut shown_10 = String::new();
shown_10.push_str("UPDATE messages SET ");
shown_10 += &shown(world, &assignments, ' ', "").await?;
shown_10.push_str(", display_metadata = CASE WHEN ");
shown_10 += &shown(world, &stamp_outlived_content, ' ', "").await?;
shown_10.push_str(" THEN json_remove(display_metadata, ");
shown_10 += &shown(world, &ask, ' ', "").await?;
shown_10.push_str(") ELSE display_metadata END WHERE id = ? AND session_id = ?");
Val::from(shown_10) }, list({ let mut all_11 = Vec::new();
all_11.extend(world.items(&world.iterator(&list({ let mut all_12 = Vec::new();
let mut each_13 = Each::of(world, &world.look_up("persistence.sqlite.conversation._store.transcript_repair:_OWNED_COLUMNS").await?).await?;
while let Some(thing_14) = each_13.next(world).await? {
let column = thing_14;
all_12.push(item(world, &serialized, &column).await?);
}
all_12 })).await?).await?);
all_11.push(item(world, &serialized, &text("content")).await?);
all_11.push(item(world, &serialized, &text("display_metadata")).await?);
all_11.push(call(world, "builtins:int", Args::new([item(world, &target_row, &text("id")).await?])).await?);
all_11.push(session_id.clone());
all_11 })])).await?;
        let repair_reply_hold = world
            .look_up("persistence.sqlite.conversation._store.reply_delivery:repair_reply_hold")
            .await?;
        world
            .call(
                &repair_reply_hold,
                "__call__",
                Args::new([
                    conn.clone(),
                    session_id.clone(),
                    target_row.clone(),
                    serialized.clone(),
                ]),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.transcript_repair:_restore_display_index",
            Args::new([
                conn.clone(),
                session_id.clone(),
                target_row.clone(),
                serialized.clone(),
                old_identity.clone(),
                old_peer_ids.clone(),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.transcript_repair:_restore_display_index`
fn restore_display_index(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let target_row = locals.take("target_row");
        let serialized = locals.take("serialized");
        let old_identity = locals.take("old_identity");
        let old_peer_ids = locals.take("old_peer_ids");
        if world.is_true(&old_peer_ids).await? {
            let placeholders = call(
                world,
                "persistence.sqlite.conversation._store.transcript_repair:_placeholders",
                Args::new([old_peer_ids.clone()]),
            )
            .await?;
            let old_order = call(world, "builtins:min", Args::new([old_peer_ids.clone()])).await?;
            world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("UPDATE messages SET display_identity = ?, display_order = ? WHERE session_id = ? AND id IN (");
shown_1 += &shown(world, &placeholders, ' ', "").await?;
shown_1.push_str(")");
Val::from(shown_1) }, Val::tuple({ let mut all_2 = Vec::new();
all_2.push(old_identity.clone());
all_2.push(old_order.clone());
all_2.push(session_id.clone());
all_2.extend(world.items(&old_peer_ids).await?);
all_2 })])).await?;
        }
        let target_id = call(
            world,
            "builtins:int",
            Args::new([item(world, &target_row, &text("id")).await?]),
        )
        .await?;
        let new_identity = item(world, &serialized, &text("display_identity")).await?;
        let visible = call(
            world,
            "builtins:bool",
            Args::new([{
                let first_3 = item(world, &target_row, &text("active")).await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    item(world, &target_row, &text("compacted")).await?
                }
            }]),
        )
        .await?;
        if !world.is_true(&visible).await? {
            world.call(&conn, "execute", Args::new([text("UPDATE messages SET display_identity = ?, display_order = ? WHERE id = ? AND session_id = ?"), Val::tuple([new_identity.clone(), target_id.clone(), target_id.clone(), session_id.clone()])])).await?;
            return Ok(Val::None);
        }
        let peers = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, display_order FROM messages WHERE session_id = ? AND id != ? AND (active = 1 OR compacted = 1) AND display_identity IS ?"), Val::tuple([session_id.clone(), target_id.clone(), new_identity.clone()])])).await?, "fetchall", Args::default()).await?;
        let new_order = call(
            world,
            "builtins:min",
            Args::new([op(
                world,
                Op::Add,
                &list(vec![target_id.clone()]),
                &list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(world, &peers).await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let peer = thing_6;
                        all_4.push(
                            call(
                                world,
                                "builtins:int",
                                Args::new([
                                    if !item(world, &peer, &text("display_order")).await?.is_none()
                                    {
                                        item(world, &peer, &text("display_order")).await?
                                    } else {
                                        item(world, &peer, &text("id")).await?
                                    },
                                ]),
                            )
                            .await?,
                        );
                    }
                    all_4
                }),
            )
            .await?]),
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("UPDATE messages SET display_identity = ?, display_order = ? WHERE id = ? AND session_id = ?"), Val::tuple([new_identity.clone(), new_order.clone(), target_id.clone(), session_id.clone()])])).await?;
        if world.is_true(&peers).await? {
            world
                .call(
                    &conn,
                    "executemany",
                    Args::new([
                        text(
                            "UPDATE messages SET display_order = ? WHERE id = ? AND session_id = ?",
                        ),
                        list({
                            let mut all_7 = Vec::new();
                            let mut each_8 = Each::of(world, &peers).await?;
                            while let Some(thing_9) = each_8.next(world).await? {
                                let peer = thing_9;
                                all_7.push(Val::tuple([
                                    new_order.clone(),
                                    call(
                                        world,
                                        "builtins:int",
                                        Args::new([item(world, &peer, &text("id")).await?]),
                                    )
                                    .await?,
                                    session_id.clone(),
                                ]));
                            }
                            all_7
                        }),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.transcript_repair:_active_message_row`
fn active_message_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let row_id = locals.take("row_id");
        let role = locals.take("role");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM messages WHERE id = ? AND session_id = ?"),
                            Val::tuple([row_id.clone(), session_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none() || (!equal(world, &item(world, &row, &text("role")).await?, &role).await?)
        {
            return Ok(Val::None);
        }
        if equal(
            world,
            &call(
                world,
                "builtins:int",
                Args::new([{
                    let first_1 = item(world, &row, &text("active")).await?;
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
        .await?
        {
            return Ok(row.clone());
        }
        if item(world, &row, &text("display_identity"))
            .await?
            .is_none()
        {
            return Ok(row.clone());
        }
        let payload_predicates = world.call(&text(" AND "), "join", Args::new([list({ let mut all_2 = Vec::new();
let mut each_3 = Each::of(world, &world.look_up("persistence.sqlite.conversation._store.transcript_repair:_REPAIR_COLUMNS").await?).await?;
while let Some(thing_4) = each_3.next(world).await? {
let column = thing_4;
all_2.push({ let mut shown_5 = String::new();
shown_5 += &shown(world, &column, ' ', "").await?;
shown_5.push_str(" IS ?");
Val::from(shown_5) });
}
all_2 })])).await?;
        let clones = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("SELECT * FROM messages WHERE session_id = ? AND active = 1 AND role = ? AND display_identity IS ? AND timestamp IS ? AND id != ? AND ");
shown_6 += &shown(world, &payload_predicates, ' ', "").await?;
shown_6.push_str(" ORDER BY id DESC LIMIT 2");
Val::from(shown_6) }, Val::tuple({ let mut all_7 = Vec::new();
all_7.push(session_id.clone());
all_7.push(role.clone());
all_7.push(item(world, &row, &text("display_identity")).await?);
all_7.push(item(world, &row, &text("timestamp")).await?);
all_7.push(item(world, &row, &text("id")).await?);
all_7.extend(world.items(&world.iterator(&list({ let mut all_8 = Vec::new();
let mut each_9 = Each::of(world, &world.look_up("persistence.sqlite.conversation._store.transcript_repair:_REPAIR_COLUMNS").await?).await?;
while let Some(thing_10) = each_9.next(world).await? {
let column = thing_10;
all_8.push(item(world, &row, &column).await?);
}
all_8 })).await?).await?);
all_7 })])).await?, "fetchall", Args::default()).await?;
        Ok(
            if equal(
                world,
                &call(world, "builtins:len", Args::new([clones.clone()])).await?,
                &Val::Int(1),
            )
            .await?
            {
                item(world, &clones, &Val::Int(0)).await?
            } else {
                row.clone()
            },
        )
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.transcript_repair:transcript_row_snapshot",
        transcript_row_snapshot
    ),
    code!(
        "persistence.sqlite.conversation._store.transcript_repair:stamp_inserted_row_snapshots",
        stamp_inserted_row_snapshots
    ),
    code!(
        "persistence.sqlite.conversation._store.transcript_repair:_active_logical_message_row",
        active_logical_message_row
    ),
    code!(
        "persistence.sqlite.conversation._store.transcript_repair:_active_uid_dedupe",
        active_uid_dedupe
    ),
    code!(
        "persistence.sqlite.conversation._store.transcript_repair:_retry_checkpoint_limits",
        retry_checkpoint_limits
    ),
    code!(
        "persistence.sqlite.conversation._store.transcript_repair:_same_as_stored",
        same_as_stored
    ),
    code!(
        "persistence.sqlite.conversation._store.transcript_repair:resolve_and_repair_transcript_batch",
        resolve_and_repair_transcript_batch
    ),
    code!(
        "persistence.sqlite.conversation._store.transcript_repair:_rewrite_row",
        rewrite_row
    ),
    code!(
        "persistence.sqlite.conversation._store.transcript_repair:_restore_display_index",
        restore_display_index
    ),
    code!(
        "persistence.sqlite.conversation._store.transcript_repair:_active_message_row",
        active_message_row
    ),
];
