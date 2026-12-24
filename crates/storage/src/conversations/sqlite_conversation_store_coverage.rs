//! `persistence.sqlite.conversation._store.coverage` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.coverage:_text_of`
fn text_of(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        if world
            .is_instance(&content, &world.name("builtins:str")?)
            .await?
        {
            return Ok(content.clone());
        }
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
                        let mut each_2 = Each::of(world, &content).await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let part = thing_3;
                            if !(world
                                .is_instance(&part, &world.name("builtins:dict")?)
                                .await?
                                && (contains(
                                    world,
                                    &set(
                                        world,
                                        vec![text("text"), text("input_text"), text("output_text")],
                                    )
                                    .await?,
                                    &world.call(&part, "get", Args::new([text("type")])).await?,
                                )
                                .await?))
                            {
                                continue;
                            }
                            all_1.push(
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_4 = world
                                            .call(&part, "get", Args::new([text("text")]))
                                            .await?;
                                        if world.is_true(&first_4).await? {
                                            first_4
                                        } else {
                                            text("")
                                        }
                                    }]),
                                )
                                .await?,
                            );
                        }
                        all_1
                    })]),
                )
                .await;
        }
        Ok(text(""))
    })
}

/// `persistence.sqlite.conversation._store.coverage:_holds_as_block`
fn holds_as_block(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let inner = locals.take("inner");
        let outer = locals.take("outer");
        let mut start = world
            .call(&outer, "find", Args::new([inner.clone()]))
            .await?;
        while !equal(world, &start, &Val::Int(-1)).await? {
            let end = op(
                world,
                Op::Add,
                &start,
                &call(world, "builtins:len", Args::new([inner.clone()])).await?,
            )
            .await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &item(
                                world,
                                &world
                                    .call(
                                        &item(
                                            world,
                                            &outer,
                                            &slice(world, Val::None, start.clone(), Val::None)
                                                .await?,
                                        )
                                        .await?,
                                        "rpartition",
                                        Args::new([text("\n")]),
                                    )
                                    .await?,
                                &Val::Int(2),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
                && !(world
                    .is_true(
                        &world
                            .call(
                                &item(
                                    world,
                                    &world
                                        .call(
                                            &item(
                                                world,
                                                &outer,
                                                &slice(world, end.clone(), Val::None, Val::None)
                                                    .await?,
                                            )
                                            .await?,
                                            "partition",
                                            Args::new([text("\n")]),
                                        )
                                        .await?,
                                    &Val::Int(0),
                                )
                                .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?)
            {
                return Ok(Val::Bool(true));
            }
            start = world
                .call(
                    &outer,
                    "find",
                    Args::new([
                        inner.clone(),
                        op(world, Op::Add, &start, &Val::Int(1)).await?,
                    ]),
                )
                .await?;
        }
        Ok(Val::Bool(false))
    })
}

/// `persistence.sqlite.conversation._store.coverage:_images_replaced`
fn images_replaced(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stored = locals.take("stored");
        let held = locals.take("held");
        let is_image_part = world
            .look_up("persistence.sqlite.conversation._store.rules:_is_image_part")
            .await?;
        if !(world
            .is_instance(&stored, &world.name("builtins:list")?)
            .await?
            && world
                .is_instance(&held, &world.name("builtins:list")?)
                .await?)
            || (!equal(
                world,
                &call(world, "builtins:len", Args::new([stored.clone()])).await?,
                &call(world, "builtins:len", Args::new([held.clone()])).await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut swapped = Val::Bool(false);
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:zip",
                Args::new([stored.clone(), held.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let was = part_3;
            let now = part_4;
            if equal(world, &was, &now).await? {
                continue;
            }
            if !(world
                .is_true(
                    &world
                        .call(&is_image_part, "__call__", Args::new([was.clone()]))
                        .await?,
                )
                .await?
                && world
                    .is_instance(&now, &world.name("builtins:dict")?)
                    .await?
                && (equal(
                    world,
                    &world.call(&now, "get", Args::new([text("type")])).await?,
                    &text("text"),
                )
                .await?))
            {
                return Ok(Val::Bool(false));
            }
            swapped = Val::Bool(true);
        }
        Ok(swapped.clone())
    })
}

/// `persistence.sqlite.conversation._store.coverage:_carried_tail_ids`
fn carried_tail_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let tail_ids = locals.take("tail_ids");
        let compacted_messages = locals.take("compacted_messages");
        if !world.is_true(&tail_ids).await? || !world.is_true(&compacted_messages).await? {
            return Ok(Val::tuple([
                NewDict::default().done(),
                call(world, "builtins:set", Args::default()).await?,
            ]));
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.coverage:_index_held_dicts",
                Args::new([holder.clone(), compacted_messages.clone()]),
            )
            .await?,
        )
        .await?;
        let by_row = part_1;
        let by_uid = part_2;
        let rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("SELECT * FROM messages WHERE id IN (");
shown_3 += &shown(world, &call(world, "persistence.sqlite.conversation._store.coverage:_placeholders", Args::new([tail_ids.clone()])).await?, ' ', "").await?;
shown_3.push_str(") ORDER BY id");
Val::from(shown_3) }, tail_ids.clone()])).await?, "fetchall", Args::default()).await?;
        let active_named = if world.is_true(&by_row).await? && world.is_true(&rows).await? {
            call(
                world,
                "persistence.sqlite.conversation._store.coverage:_active_named_row_ids",
                Args::new([
                    conn.clone(),
                    item(
                        world,
                        &item(world, &rows, &Val::Int(0)).await?,
                        &text("session_id"),
                    )
                    .await?,
                    by_row.clone(),
                ]),
            )
            .await?
        } else {
            call(world, "builtins:set", Args::default()).await?
        };
        let carried = NewDict::default().done();
        let mut row = Val::None;
        let mut index = Val::None;
        let mut each_4 = Each::of(world, &rows).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            row = thing_5;
            index = call(
                world,
                "persistence.sqlite.conversation._store.coverage:_claim_stored_copy",
                Args::new([
                    holder.clone(),
                    row.clone(),
                    compacted_messages.clone(),
                    by_row.clone(),
                    by_uid.clone(),
                    call(
                        world,
                        "builtins:set",
                        Args::new([world.call(&carried, "values", Args::default()).await?]),
                    )
                    .await?,
                    active_named.clone(),
                ]),
            )
            .await?;
            if !index.is_none() {
                let new_6 = index.clone();
                put_item(
                    world,
                    &carried,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &row, &text("id")).await?]),
                    )
                    .await?,
                    new_6,
                )
                .await?;
            }
        }
        let named_uids = set(world, {
            let mut all_7 = Vec::new();
            all_7.extend(world.items(&by_uid).await?);
            all_7.extend(
                world
                    .items(
                        &world
                            .iterator(&list({
                                let mut all_8 = Vec::new();
                                let mut each_9 = Each::of(
                                    world,
                                    &world.call(&by_row, "values", Args::default()).await?,
                                )
                                .await?;
                                while let Some(thing_10) = each_9.next(world).await? {
                                    let named = thing_10;
                                    if !(!item(world, &named, &Val::Int(2)).await?.is_none()) {
                                        continue;
                                    }
                                    all_8.push(item(world, &named, &Val::Int(2)).await?);
                                }
                                all_8
                            }))
                            .await?,
                    )
                    .await?,
            );
            all_7
        })
        .await?;
        let held_elsewhere = call(
            world,
            "persistence.sqlite.conversation._store.coverage:_uids_active_outside",
            Args::new([
                conn.clone(),
                rows.clone(),
                tail_ids.clone(),
                named_uids.clone(),
            ]),
        )
        .await?;
        let tail_uids = call(world, "persistence.sqlite.conversation._store.coverage:Counter", Args::new([list({ let mut all_11 = Vec::new();
let mut each_12 = Each::of(world, &rows).await?;
while let Some(thing_13) = each_12.next(world).await? {
let row_2 = thing_13;
if !(world.is_true(&item(world, &row_2, &world.look_up("persistence.sqlite.conversation._store.coverage:MESSAGE_UID").await?).await?).await?) { continue; }
all_11.push(item(world, &row_2, &world.look_up("persistence.sqlite.conversation._store.coverage:MESSAGE_UID").await?).await?);
}
all_11 })])).await?;
        let weak = call(world, "builtins:set", Args::default()).await?;
        let mut each_14 = Each::of(world, &rows).await?;
        while let Some(thing_15) = each_14.next(world).await? {
            row = thing_15;
            let [part_17, part_18] = unpack(
                world,
                &Val::tuple([
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &row, &text("id")).await?]),
                    )
                    .await?,
                    {
                        let first_16 = item(
                            world,
                            &row,
                            &world
                                .look_up(
                                    "persistence.sqlite.conversation._store.coverage:MESSAGE_UID",
                                )
                                .await?,
                        )
                        .await?;
                        if world.is_true(&first_16).await? {
                            first_16
                        } else {
                            Val::None
                        }
                    },
                ]),
            )
            .await?;
            let row_id = part_17;
            let row_uid = part_18;
            if (contains(world, &carried, &row_id).await?)
                || row_uid.is_none()
                || (!equal(
                    world,
                    &item(world, &tail_uids, &row_uid).await?,
                    &Val::Int(1),
                )
                .await?)
                || (contains(world, &held_elsewhere, &row_uid).await?)
            {
                continue;
            }
            index = call(
                world,
                "persistence.sqlite.conversation._store.coverage:_rewritten_carry",
                Args::new([
                    holder.clone(),
                    row.clone(),
                    row_uid.clone(),
                    compacted_messages.clone(),
                    by_row.clone(),
                    by_uid.clone(),
                    call(
                        world,
                        "builtins:set",
                        Args::new([world.call(&carried, "values", Args::default()).await?]),
                    )
                    .await?,
                    active_named.clone(),
                ]),
            )
            .await?;
            if !index.is_none() {
                put_item(world, &carried, &row_id, index.clone()).await?;
                world
                    .call(&weak, "add", Args::new([row_id.clone()]))
                    .await?;
            }
        }
        Ok(Val::tuple([carried.clone(), weak.clone()]))
    })
}

/// `persistence.sqlite.conversation._store.coverage:_active_named_row_ids`
fn active_named_row_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let by_row = locals.take("by_row");
        let named_ids = call(world, "builtins:sorted", Args::new([by_row.clone()])).await?;
        if !world.is_true(&named_ids).await? {
            return call(world, "builtins:set", Args::default()).await;
        }
        set(world, { let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &call(world, "persistence.sqlite.conversation._store.coverage:_id_chunks", Args::new([named_ids.clone()])).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let chunk = thing_3;
let mut each_4 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("SELECT id FROM messages WHERE session_id = ? AND active = 1 AND id IN (");
shown_6 += &shown(world, &call(world, "persistence.sqlite.conversation._store.coverage:_placeholders", Args::new([chunk.clone()])).await?, ' ', "").await?;
shown_6.push_str(")");
Val::from(shown_6) }, Val::tuple({ let mut all_7 = Vec::new();
all_7.push(session_id.clone());
all_7.extend(world.items(&chunk).await?);
all_7 })])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
let found = thing_5;
all_1.push(call(world, "builtins:int", Args::new([item(world, &found, &text("id")).await?])).await?);
}
}
all_1 }).await
    })
}

/// `persistence.sqlite.conversation._store.coverage:_index_held_dicts`
fn index_held_dicts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let compacted_messages = locals.take("compacted_messages");
        let by_row = NewDict::default().done();
        let by_uid = NewDict::default().done();
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:enumerate",
                Args::new([compacted_messages.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let index = part_3;
            let message = part_4;
            if !(world
                .is_instance(&message, &world.name("builtins:dict")?)
                .await?)
            {
                continue;
            }
            let identity = call(
                world,
                "persistence.sqlite.conversation._store.coverage:_row_identity",
                Args::new([
                    world
                        .call(&message, "get", Args::new([text("role"), text("unknown")]))
                        .await?,
                    world
                        .call(&message, "get", Args::new([text("content")]))
                        .await?,
                    world
                        .call(&message, "get", Args::new([text("tool_call_id")]))
                        .await?,
                    call(
                        world,
                        "persistence.sqlite.conversation._store.coverage:_parse_tool_calls",
                        Args::new([world
                            .call(&message, "get", Args::new([text("tool_calls")]))
                            .await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
            let raw_row_id = world
                .call(&message, "get", Args::new([text("_row_id")]))
                .await?;
            let row_id = if world
                .is_instance(&raw_row_id, &world.name("builtins:int")?)
                .await?
                && !(world
                    .is_instance(&raw_row_id, &world.name("builtins:bool")?)
                    .await?)
                && (ordered(world, &raw_row_id, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            {
                raw_row_id.clone()
            } else {
                Val::None
            };
            let uid = call(
                world,
                "persistence.sqlite.conversation._store.coverage:message_uid_or_none",
                Args::new([message.clone()]),
            )
            .await?;
            if !row_id.is_none() {
                world
                    .call(
                        &by_row,
                        "setdefault",
                        Args::new([
                            row_id.clone(),
                            Val::tuple([index.clone(), identity.clone(), uid.clone()]),
                        ]),
                    )
                    .await?;
            }
            if !uid.is_none() {
                world
                    .call(
                        &world
                            .call(
                                &by_uid,
                                "setdefault",
                                Args::new([uid.clone(), list(vec![])]),
                            )
                            .await?,
                        "append",
                        Args::new([Val::tuple([
                            index.clone(),
                            identity.clone(),
                            row_id.clone(),
                        ])]),
                    )
                    .await?;
            }
        }
        Ok(Val::tuple([by_row.clone(), by_uid.clone()]))
    })
}

/// `persistence.sqlite.conversation._store.coverage:_claim_stored_copy`
fn claim_stored_copy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let row = locals.take("row");
        let compacted_messages = locals.take("compacted_messages");
        let by_row = locals.take("by_row");
        let by_uid = locals.take("by_uid");
        let claimed = locals.take("claimed");
        let active_named = locals.take("active_named");
        let identity = call(
            world,
            "persistence.sqlite.conversation._store.coverage:_row_identity",
            Args::new([
                item(world, &row, &text("role")).await?,
                call(
                    world,
                    "persistence.sqlite.conversation._store.coverage:_decode_content",
                    Args::new([item(world, &row, &text("content")).await?]),
                )
                .await?,
                item(world, &row, &text("tool_call_id")).await?,
                call(
                    world,
                    "persistence.sqlite.conversation._store.coverage:_parse_tool_calls",
                    Args::new([item(world, &row, &text("tool_calls")).await?]),
                )
                .await?,
            ]),
        )
        .await?;
        let named = world
            .call(
                &by_row,
                "get",
                Args::new([call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &text("id")).await?]),
                )
                .await?]),
            )
            .await?;
        let mut candidates = if world.is_true(&named).await?
            && (equal(world, &item(world, &named, &Val::Int(1)).await?, &identity).await?)
            && world
                .is_true(&item(world, &named, &Val::Int(2)).await?)
                .await?
            && (equal(
                world,
                &item(world, &named, &Val::Int(2)).await?,
                &item(
                    world,
                    &row,
                    &world
                        .look_up("persistence.sqlite.conversation._store.coverage:MESSAGE_UID")
                        .await?,
                )
                .await?,
            )
            .await?)
        {
            list(vec![item(world, &named, &Val::Int(0)).await?])
        } else {
            list(vec![])
        };
        let row_uid = {
            let first_1 = item(
                world,
                &row,
                &world
                    .look_up("persistence.sqlite.conversation._store.coverage:MESSAGE_UID")
                    .await?,
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::None
            }
        };
        if world.is_true(&row_uid).await? {
            candidates = change(
                world,
                Op::Add,
                &candidates,
                &list({
                    let mut all_2 = Vec::new();
                    let mut each_3 = Each::of(
                        world,
                        &world
                            .call(&by_uid, "get", Args::new([row_uid.clone(), Val::tuple([])]))
                            .await?,
                    )
                    .await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let [part_5, part_6, part_7] = unpack(world, &thing_4).await?;
                        let index = part_5;
                        let held = part_6;
                        let held_row_id = part_7;
                        if !((equal(world, &held, &identity).await?)
                            && (held_row_id.is_none()
                                || (!contains(world, &active_named, &held_row_id).await?)))
                        {
                            continue;
                        }
                        all_2.push(index.clone());
                    }
                    all_2
                }),
            )
            .await?;
        }
        Ok({
            let mut found_8 = None;
            let mut each_10 = Each::of(world, &candidates).await?;
            'search_9: while let Some(thing_11) = each_10.next(world).await? {
                let index = thing_11;
                if !((!contains(world, &claimed, &index).await?)
                    && world
                        .is_true(
                            &call(
                                world,
                                "persistence.sqlite.conversation._store.coverage:_same_version",
                                Args::new([
                                    holder.clone(),
                                    row.clone(),
                                    item(world, &compacted_messages, &index).await?,
                                ]),
                            )
                            .await?,
                        )
                        .await?)
                {
                    continue;
                }
                found_8 = Some(index.clone());
                break 'search_9;
            }
            match found_8 {
                Some(found_8) => found_8,
                None => Val::None,
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.coverage:_rewritten_carry`
fn rewritten_carry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let row = locals.take("row");
        let row_uid = locals.take("row_uid");
        let compacted_messages = locals.take("compacted_messages");
        let by_row = locals.take("by_row");
        let by_uid = locals.take("by_uid");
        let claimed = locals.take("claimed");
        let active_named = locals.take("active_named");
        let named = world
            .call(
                &by_row,
                "get",
                Args::new([call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &text("id")).await?]),
                )
                .await?]),
            )
            .await?;
        let mut candidates = Val::None;
        if !named.is_none()
            && (equal(world, &item(world, &named, &Val::Int(2)).await?, &row_uid).await?)
        {
            candidates = list(vec![item(world, &named, &Val::Int(0)).await?]);
        } else {
            candidates = list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(&by_uid, "get", Args::new([row_uid.clone(), Val::tuple([])]))
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5, part_6] = unpack(world, &thing_3).await?;
                    let index = part_4;
                    let _identity = part_5;
                    let held_row_id = part_6;
                    if !(held_row_id.is_none()
                        || (!contains(world, &active_named, &held_row_id).await?))
                    {
                        continue;
                    }
                    all_1.push(index.clone());
                }
                all_1
            });
        }
        candidates = list({
            let mut all_7 = Vec::new();
            let mut each_8 = Each::of(world, &candidates).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let index = thing_9;
                if !(!contains(world, &claimed, &index).await?) {
                    continue;
                }
                all_7.push(index.clone());
            }
            all_7
        });
        if !equal(
            world,
            &call(world, "builtins:len", Args::new([candidates.clone()])).await?,
            &Val::Int(1),
        )
        .await?
        {
            return Ok(Val::None);
        }
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.conversation._store.coverage:_rewrite_explains",
                    Args::new([
                        holder.clone(),
                        row.clone(),
                        item(
                            world,
                            &compacted_messages,
                            &item(world, &candidates, &Val::Int(0)).await?,
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await?
        {
            return item(world, &candidates, &Val::Int(0)).await;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.coverage:_copy_of_current_row`
fn copy_of_current_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let held = locals.take("held");
        let transcript_row_snapshot = world
            .look_up(
                "persistence.sqlite.conversation._store.transcript_repair:transcript_row_snapshot",
            )
            .await?;
        let snapshot = world
            .call(
                &held,
                "get",
                Args::new([world
                    .look_up("persistence.sqlite.conversation._store.coverage:DB_ROW_SNAPSHOT")
                    .await?]),
            )
            .await?;
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&snapshot, &world.name("builtins:str")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(
                    equal(
                        world,
                        &snapshot,
                        &world
                            .call(
                                &transcript_row_snapshot,
                                "__call__",
                                Args::new([row.clone()]),
                            )
                            .await?,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.coverage:_rewrite_explains`
fn rewrite_explains(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let row = locals.take("row");
        let held = locals.take("held");
        let role = item(world, &row, &text("role")).await?;
        if !equal(
            world,
            &Val::tuple([
                world.call(&held, "get", Args::new([text("role")])).await?,
                {
                    let first_1 = world
                        .call(&held, "get", Args::new([text("tool_call_id")]))
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::None
                    }
                },
            ]),
            &Val::tuple([role.clone(), {
                let first_2 = item(world, &row, &text("tool_call_id")).await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    Val::None
                }
            }]),
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        if !equal(
            world,
            &{
                let first_3 = call(
                    world,
                    "persistence.sqlite.conversation._store.coverage:_parse_tool_calls",
                    Args::new([world
                        .call(&held, "get", Args::new([text("tool_calls")]))
                        .await?]),
                )
                .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    Val::None
                }
            },
            &{
                let first_4 = call(
                    world,
                    "persistence.sqlite.conversation._store.coverage:_parse_tool_calls",
                    Args::new([item(world, &row, &text("tool_calls")).await?]),
                )
                .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    Val::None
                }
            },
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let stored = call(
            world,
            "persistence.sqlite.conversation._store.coverage:_loaded_view_content",
            Args::new([
                role.clone(),
                call(
                    world,
                    "persistence.sqlite.conversation._store.coverage:_decode_content",
                    Args::new([item(world, &row, &text("content")).await?]),
                )
                .await?,
            ]),
        )
        .await?;
        let content = call(
            world,
            "persistence.sqlite.conversation._store.coverage:_loaded_view_content",
            Args::new([
                role.clone(),
                world
                    .call(&held, "get", Args::new([text("content")]))
                    .await?,
            ]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.conversation._store.coverage:_same_version",
                    Args::new([holder.clone(), row.clone(), held.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.conversation._store.coverage:_images_replaced",
                    Args::new([stored.clone(), content.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.conversation._store.coverage:_copy_of_current_row",
                    Args::new([row.clone(), held.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let stored_text = call(
            world,
            "persistence.sqlite.conversation._store.coverage:_text_of",
            Args::new([stored.clone()]),
        )
        .await?;
        Ok({
            let first_5 = call(
                world,
                "builtins:bool",
                Args::new([world.call(&stored_text, "strip", Args::default()).await?]),
            )
            .await?;
            if world.is_true(&first_5).await? {
                call(
                    world,
                    "persistence.sqlite.conversation._store.coverage:_holds_as_block",
                    Args::new([
                        stored_text.clone(),
                        call(
                            world,
                            "persistence.sqlite.conversation._store.coverage:_text_of",
                            Args::new([content.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?
            } else {
                first_5
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.coverage:_uids_active_outside`
fn uids_active_outside(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let rows = locals.take("rows");
        let tail_ids = locals.take("tail_ids");
        let named_uids = locals.take("named_uids");
        let wanted = call(
            world,
            "builtins:sorted",
            Args::new([set(world, {
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &rows).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let row = thing_3;
                    if !(contains(
                        world,
                        &named_uids,
                        &item(
                            world,
                            &row,
                            &world
                                .look_up(
                                    "persistence.sqlite.conversation._store.coverage:MESSAGE_UID",
                                )
                                .await?,
                        )
                        .await?,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_1.push(
                        item(
                            world,
                            &row,
                            &world
                                .look_up(
                                    "persistence.sqlite.conversation._store.coverage:MESSAGE_UID",
                                )
                                .await?,
                        )
                        .await?,
                    );
                }
                all_1
            })
            .await?]),
        )
        .await?;
        if !world.is_true(&wanted).await? {
            return call(world, "builtins:set", Args::default()).await;
        }
        let [part_4, part_5] = unpack(
            world,
            &Val::tuple([
                call(world, "builtins:set", Args::new([tail_ids.clone()])).await?,
                item(
                    world,
                    &item(world, &rows, &Val::Int(0)).await?,
                    &text("session_id"),
                )
                .await?,
            ]),
        )
        .await?;
        let tail = part_4;
        let session_id = part_5;
        set(world, { let mut all_6 = Vec::new();
let mut each_7 = Each::of(world, &call(world, "persistence.sqlite.conversation._store.coverage:_id_chunks", Args::new([wanted.clone()])).await?).await?;
while let Some(thing_8) = each_7.next(world).await? {
let chunk = thing_8;
let mut each_9 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_11 = String::new();
shown_11.push_str("SELECT id, ");
shown_11 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.coverage:MESSAGE_UID").await?, ' ', "").await?;
shown_11.push_str(" FROM messages WHERE session_id = ? AND active = 1 AND ");
shown_11 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.coverage:MESSAGE_UID").await?, ' ', "").await?;
shown_11.push_str(" IN (");
shown_11 += &shown(world, &call(world, "persistence.sqlite.conversation._store.coverage:_placeholders", Args::new([chunk.clone()])).await?, ' ', "").await?;
shown_11.push_str(")");
Val::from(shown_11) }, Val::tuple({ let mut all_12 = Vec::new();
all_12.push(session_id.clone());
all_12.extend(world.items(&chunk).await?);
all_12 })])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_10) = each_9.next(world).await? {
let found = thing_10;
if !(!contains(world, &tail, &call(world, "builtins:int", Args::new([item(world, &found, &text("id")).await?])).await?).await?) { continue; }
all_6.push(item(world, &found, &world.look_up("persistence.sqlite.conversation._store.coverage:MESSAGE_UID").await?).await?);
}
}
all_6 }).await
    })
}

/// `persistence.sqlite.conversation._store.coverage:refuse_stale_replacements`
fn refuse_stale_replacements(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let held = locals.take("held");
        let named = NewDict::default().done();
        let mut message = Val::None;
        let mut row_id = Val::None;
        let mut each_1 = Each::of(world, &held).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            message = thing_2;
            if !(world
                .is_instance(&message, &world.name("builtins:dict")?)
                .await?)
            {
                continue;
            }
            row_id = world
                .call(&message, "get", Args::new([text("_row_id")]))
                .await?;
            if world
                .is_instance(&row_id, &world.name("builtins:int")?)
                .await?
                && !(world
                    .is_instance(&row_id, &world.name("builtins:bool")?)
                    .await?)
                && (ordered(world, &row_id, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            {
                world
                    .call(
                        &named,
                        "setdefault",
                        Args::new([row_id.clone(), message.clone()]),
                    )
                    .await?;
            }
        }
        if !world.is_true(&named).await? {
            return Ok(NewDict::default().done());
        }
        let alive = call(
            world,
            "persistence.sqlite.conversation._store.coverage:_active_named_row_ids",
            Args::new([conn.clone(), session_id.clone(), named.clone()]),
        )
        .await?;
        let gone = NewDict::default().done();
        let mut uid = Val::None;
        let mut each_3 =
            Each::of(world, &world.call(&named, "items", Args::default()).await?).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            row_id = part_5;
            message = part_6;
            if (!contains(world, &alive, &row_id).await?)
                && world
                    .is_true(&{
                        uid = call(
                            world,
                            "persistence.sqlite.conversation._store.coverage:message_uid_or_none",
                            Args::new([message.clone()]),
                        )
                        .await?;
                        uid.clone()
                    })
                    .await?
            {
                world
                    .call(
                        &world
                            .call(&gone, "setdefault", Args::new([uid.clone(), list(vec![])]))
                            .await?,
                        "append",
                        Args::new([message.clone()]),
                    )
                    .await?;
            }
        }
        if !world.is_true(&gone).await? {
            return Ok(NewDict::default().done());
        }
        let replacements = NewDict::default().done();
        let mut row = Val::None;
        let mut pending = Val::None;
        let mut index = Val::None;
        let mut heldrowrewrittenerror = Val::None;
        let mut each_7 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.coverage:_id_chunks",
                Args::new([call(world, "builtins:sorted", Args::new([gone.clone()])).await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let chunk = thing_8;
            let mut each_9 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_11 = String::new();
shown_11.push_str("SELECT * FROM messages WHERE session_id = ? AND active = 1 AND ");
shown_11 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.coverage:MESSAGE_UID").await?, ' ', "").await?;
shown_11.push_str(" IN (");
shown_11 += &shown(world, &call(world, "persistence.sqlite.conversation._store.coverage:_placeholders", Args::new([chunk.clone()])).await?, ' ', "").await?;
shown_11.push_str(") ORDER BY id");
Val::from(shown_11) }, Val::tuple({ let mut all_12 = Vec::new();
all_12.push(session_id.clone());
all_12.extend(world.items(&chunk).await?);
all_12 })])).await?, "fetchall", Args::default()).await?).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                row = thing_10;
                if contains(world, &alive, &item(world, &row, &text("id")).await?).await? {
                    continue;
                }
                pending = item(
                    world,
                    &gone,
                    &item(
                        world,
                        &row,
                        &world
                            .look_up("persistence.sqlite.conversation._store.coverage:MESSAGE_UID")
                            .await?,
                    )
                    .await?,
                )
                .await?;
                let mut each_13 = Each::of(
                    world,
                    &call(world, "builtins:enumerate", Args::new([pending.clone()])).await?,
                )
                .await?;
                let is_ended_20 = 'whole_17: {
                    while let Some(thing_14) = each_13.next(world).await? {
                        let [part_15, part_16] = unpack(world, &thing_14).await?;
                        index = part_15;
                        message = part_16;
                        if world.is_true(&call(world, "persistence.sqlite.conversation._store.coverage:_same_payload", Args::new([row.clone(), message.clone()])).await?).await? && world.is_true(&call(world, "persistence.sqlite.conversation._store.coverage:_same_version", Args::new([holder.clone(), row.clone(), message.clone()])).await?).await? {
let new_18 = item(world, &row, &text("id")).await?;
put_item(world, &replacements, &item(world, &world.call(&pending, "pop", Args::new([index.clone()])).await?, &text("_row_id")).await?, new_18).await?;
break 'whole_17 false;
}
                    }
                    true
                };
                if is_ended_20 {
                    heldrowrewrittenerror = world
                        .look_up("persistence.sqlite._state.errors:HeldRowRewrittenError")
                        .await?;
                    return Err(raised(
                        world,
                        &world
                            .call(
                                &heldrowrewrittenerror,
                                "__call__",
                                Args::new([{
                                    let mut shown_19 = String::new();
                                    shown_19.push_str("a held message of session ");
                                    shown_19 += &shown(world, &session_id, ' ', "").await?;
                                    shown_19.push_str(
                                        " was replaced by a newer write before the commit",
                                    );
                                    Val::from(shown_19)
                                }]),
                            )
                            .await?,
                    )
                    .await);
                }
            }
        }
        Ok(replacements.clone())
    })
}

/// `persistence.sqlite.conversation._store.coverage:_same_version`
fn same_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let row = locals.take("row");
        let held = locals.take("held");
        let replay_sidecars = world
            .look_up("persistence.sqlite.conversation._store.transcript_repair:REPLAY_SIDECARS")
            .await?;
        let serialized = call(
            world,
            "persistence.sqlite.conversation._store.coverage:_serialized_message_row",
            Args::new([
                holder.clone(),
                item(world, &row, &text("session_id")).await?,
                held.clone(),
                call(
                    world,
                    "builtins:float",
                    Args::new([{
                        let first_1 = item(world, &row, &text("timestamp")).await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            Val::Int(0)
                        }
                    }]),
                )
                .await?,
            ]),
        )
        .await?;
        Ok({
            let first_14 = Val::Bool(
                equal(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.coverage:message_uid_or_none",
                        Args::new([held.clone()]),
                    )
                    .await?,
                    &item(
                        world,
                        &row,
                        &world
                            .look_up("persistence.sqlite.conversation._store.coverage:MESSAGE_UID")
                            .await?,
                    )
                    .await?,
                )
                .await?,
            );
            if world.is_true(&first_14).await? {
                {
                    let first_11 = Val::Bool(
                        equal(
                            world,
                            &{
                                let first_12 = item(world, &row, &text("tool_name")).await?;
                                if world.is_true(&first_12).await? {
                                    first_12
                                } else {
                                    Val::None
                                }
                            },
                            &{
                                let first_13 = world
                                    .call(&held, "get", Args::new([text("tool_name")]))
                                    .await?;
                                if world.is_true(&first_13).await? {
                                    first_13
                                } else {
                                    Val::None
                                }
                            },
                        )
                        .await?,
                    );
                    if world.is_true(&first_11).await? {
                        {
                            let first_8 = Val::Bool(
                                equal(
                                    world,
                                    &{
                                        let first_9 =
                                            item(world, &row, &text("display_kind")).await?;
                                        if world.is_true(&first_9).await? {
                                            first_9
                                        } else {
                                            Val::None
                                        }
                                    },
                                    &{
                                        let first_10 = world
                                            .call(&held, "get", Args::new([text("display_kind")]))
                                            .await?;
                                        if world.is_true(&first_10).await? {
                                            first_10
                                        } else {
                                            Val::None
                                        }
                                    },
                                )
                                .await?,
                            );
                            if world.is_true(&first_8).await? {
                                {
                                    let first_7 = Val::Bool(equal(world, &call(world, "persistence.sqlite.conversation._store.coverage:_decode_display_metadata", Args::new([item(world, &serialized, &text("display_metadata")).await?])).await?, &call(world, "persistence.sqlite.conversation._store.coverage:_decode_display_metadata", Args::new([item(world, &row, &text("display_metadata")).await?])).await?).await?);
                                    if world.is_true(&first_7).await? {
                                        Val::Bool({
                                            let mut found_2 = true;
                                            let mut each_4 = Each::of(
                                                world,
                                                &Val::tuple({
                                                    let mut all_6 = Vec::new();
                                                    all_6.push(text("api_content"));
                                                    all_6.extend(
                                                        world.items(&replay_sidecars).await?,
                                                    );
                                                    all_6
                                                }),
                                            )
                                            .await?;
                                            'search_3: while let Some(thing_5) =
                                                each_4.next(world).await?
                                            {
                                                let col = thing_5;
                                                if !(equal(
                                                    world,
                                                    &item(world, &serialized, &col).await?,
                                                    &item(world, &row, &col).await?,
                                                )
                                                .await?)
                                                {
                                                    found_2 = false;
                                                    break 'search_3;
                                                }
                                            }
                                            found_2
                                        })
                                    } else {
                                        first_7
                                    }
                                }
                            } else {
                                first_8
                            }
                        }
                    } else {
                        first_11
                    }
                }
            } else {
                first_14
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.coverage:_carried_tail_slots`
fn carried_tail_slots(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let carried = locals.take("carried");
        let compacted_count = locals.take("compacted_count");
        let tail_count = locals.take("tail_count");
        if ordered(world, &tail_count, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Ok(Val::Int(0));
        }
        call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world.call(&carried, "values", Args::default()).await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let index = thing_3;
                    if !(ordered(
                        world,
                        &index,
                        &op(
                            world,
                            Op::Sub,
                            &compacted_count,
                            &call(world, "builtins:int", Args::new([tail_count.clone()])).await?,
                        )
                        .await?,
                        std::cmp::Ordering::is_ge,
                    )
                    .await?)
                    {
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

/// `persistence.sqlite.conversation._store.coverage:_resolve_carried_row_ids`
fn resolve_carried_row_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let carried_messages = locals.take("carried_messages");
        let replacements = locals.take("replacements");
        let by_uid = NewDict::default().done();
        let mut uid = Val::None;
        let mut each_1 = Each::of(world, &replacements).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let msg = thing_2;
            if world
                .is_true(&{
                    uid = call(
                        world,
                        "persistence.sqlite.conversation._store.coverage:message_uid_or_none",
                        Args::new([msg.clone()]),
                    )
                    .await?;
                    uid.clone()
                })
                .await?
            {
                world
                    .call(
                        &world
                            .call(
                                &by_uid,
                                "setdefault",
                                Args::new([uid.clone(), list(vec![])]),
                            )
                            .await?,
                        "append",
                        Args::new([msg.clone()]),
                    )
                    .await?;
            }
        }
        let named = NewDict::default().done();
        let resolved = list(vec![]);
        let mut legacy = Val::None;
        let mut each_3 = Each::of(world, &carried_messages).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let held = thing_4;
            uid = call(
                world,
                "persistence.sqlite.conversation._store.coverage:message_uid_or_none",
                Args::new([held.clone()]),
            )
            .await?;
            if !world.is_true(&uid).await? {
                if !{
                    legacy = call(
                        world,
                        "persistence.sqlite.conversation._store.coverage:_legacy_coverage_id",
                        Args::new([conn.clone(), session_id.clone(), held.clone()]),
                    )
                    .await?;
                    legacy.clone()
                }
                .is_none()
                {
                    world
                        .call(&resolved, "append", Args::new([legacy.clone()]))
                        .await?;
                }
                continue;
            }
            let candidates = world
                .call(&by_uid, "get", Args::new([uid.clone(), list(vec![])]))
                .await?;
            let rid = world
                .call(&held, "get", Args::new([text("_row_id")]))
                .await?;
            let mut full = {
                let mut found_5 = None;
                let mut each_7 = Each::of(world, &candidates).await?;
                'search_6: while let Some(thing_8) = each_7.next(world).await? {
                    let m = thing_8;
                    if !(!rid.is_none()
                        && (equal(
                            world,
                            &world.call(&m, "get", Args::new([text("_row_id")])).await?,
                            &rid,
                        )
                        .await?))
                    {
                        continue;
                    }
                    found_5 = Some(m.clone());
                    break 'search_6;
                }
                match found_5 {
                    Some(found_5) => found_5,
                    None => Val::None,
                }
            };
            if full.is_none()
                && (equal(
                    world,
                    &call(world, "builtins:len", Args::new([candidates.clone()])).await?,
                    &Val::Int(1),
                )
                .await?)
            {
                full = item(world, &candidates, &Val::Int(0)).await?;
            }
            world
                .call(
                    &world
                        .call(&named, "setdefault", Args::new([uid.clone(), list(vec![])]))
                        .await?,
                    "append",
                    Args::new([Val::tuple([rid.clone(), {
                        let first_9 = full.clone();
                        if world.is_true(&first_9).await? {
                            first_9
                        } else {
                            held.clone()
                        }
                    }])]),
                )
                .await?;
        }
        let mut row = Val::None;
        let mut each_10 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.coverage:_id_chunks",
                Args::new([call(world, "builtins:sorted", Args::new([named.clone()])).await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_11) = each_10.next(world).await? {
            let chunk = thing_11;
            let rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_12 = String::new();
shown_12.push_str("SELECT * FROM messages WHERE session_id = ? AND active = 1 AND message_uid IN (");
shown_12 += &shown(world, &call(world, "persistence.sqlite.conversation._store.coverage:_placeholders", Args::new([chunk.clone()])).await?, ' ', "").await?;
shown_12.push_str(")");
Val::from(shown_12) }, Val::tuple({ let mut all_13 = Vec::new();
all_13.push(session_id.clone());
all_13.extend(world.items(&chunk).await?);
all_13 })])).await?, "fetchall", Args::default()).await?;
            let counts = call(world, "persistence.sqlite.conversation._store.coverage:Counter", Args::new([list({ let mut all_14 = Vec::new();
let mut each_15 = Each::of(world, &rows).await?;
while let Some(thing_16) = each_15.next(world).await? {
let row_2 = thing_16;
all_14.push(item(world, &row_2, &world.look_up("persistence.sqlite.conversation._store.coverage:MESSAGE_UID").await?).await?);
}
all_14 })])).await?;
            let mut each_17 = Each::of(world, &rows).await?;
            while let Some(thing_18) = each_17.next(world).await? {
                row = thing_18;
                uid = item(
                    world,
                    &row,
                    &world
                        .look_up("persistence.sqlite.conversation._store.coverage:MESSAGE_UID")
                        .await?,
                )
                .await?;
                if {
                    let mut found_19 = false;
                    let mut each_21 = Each::of(world, &item(world, &named, &uid).await?).await?;
                    'search_20: while let Some(thing_22) = each_21.next(world).await? {
                        let [part_23, part_24] = unpack(world, &thing_22).await?;
                        let rid_2 = part_23;
                        let msg_2 = part_24;
                        if ((equal(world, &item(world, &counts, &uid).await?, &Val::Int(1)).await?) || (equal(world, &rid_2, &item(world, &row, &text("id")).await?).await?)) && world.is_true(&call(world, "persistence.sqlite.conversation._store.coverage:_same_payload", Args::new([row.clone(), msg_2.clone()])).await?).await? && world.is_true(&call(world, "persistence.sqlite.conversation._store.coverage:_same_version", Args::new([holder.clone(), row.clone(), msg_2.clone()])).await?).await? {
found_19 = true;
break 'search_20;
}
                    }
                    found_19
                } {
                    world
                        .call(
                            &resolved,
                            "append",
                            Args::new([call(
                                world,
                                "builtins:int",
                                Args::new([item(world, &row, &text("id")).await?]),
                            )
                            .await?]),
                        )
                        .await?;
                }
            }
        }
        Ok(resolved.clone())
    })
}

/// `persistence.sqlite.conversation._store.coverage:_legacy_coverage_id`
fn legacy_coverage_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let held = locals.take("held");
        let sql = text("SELECT * FROM messages WHERE session_id = ? AND active = 1 AND ");
        let mut rows = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([
                    text("id"),
                    world
                        .call(&held, "get", Args::new([text("_row_id")]))
                        .await?,
                ]),
                Val::tuple([
                    text("timestamp"),
                    world
                        .call(&held, "get", Args::new([text("timestamp")]))
                        .await?,
                ]),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let field = part_3;
            let value = part_4;
            if !value.is_none() {
                rows = world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    op(
                                        world,
                                        Op::Add,
                                        &op(world, Op::Add, &sql, &field).await?,
                                        &text(" = ? LIMIT 2"),
                                    )
                                    .await?,
                                    Val::tuple([session_id.clone(), value.clone()]),
                                ]),
                            )
                            .await?,
                        "fetchall",
                        Args::default(),
                    )
                    .await?;
                if (equal(
                    world,
                    &call(world, "builtins:len", Args::new([rows.clone()])).await?,
                    &Val::Int(1),
                )
                .await?)
                    && world
                        .is_true(
                            &call(
                                world,
                                "persistence.sqlite.conversation._store.coverage:_same_payload",
                                Args::new([item(world, &rows, &Val::Int(0)).await?, held.clone()]),
                            )
                            .await?,
                        )
                        .await?
                {
                    return call(
                        world,
                        "builtins:int",
                        Args::new([item(
                            world,
                            &item(world, &rows, &Val::Int(0)).await?,
                            &text("id"),
                        )
                        .await?]),
                    )
                    .await;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.coverage:_same_payload`
fn same_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let message = locals.take("message");
        Ok(Val::Bool(
            equal(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.coverage:_row_identity",
                    Args::new([
                        item(world, &row, &text("role")).await?,
                        call(
                            world,
                            "persistence.sqlite.conversation._store.coverage:_decode_content",
                            Args::new([item(world, &row, &text("content")).await?]),
                        )
                        .await?,
                        item(world, &row, &text("tool_call_id")).await?,
                        call(
                            world,
                            "persistence.sqlite.conversation._store.coverage:_parse_tool_calls",
                            Args::new([item(world, &row, &text("tool_calls")).await?]),
                        )
                        .await?,
                    ]),
                )
                .await?,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.coverage:_row_identity",
                    Args::new([
                        world
                            .call(&message, "get", Args::new([text("role"), text("unknown")]))
                            .await?,
                        world
                            .call(&message, "get", Args::new([text("content")]))
                            .await?,
                        world
                            .call(&message, "get", Args::new([text("tool_call_id")]))
                            .await?,
                        call(
                            world,
                            "persistence.sqlite.conversation._store.coverage:_parse_tool_calls",
                            Args::new([world
                                .call(&message, "get", Args::new([text("tool_calls")]))
                                .await?]),
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite.conversation._store.coverage:_matching_active_ids`
fn matching_active_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let message = locals.take("message");
        let content = world
            .call(&message, "get", Args::new([text("content")]))
            .await?;
        if !(world
            .is_instance(&content, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let stored = call(
            world,
            "persistence.sqlite.conversation._store.coverage:_encode_content",
            Args::new([call(
                world,
                "persistence.sqlite.conversation._store.coverage:_loaded_view_content",
                Args::new([
                    world
                        .call(&message, "get", Args::new([text("role"), text("unknown")]))
                        .await?,
                    content.clone(),
                ]),
            )
            .await?]),
        )
        .await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT id FROM messages WHERE session_id = ? AND active = 1 AND role = ? AND content = ?"), Val::tuple([session_id.clone(), world.call(&message, "get", Args::new([text("role")])).await?, stored.clone()])])).await?, "fetchall", Args::default()).await?).await?;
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
        }))
    })
}

/// `persistence.sqlite.conversation._store.coverage:_matching_retired_ids`
fn matching_retired_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let retired = locals.take("retired");
        let watermark = locals.take("watermark");
        let role = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = world
                    .call(&retired, "get", Args::new([text("role")]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let bound = Val::Bool(!watermark.is_none());
        let rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("SELECT id, content, tool_call_id, tool_calls FROM messages WHERE session_id = ? AND active = 1 AND role = ?");
shown_2 += &shown(world, &if world.is_true(&bound).await? { text(" AND id <= ?") } else { text("") }, ' ', "").await?;
shown_2.push_str(" ORDER BY id");
Val::from(shown_2) }, Val::tuple({ let mut all_3 = Vec::new();
all_3.push(session_id.clone());
all_3.push(role.clone());
all_3.extend(world.items(&if world.is_true(&bound).await? { Val::tuple([call(world, "builtins:int", Args::new([watermark.clone()])).await?]) } else { Val::tuple([]) }).await?);
all_3 })])).await?, "fetchall", Args::default()).await?;
        let want_calls = call(
            world,
            "builtins:list",
            Args::new([{
                let first_4 = world
                    .call(&retired, "get", Args::new([text("tool_call_ids")]))
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    Val::tuple([])
                }
            }]),
        )
        .await?;
        let matches = list(vec![]);
        let mut each_5 = Each::of(world, &rows).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let row = thing_6;
            let content = call(
                world,
                "persistence.sqlite.conversation._store.coverage:_loaded_view_content",
                Args::new([
                    role.clone(),
                    call(
                        world,
                        "persistence.sqlite.conversation._store.coverage:_decode_content",
                        Args::new([item(world, &row, &text("content")).await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
            if !equal(
                world,
                &{
                    let first_7 = content.clone();
                    if world.is_true(&first_7).await? {
                        first_7
                    } else {
                        Val::None
                    }
                },
                &{
                    let first_8 = world
                        .call(&retired, "get", Args::new([text("content")]))
                        .await?;
                    if world.is_true(&first_8).await? {
                        first_8
                    } else {
                        Val::None
                    }
                },
            )
            .await?
            {
                continue;
            }
            if !equal(
                world,
                &{
                    let first_9 = item(world, &row, &text("tool_call_id")).await?;
                    if world.is_true(&first_9).await? {
                        first_9
                    } else {
                        Val::None
                    }
                },
                &{
                    let first_10 = world
                        .call(&retired, "get", Args::new([text("tool_call_id")]))
                        .await?;
                    if world.is_true(&first_10).await? {
                        first_10
                    } else {
                        Val::None
                    }
                },
            )
            .await?
            {
                continue;
            }
            let calls = {
                let first_11 = call(
                    world,
                    "persistence.sqlite.conversation._store.coverage:_parse_tool_calls",
                    Args::new([item(world, &row, &text("tool_calls")).await?]),
                )
                .await?;
                if world.is_true(&first_11).await? {
                    first_11
                } else {
                    list(vec![])
                }
            };
            let ids = if world
                .is_instance(&calls, &world.name("builtins:list")?)
                .await?
            {
                list({
                    let mut all_12 = Vec::new();
                    let mut each_13 = Each::of(world, &calls).await?;
                    while let Some(thing_14) = each_13.next(world).await? {
                        let call_ = thing_14;
                        if !(world
                            .is_instance(&call_, &world.name("builtins:dict")?)
                            .await?)
                        {
                            continue;
                        }
                        all_12.push(world.call(&call_, "get", Args::new([text("id")])).await?);
                    }
                    all_12
                })
            } else {
                list(vec![])
            };
            if !equal(world, &ids, &want_calls).await? {
                continue;
            }
            world
                .call(
                    &matches,
                    "append",
                    Args::new([call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &row, &text("id")).await?]),
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(matches.clone())
    })
}

/// `persistence.sqlite.conversation._store.coverage:_merged_user_run`
fn merged_user_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let message = locals.take("message");
        let watermark = locals.take("watermark");
        let merged_durable_rows = world
            .look_up("session_rules.turns:MERGED_DURABLE_ROWS")
            .await?;
        let own_row = world.look_up("session_rules.turns:OWN_ROW").await?;
        let retired_durable_rows = world
            .look_up("session_rules.turns:RETIRED_DURABLE_ROWS")
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&message, "get", Args::new([text("content")]))
                    .await?,
                world
                    .call(&message, "get", Args::new([merged_durable_rows.clone()]))
                    .await?,
            ]),
        )
        .await?;
        let mut content = part_1;
        let width = part_2;
        if (!equal(
            world,
            &world
                .call(&message, "get", Args::new([text("role")]))
                .await?,
            &text("user"),
        )
        .await?)
            || !(world
                .is_instance(&content, &world.name("builtins:str")?)
                .await?)
            || (!is_same(
                &call(world, "builtins:type", Args::new([width.clone()])).await?,
                &world.name("builtins:int")?,
            ))
            || (ordered(world, &width, &Val::Int(2), std::cmp::Ordering::is_lt).await?)
        {
            return Ok(list(vec![]));
        }
        let strip_leading_message_timestamps = world
            .look_up(
                "persistence.sqlite.conversation._store.rules:strip_leading_message_timestamps",
            )
            .await?;
        let [part_3, part_4] = unpack(
            world,
            &world
                .call(
                    &strip_leading_message_timestamps,
                    "__call__",
                    Args::new([content.clone()]),
                )
                .await?,
        )
        .await?;
        content = part_3;
        let _unused = part_4;
        let bound = Val::Bool(!watermark.is_none());
        let mut rows = list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_8 = String::new();
shown_8.push_str("SELECT id, role, content FROM messages WHERE session_id = ? AND active = 1");
shown_8 += &shown(world, &if world.is_true(&bound).await? { text(" AND id <= ?") } else { text("") }, ' ', "").await?;
shown_8.push_str(" ORDER BY id");
Val::from(shown_8) }, Val::tuple({ let mut all_9 = Vec::new();
all_9.push(session_id.clone());
all_9.extend(world.items(&if world.is_true(&bound).await? { Val::tuple([call(world, "builtins:int", Args::new([watermark.clone()])).await?]) } else { Val::tuple([]) }).await?);
all_9 })])).await?, "fetchall", Args::default()).await?).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let row = thing_7;
                all_5.push(Val::tuple([
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &row, &text("id")).await?]),
                    )
                    .await?,
                    item(world, &row, &text("role")).await?,
                    call(
                        world,
                        "persistence.sqlite.conversation._store.coverage:_loaded_view_content",
                        Args::new([
                            item(world, &row, &text("role")).await?,
                            call(
                                world,
                                "persistence.sqlite.conversation._store.coverage:_decode_content",
                                Args::new([item(world, &row, &text("content")).await?]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                ]));
            }
            all_5
        });
        let retired_ids = call(world, "builtins:set", Args::default()).await?;
        let mut each_10 = Each::of(world, &{
            let first_12 = world
                .call(&message, "get", Args::new([retired_durable_rows.clone()]))
                .await?;
            if world.is_true(&first_12).await? {
                first_12
            } else {
                Val::tuple([])
            }
        })
        .await?;
        while let Some(thing_11) = each_10.next(world).await? {
            let retired = thing_11;
            if world
                .is_true(
                    &world
                        .call(&retired, "get", Args::new([own_row.clone()]))
                        .await?,
                )
                .await?
            {
                continue;
            }
            let matches = call(
                world,
                "persistence.sqlite.conversation._store.coverage:_matching_retired_ids",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    retired.clone(),
                    watermark.clone(),
                ]),
            )
            .await?;
            if !equal(
                world,
                &call(world, "builtins:len", Args::new([matches.clone()])).await?,
                &Val::Int(1),
            )
            .await?
            {
                return Ok(Val::None);
            }
            world
                .call(&retired_ids, "update", Args::new([matches.clone()]))
                .await?;
        }
        rows = list({
            let mut all_13 = Vec::new();
            let mut each_14 = Each::of(world, &rows).await?;
            while let Some(thing_15) = each_14.next(world).await? {
                let row = thing_15;
                if !(!contains(world, &retired_ids, &item(world, &row, &Val::Int(0)).await?)
                    .await?)
                {
                    continue;
                }
                all_13.push(row.clone());
            }
            all_13
        });
        let runs = list(vec![]);
        let mut end = Val::None;
        let mut _row_id = Val::None;
        let mut role = Val::None;
        let mut part = Val::None;
        let mut each_16 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([call(world, "builtins:len", Args::new([rows.clone()])).await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_17) = each_16.next(world).await? {
            let start = thing_17;
            let mut merged = text("");
            let mut each_18 = Each::of(
                world,
                &call(
                    world,
                    "builtins:range",
                    Args::new([
                        start.clone(),
                        call(world, "builtins:len", Args::new([rows.clone()])).await?,
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_19) = each_18.next(world).await? {
                end = thing_19;
                let [part_20, part_21, part_22] =
                    unpack(world, &item(world, &rows, &end).await?).await?;
                _row_id = part_20;
                role = part_21;
                part = part_22;
                if (!equal(world, &role, &text("user")).await?)
                    || !(world
                        .is_instance(&part, &world.name("builtins:str")?)
                        .await?)
                {
                    break;
                }
                merged = if world.is_true(&merged).await? && world.is_true(&part).await? {
                    {
                        let mut shown_23 = String::new();
                        shown_23 += &shown(world, &merged, ' ', "").await?;
                        shown_23.push_str("\n\n");
                        shown_23 += &shown(world, &part, ' ', "").await?;
                        Val::from(shown_23)
                    }
                } else {
                    {
                        let first_24 = merged.clone();
                        if world.is_true(&first_24).await? {
                            first_24
                        } else {
                            part.clone()
                        }
                    }
                };
                if !(world
                    .is_true(
                        &world
                            .call(&content, "startswith", Args::new([merged.clone()]))
                            .await?,
                    )
                    .await?)
                {
                    break;
                }
                if equal(
                    world,
                    &op(
                        world,
                        Op::Add,
                        &op(world, Op::Sub, &end, &start).await?,
                        &Val::Int(1),
                    )
                    .await?,
                    &width,
                )
                .await?
                {
                    if equal(world, &merged, &content).await? {
                        world
                            .call(
                                &runs,
                                "append",
                                Args::new([list({
                                    let mut all_25 = Vec::new();
                                    let mut each_26 = Each::of(
                                        world,
                                        &call(
                                            world,
                                            "builtins:range",
                                            Args::new([
                                                start.clone(),
                                                op(world, Op::Add, &end, &Val::Int(1)).await?,
                                            ]),
                                        )
                                        .await?,
                                    )
                                    .await?;
                                    while let Some(thing_27) = each_26.next(world).await? {
                                        let i = thing_27;
                                        all_25.push(
                                            item(
                                                world,
                                                &item(world, &rows, &i).await?,
                                                &Val::Int(0),
                                            )
                                            .await?,
                                        );
                                    }
                                    all_25
                                })]),
                            )
                            .await?;
                    }
                    break;
                }
            }
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([runs.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Ok(Val::None);
        }
        Ok(if world.is_true(&runs).await? {
            item(world, &runs, &Val::Int(0)).await?
        } else {
            list(vec![])
        })
    })
}

/// `persistence.sqlite.conversation._store.coverage:_proved_coverage`
fn proved_coverage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let covered_ids = locals.take("covered_ids");
        let unresolved_held = locals.take("unresolved_held");
        let watermark = locals.take("watermark");
        if covered_ids.is_none() {
            return Ok(Val::None);
        }
        let db_persisted_marker = world
            .look_up("session_rules.turns:_DB_PERSISTED_MARKER")
            .await?;
        let absorbed_row_ids = world
            .look_up("persistence.sqlite.conversation._store.rules:ABSORBED_ROW_IDS")
            .await?;
        let merged_durable_rows = world
            .look_up("session_rules.turns:MERGED_DURABLE_ROWS")
            .await?;
        let own_row = world.look_up("session_rules.turns:OWN_ROW").await?;
        let retired_durable_rows = world
            .look_up("session_rules.turns:RETIRED_DURABLE_ROWS")
            .await?;
        let retired_row = world.look_up("session_rules.turns:RETIRED_ROW").await?;
        let proved = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &covered_ids).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row_id = thing_3;
                if !(world
                    .is_instance(&row_id, &world.name("builtins:int")?)
                    .await?
                    && (ordered(world, &row_id, &Val::Int(0), std::cmp::Ordering::is_gt).await?))
                {
                    continue;
                }
                all_1.push(call(world, "builtins:int", Args::new([row_id.clone()])).await?);
            }
            all_1
        });
        let merged_away = call(world, "builtins:set", Args::default()).await?;
        let mut matches = Val::None;
        let mut each_4 = Each::of(world, &{
            let first_6 = unresolved_held.clone();
            if world.is_true(&first_6).await? {
                first_6
            } else {
                Val::tuple([])
            }
        })
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let message = thing_5;
            if !(world
                .is_instance(&message, &world.name("builtins:dict")?)
                .await?)
            {
                continue;
            }
            if world
                .is_true(
                    &world
                        .call(&message, "get", Args::new([retired_row.clone()]))
                        .await?,
                )
                .await?
            {
                matches = call(
                    world,
                    "persistence.sqlite.conversation._store.coverage:_matching_retired_ids",
                    Args::new([
                        holder.clone(),
                        conn.clone(),
                        session_id.clone(),
                        message.clone(),
                        watermark.clone(),
                    ]),
                )
                .await?;
                if !equal(
                    world,
                    &call(world, "builtins:len", Args::new([matches.clone()])).await?,
                    &Val::Int(1),
                )
                .await?
                {
                    return Ok(Val::None);
                }
                world
                    .call(&proved, "extend", Args::new([matches.clone()]))
                    .await?;
                if !(world
                    .is_true(
                        &world
                            .call(&message, "get", Args::new([own_row.clone()]))
                            .await?,
                    )
                    .await?)
                {
                    world
                        .call(&merged_away, "update", Args::new([matches.clone()]))
                        .await?;
                }
                continue;
            }
            if {
                let mut found_7 = false;
                let mut each_9 = Each::of(world, &{
                    let first_11 = world
                        .call(&message, "get", Args::new([retired_durable_rows.clone()]))
                        .await?;
                    if world.is_true(&first_11).await? {
                        first_11
                    } else {
                        Val::tuple([])
                    }
                })
                .await?;
                'search_8: while let Some(thing_10) = each_9.next(world).await? {
                    let row = thing_10;
                    if world
                        .is_instance(&row, &world.name("builtins:dict")?)
                        .await?
                        && world
                            .is_true(
                                &world
                                    .call(&row, "get", Args::new([own_row.clone()]))
                                    .await?,
                            )
                            .await?
                    {
                        found_7 = true;
                        break 'search_8;
                    }
                }
                found_7
            } {
                continue;
            }
            let run = call(
                world,
                "persistence.sqlite.conversation._store.coverage:_merged_user_run",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    message.clone(),
                    watermark.clone(),
                ]),
            )
            .await?;
            if run.is_none()
                || (world
                    .is_true(
                        &world
                            .call(&message, "get", Args::new([merged_durable_rows.clone()]))
                            .await?,
                    )
                    .await?
                    && !world.is_true(&run).await?)
            {
                return Ok(Val::None);
            }
            matches = if world.is_true(&run).await? {
                list(vec![])
            } else {
                call(
                    world,
                    "persistence.sqlite.conversation._store.coverage:_matching_active_ids",
                    Args::new([
                        holder.clone(),
                        conn.clone(),
                        session_id.clone(),
                        message.clone(),
                    ]),
                )
                .await?
            };
            if (ordered(
                world,
                &call(world, "builtins:len", Args::new([matches.clone()])).await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?)
                || (world
                    .is_true(
                        &world
                            .call(&message, "get", Args::new([db_persisted_marker.clone()]))
                            .await?,
                    )
                    .await?
                    && (!equal(
                        world,
                        &call(world, "builtins:len", Args::new([matches.clone()])).await?,
                        &Val::Int(1),
                    )
                    .await?)
                    && !world.is_true(&run).await?)
            {
                return Ok(Val::None);
            }
            world
                .call(
                    &proved,
                    "extend",
                    Args::new([{
                        let first_12 = matches.clone();
                        if world.is_true(&first_12).await? {
                            first_12
                        } else {
                            run.clone()
                        }
                    }]),
                )
                .await?;
            world
                .call(
                    &merged_away,
                    "update",
                    Args::new([op(
                        world,
                        Op::Sub,
                        &call(
                            world,
                            "builtins:set",
                            Args::new([item(
                                world,
                                &run,
                                &slice(world, Val::Int(1), Val::None, Val::None).await?,
                            )
                            .await?]),
                        )
                        .await?,
                        &call(
                            world,
                            "builtins:set",
                            Args::new([{
                                let first_13 = world
                                    .call(&message, "get", Args::new([absorbed_row_ids.clone()]))
                                    .await?;
                                if world.is_true(&first_13).await? {
                                    first_13
                                } else {
                                    Val::tuple([])
                                }
                            }]),
                        )
                        .await?,
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(Val::tuple([
            call(
                world,
                "builtins:list",
                Args::new([world
                    .call(
                        &world.name("builtins:dict")?,
                        "fromkeys",
                        Args::new([proved.clone()]),
                    )
                    .await?]),
            )
            .await?,
            merged_away.clone(),
        ]))
    })
}

/// `persistence.sqlite.conversation._store.coverage:_uncounted_merged_rows`
fn uncounted_merged_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tail = locals.take("tail");
        let absorbed_row_ids = Shared::of(
            world
                .look_up("persistence.sqlite.conversation._store.rules:ABSORBED_ROW_IDS")
                .await?,
        );
        let merged_durable_rows = Shared::of(
            world
                .look_up("session_rules.turns:MERGED_DURABLE_ROWS")
                .await?,
        );
        let unnamed_durable_rows = Shared::of(
            world
                .look_up("session_rules.turns:UNNAMED_DURABLE_ROWS")
                .await?,
        );
        let behind = world.closure("persistence.sqlite.conversation._store.coverage:_uncounted_merged_rows.<locals>.behind", &[], uncounted_merged_rows_behind, vec![Param { name: "message", kind: "", default: None }], &[("ABSORBED_ROW_IDS", &absorbed_row_ids), ("MERGED_DURABLE_ROWS", &merged_durable_rows), ("UNNAMED_DURABLE_ROWS", &unnamed_durable_rows)]);
        call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &tail).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let message = thing_3;
                    if !(world
                        .is_instance(&message, &world.name("builtins:dict")?)
                        .await?
                        && !(world
                            .is_instance(
                                &world
                                    .call(&message, "get", Args::new([text("_row_id")]))
                                    .await?,
                                &world.name("builtins:int")?,
                            )
                            .await?))
                    {
                        continue;
                    }
                    all_1.push(
                        world
                            .call(&behind, "__call__", Args::new([message.clone()]))
                            .await?,
                    );
                }
                all_1
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.coverage:_uncounted_merged_rows.<locals>.behind`
fn uncounted_merged_rows_behind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let absorbed_row_ids = locals.shared("ABSORBED_ROW_IDS");
        let merged_durable_rows = locals.shared("MERGED_DURABLE_ROWS");
        let unnamed_durable_rows = locals.shared("UNNAMED_DURABLE_ROWS");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&message, "get", Args::new([merged_durable_rows.get()]))
                    .await?,
                world
                    .call(&message, "get", Args::new([unnamed_durable_rows.get()]))
                    .await?,
            ]),
        )
        .await?;
        let merged = part_1;
        let unnamed = part_2;
        let unlisted = if is_same(
            &call(world, "builtins:type", Args::new([merged.clone()])).await?,
            &world.name("builtins:int")?,
        ) {
            op(
                world,
                Op::Sub,
                &op(world, Op::Sub, &merged, &Val::Int(1)).await?,
                &call(
                    world,
                    "builtins:len",
                    Args::new([{
                        let first_3 = world
                            .call(&message, "get", Args::new([absorbed_row_ids.get()]))
                            .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            Val::tuple([])
                        }
                    }]),
                )
                .await?,
            )
            .await?
        } else {
            Val::Int(0)
        };
        op(
            world,
            Op::Add,
            &call(
                world,
                "builtins:max",
                Args::new([Val::Int(0), unlisted.clone()]),
            )
            .await?,
            &if is_same(
                &call(world, "builtins:type", Args::new([unnamed.clone()])).await?,
                &world.name("builtins:int")?,
            ) {
                unnamed.clone()
            } else {
                Val::Int(0)
            },
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.coverage:_tail_originals`
fn tail_originals(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let covered_active = locals.take("covered_active");
        let tail_count = locals.take("tail_count");
        let merged_away = locals.take("merged_away");
        let mut width = call(world, "builtins:int", Args::new([tail_count.clone()])).await?;
        loop {
            let window = item(
                world,
                &covered_active,
                &slice(world, negative(world, &width).await?, Val::None, Val::None).await?,
            )
            .await?;
            let need = op(
                world,
                Op::Add,
                &call(world, "builtins:int", Args::new([tail_count.clone()])).await?,
                &call(
                    world,
                    "builtins:sum",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(world, &window).await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let row_id = thing_3;
                            if !(contains(world, &merged_away, &row_id).await?) {
                                continue;
                            }
                            all_1.push(Val::Int(1));
                        }
                        all_1
                    })]),
                )
                .await?,
            )
            .await?;
            if (ordered(world, &need, &width, std::cmp::Ordering::is_le).await?)
                || (ordered(
                    world,
                    &width,
                    &call(world, "builtins:len", Args::new([covered_active.clone()])).await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?)
            {
                return Ok(window.clone());
            }
            width = need.clone();
        }
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.coverage:_text_of",
        text_of
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:_holds_as_block",
        holds_as_block
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:_images_replaced",
        images_replaced
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:_carried_tail_ids",
        carried_tail_ids
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:_active_named_row_ids",
        active_named_row_ids
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:_index_held_dicts",
        index_held_dicts
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:_claim_stored_copy",
        claim_stored_copy
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:_rewritten_carry",
        rewritten_carry
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:_copy_of_current_row",
        copy_of_current_row
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:_rewrite_explains",
        rewrite_explains
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:_uids_active_outside",
        uids_active_outside
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:refuse_stale_replacements",
        refuse_stale_replacements
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:_same_version",
        same_version
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:_carried_tail_slots",
        carried_tail_slots
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:_resolve_carried_row_ids",
        resolve_carried_row_ids
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:_legacy_coverage_id",
        legacy_coverage_id
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:_same_payload",
        same_payload
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:_matching_active_ids",
        matching_active_ids
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:_matching_retired_ids",
        matching_retired_ids
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:_merged_user_run",
        merged_user_run
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:_proved_coverage",
        proved_coverage
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:_uncounted_merged_rows",
        uncounted_merged_rows
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:_uncounted_merged_rows.<locals>.behind",
        uncounted_merged_rows_behind
    ),
    code!(
        "persistence.sqlite.conversation._store.coverage:_tail_originals",
        tail_originals
    ),
];
