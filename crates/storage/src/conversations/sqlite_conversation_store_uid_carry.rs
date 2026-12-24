//! `persistence.sqlite.conversation._store.uid_carry` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.uid_carry:_carry_uid_timestamps`
fn carry_uid_timestamps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let parent_session_id = locals.take("parent_session_id");
        let messages = locals.take("messages");
        let exclude_ids = locals.take("exclude_ids");
        let mut replacements = locals.take("replacements");
        let mut uid = Val::None;
        let wanted = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &messages).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let msg_2 = thing_3;
                if !(world
                    .is_true(&{
                        uid = call(
                            world,
                            "persistence.sqlite.conversation._store.uid_carry:message_uid_or_none",
                            Args::new([msg_2.clone()]),
                        )
                        .await?;
                        uid.clone()
                    })
                    .await?)
                {
                    continue;
                }
                all_1.push(uid.clone());
            }
            all_1
        })
        .await?;
        replacements = {
            let first_4 = replacements.clone();
            if world.is_true(&first_4).await? {
                first_4
            } else {
                NewDict::default().done()
            }
        };
        let consumed = call(world, "builtins:set", Args::default()).await?;
        let excluded = call(world, "builtins:set", Args::new([exclude_ids.clone()])).await?;
        let donors = NewDict::default().done();
        let mut row = Val::None;
        let mut each_5 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.uid_carry:_id_chunks",
                Args::new([call(world, "builtins:sorted", Args::new([wanted.clone()])).await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let chunk = thing_6;
            let mut each_7 = Each::of(world, &world.call(&conn, "execute", Args::new([{ let mut shown_9 = String::new();
shown_9.push_str("SELECT id, message_uid, timestamp FROM messages WHERE session_id = ? AND active = 1 AND message_uid IN (");
shown_9 += &shown(world, &call(world, "persistence.sqlite.conversation._store.uid_carry:_placeholders", Args::new([chunk.clone()])).await?, ' ', "").await?;
shown_9.push_str(") ORDER BY id");
Val::from(shown_9) }, Val::tuple({ let mut all_10 = Vec::new();
all_10.push(parent_session_id.clone());
all_10.extend(world.items(&chunk).await?);
all_10 })])).await?).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                row = thing_8;
                if !contains(world, &excluded, &item(world, &row, &text("id")).await?).await? {
                    let new_11 = item(world, &row, &text("timestamp")).await?;
                    put_item(
                        world,
                        &world
                            .call(
                                &donors,
                                "setdefault",
                                Args::new([
                                    item(world, &row, &text("message_uid")).await?,
                                    NewDict::default().done(),
                                ]),
                            )
                            .await?,
                        &item(world, &row, &text("id")).await?,
                        new_11,
                    )
                    .await?;
                }
            }
        }
        let mut each_12 = Each::of(world, &call(world, "builtins:sorted", Args::new([messages.clone()]).with("key", world.closure("persistence.sqlite.conversation._store.uid_carry:_carry_uid_timestamps.<locals>.<lambda>", &[], carry_uid_timestamps_lambda, vec![Param { name: "item", kind: "", default: None }], &[]))).await?).await?;
        while let Some(thing_13) = each_12.next(world).await? {
            let msg = thing_13;
            let available = world
                .call(
                    &donors,
                    "get",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation._store.uid_carry:message_uid_or_none",
                        Args::new([msg.clone()]),
                    )
                    .await?]),
                )
                .await?;
            if !world.is_true(&available).await? {
                continue;
            }
            let rid = world
                .call(&msg, "get", Args::new([text("_row_id")]))
                .await?;
            let donor = if !rid.is_none() {
                world
                    .call(&replacements, "get", Args::new([rid.clone(), rid.clone()]))
                    .await?
            } else {
                call(
                    world,
                    "builtins:next",
                    Args::new(
                        [call(world, "builtins:iter", Args::new([available.clone()])).await?],
                    ),
                )
                .await?
            };
            if !contains(world, &available, &donor).await? {
                continue;
            }
            world
                .call(&consumed, "add", Args::new([donor.clone()]))
                .await?;
            let stamp = world
                .call(&available, "pop", Args::new([donor.clone()]))
                .await?;
            if !stamp.is_none()
                && (call(
                    world,
                    "persistence.sqlite.conversation._store.uid_carry:coerce_epoch",
                    Args::new([world
                        .call(&msg, "get", Args::new([text("timestamp")]))
                        .await?])
                    .with("field", text("message timestamp")),
                )
                .await?
                .is_none())
            {
                put_item(world, &msg, &text("timestamp"), stamp.clone()).await?;
            }
        }
        Ok(consumed.clone())
    })
}

/// `persistence.sqlite.conversation._store.uid_carry:_carry_uid_timestamps.<locals>.<lambda>`
fn carry_uid_timestamps_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let item_ = locals.take("item");
        Ok(Val::Bool(
            world
                .call(&item_, "get", Args::new([text("_row_id")]))
                .await?
                .is_none(),
        ))
    })
}

/// `persistence.sqlite.conversation._store.uid_carry:recover_legacy_carry_uids`
fn recover_legacy_carry_uids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let messages = locals.take("messages");
        let watermark = locals.take("watermark");
        let same_payload = world
            .look_up("persistence.sqlite.conversation._store.coverage:_same_payload")
            .await?;
        let same_version = world
            .look_up("persistence.sqlite.conversation._store.coverage:_same_version")
            .await?;
        let mut uid = Val::None;
        let seen = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &messages).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let msg_2 = thing_3;
                if !(world
                    .is_true(&{
                        uid = call(
                            world,
                            "persistence.sqlite.conversation._store.uid_carry:message_uid_or_none",
                            Args::new([msg_2.clone()]),
                        )
                        .await?;
                        uid.clone()
                    })
                    .await?)
                {
                    continue;
                }
                all_1.push(uid.clone());
            }
            all_1
        })
        .await?;
        let mut each_4 = Each::of(world, &messages).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let msg = thing_5;
            let rid = world
                .call(&msg, "get", Args::new([text("_row_id")]))
                .await?;
            if (!is_same(
                &call(world, "builtins:type", Args::new([rid.clone()])).await?,
                &world.name("builtins:int")?,
            )) || world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.uid_carry:message_uid_or_none",
                        Args::new([msg.clone()]),
                    )
                    .await?,
                )
                .await?
                || world
                    .is_true(
                        &world
                            .call(&msg, "get", Args::new([text("_compressed_summary")]))
                            .await?,
                    )
                    .await?
            {
                continue;
            }
            if !watermark.is_none()
                && (ordered(world, &rid, &watermark, std::cmp::Ordering::is_gt).await?)
            {
                continue;
            }
            let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM messages WHERE session_id = ? AND active = 1 AND id = ?"), Val::tuple([session_id.clone(), rid.clone()])])).await?, "fetchone", Args::default()).await?;
            if world.is_true(&row).await?
                && world
                    .is_true(&{
                        uid = item(world, &row, &text("message_uid")).await?;
                        uid.clone()
                    })
                    .await?
                && (!contains(world, &seen, &uid).await?)
                && world
                    .is_true(
                        &world
                            .call(
                                &same_payload,
                                "__call__",
                                Args::new([row.clone(), msg.clone()]),
                            )
                            .await?,
                    )
                    .await?
            {
                if world
                    .is_true(
                        &world
                            .call(
                                &same_version,
                                "__call__",
                                Args::new([
                                    holder.clone(),
                                    row.clone(),
                                    call(
                                        world,
                                        "builtins:dict",
                                        Args::new([msg.clone()]).with("message_uid", uid.clone()),
                                    )
                                    .await?,
                                ]),
                            )
                            .await?,
                    )
                    .await?
                {
                    put_item(world, &msg, &text("message_uid"), uid.clone()).await?;
                    world.call(&seen, "add", Args::new([uid.clone()])).await?;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.uid_carry:legacy_display_copies`
fn legacy_display_copies(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let messages = locals.take("messages");
        let watermark = locals.take("watermark");
        let covered = locals.take("covered");
        let serialized_message_row = world
            .look_up("persistence.sqlite.conversation._store.messages:_serialized_message_row")
            .await?;
        let targets = call(
            world,
            "persistence.sqlite.conversation._store.uid_carry:snapshot_display_links",
            Args::new([conn.clone(), sid.clone()]),
        )
        .await?;
        let links = list(vec![]);
        let claimed = call(world, "builtins:set", Args::default()).await?;
        let mut uid = Val::None;
        let mut siblings = Val::None;
        let mut origins = Val::None;
        let mut earlier = Val::None;
        let mut active = Val::None;
        let mut each_1 = Each::of(world, &messages).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let msg = thing_2;
            if world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.uid_carry:message_uid_or_none",
                        Args::new([msg.clone()]),
                    )
                    .await?,
                )
                .await?
                || (!world
                    .call(&msg, "get", Args::new([text("_row_id")]))
                    .await?
                    .is_none())
                || world
                    .is_true(
                        &world
                            .call(&msg, "get", Args::new([text("_compressed_summary")]))
                            .await?,
                    )
                    .await?
            {
                continue;
            }
            let stamp = call(
                world,
                "persistence.sqlite.conversation._store.uid_carry:coerce_epoch",
                Args::new([world
                    .call(&msg, "get", Args::new([text("timestamp")]))
                    .await?])
                .with("field", text("message timestamp")),
            )
            .await?;
            if stamp.is_none()
                || (!contains(
                    world,
                    &Val::tuple([text("user"), text("assistant")]),
                    &world.call(&msg, "get", Args::new([text("role")])).await?,
                )
                .await?)
            {
                continue;
            }
            let data = world
                .call(
                    &serialized_message_row,
                    "__call__",
                    Args::new([holder.clone(), sid.clone(), msg.clone(), stamp.clone()]),
                )
                .await?;
            let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM messages WHERE session_id = ? AND display_identity = ? AND timestamp = ? AND display_kind IS ? AND active = 1 AND _compressed_summary = 0 LIMIT 2"), Val::tuple([sid.clone(), item(world, &data, &text("display_identity")).await?, stamp.clone(), item(world, &data, &text("display_kind")).await?])])).await?, "fetchall", Args::default()).await?;
            if !equal(
                world,
                &call(world, "builtins:len", Args::new([rows.clone()])).await?,
                &Val::Int(1),
            )
            .await?
            {
                continue;
            }
            let row = item(world, &rows, &Val::Int(0)).await?;
            let rid = item(world, &row, &text("id")).await?;
            if (contains(world, &claimed, &rid).await?)
                || (!watermark.is_none()
                    && (ordered(world, &rid, &watermark, std::cmp::Ordering::is_gt).await?))
                || (!covered.is_none() && (!contains(world, &covered, &rid).await?))
            {
                continue;
            }
            if (!equal(
                world,
                &item(world, &row, &text("role")).await?,
                &text("user"),
            )
            .await?)
                && (!equal(
                    world,
                    &item(world, &row, &text("content")).await?,
                    &item(world, &data, &text("content")).await?,
                )
                .await?)
            {
                continue;
            }
            if {
                let mut found_3 = false;
                let mut each_5 =
                    Each::of(world, &world.call(&data, "items", Args::default()).await?).await?;
                'search_4: while let Some(thing_6) = each_5.next(world).await? {
                    let [part_7, part_8] = unpack(world, &thing_6).await?;
                    let k = part_7;
                    let value = part_8;
                    if !(!contains(
                        world,
                        &Val::tuple([text("message_uid"), text("content")]),
                        &k,
                    )
                    .await?)
                    {
                        continue;
                    }
                    if !equal(world, &item(world, &row, &k).await?, &value).await? {
                        found_3 = true;
                        break 'search_4;
                    }
                }
                found_3
            } {
                continue;
            }
            if world
                .is_true(&{
                    uid = item(world, &row, &text("message_uid")).await?;
                    uid.clone()
                })
                .await?
            {
                siblings = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, active FROM messages WHERE session_id = ? AND message_uid = ? AND (active = 1 OR compacted = 1)"), Val::tuple([sid.clone(), uid.clone()])])).await?, "fetchall", Args::default()).await?;
                if !equal(
                    world,
                    &call(
                        world,
                        "builtins:sum",
                        Args::new([list({
                            let mut all_9 = Vec::new();
                            let mut each_10 = Each::of(world, &siblings).await?;
                            while let Some(thing_11) = each_10.next(world).await? {
                                let [part_12, part_13] = unpack(world, &thing_11).await?;
                                let _unused = part_12;
                                let active_2 = part_13;
                                all_9.push(active_2.clone());
                            }
                            all_9
                        })]),
                    )
                    .await?,
                    &Val::Int(1),
                )
                .await?
                {
                    continue;
                }
                origins = item(
                    world,
                    &world
                        .call(
                            &targets,
                            "setdefault",
                            Args::new([rid.clone(), Val::tuple([uid.clone(), list(vec![])])]),
                        )
                        .await?,
                    &Val::Int(1),
                )
                .await?;
                let mut each_14 = Each::of(world, &siblings).await?;
                while let Some(thing_15) = each_14.next(world).await? {
                    let [part_16, part_17] = unpack(world, &thing_15).await?;
                    earlier = part_16;
                    active = part_17;
                    if !world.is_true(&active).await? {
                        world
                            .call(
                                &origins,
                                "extend",
                                Args::new([item(
                                    world,
                                    &world
                                        .call(
                                            &targets,
                                            "pop",
                                            Args::new([
                                                earlier.clone(),
                                                Val::tuple([Val::None, list(vec![])]),
                                            ]),
                                        )
                                        .await?,
                                    &Val::Int(1),
                                )
                                .await?]),
                            )
                            .await?;
                        world
                            .call(&origins, "append", Args::new([earlier.clone()]))
                            .await?;
                    }
                }
            }
            world
                .call(&claimed, "add", Args::new([rid.clone()]))
                .await?;
            world
                .call(
                    &links,
                    "append",
                    Args::new([Val::tuple([rid.clone(), msg.clone()])]),
                )
                .await?;
        }
        Ok(Val::tuple([targets.clone(), links.clone()]))
    })
}

/// `persistence.sqlite.conversation._store.uid_carry:snapshot_display_links`
fn snapshot_display_links(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let targets = NewDict::default().done();
        let mut each_1 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT a.id, t.id, t.message_uid FROM messages a JOIN messages t ON t.id = a.display_order AND t.session_id = a.session_id WHERE a.session_id = ? AND a.active = 0 AND a.compacted = 1 AND a.display_order > a.id AND (t.active = 1 OR t.compacted = 1)"), Val::tuple([sid.clone()])])).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5] = unpack(world, &thing_2).await?;
            let origin = part_3;
            let target = part_4;
            let uid = part_5;
            world
                .call(
                    &item(
                        world,
                        &world
                            .call(
                                &targets,
                                "setdefault",
                                Args::new([
                                    target.clone(),
                                    Val::tuple([uid.clone(), list(vec![])]),
                                ]),
                            )
                            .await?,
                        &Val::Int(1),
                    )
                    .await?,
                    "append",
                    Args::new([origin.clone()]),
                )
                .await?;
        }
        Ok(targets.clone())
    })
}

/// `persistence.sqlite.conversation._store.uid_carry:link_legacy_display_copies`
fn link_legacy_display_copies(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let legacy = locals.take("legacy");
        let [part_1, part_2] = unpack(world, &legacy).await?;
        let targets = part_1;
        let copies = part_2;
        let mut origins = Val::None;
        let mut each_3 = Each::of(world, &copies).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let rid = part_5;
            let msg = part_6;
            let new = item(world, &msg, &text("_row_id")).await?;
            let [part_7, part_8] = unpack(
                world,
                &world
                    .call(
                        &targets,
                        "pop",
                        Args::new([rid.clone(), Val::tuple([Val::None, list(vec![])])]),
                    )
                    .await?,
            )
            .await?;
            let _unused = part_7;
            origins = part_8;
            let archived = item(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    text("SELECT compacted FROM messages WHERE id = ?"),
                                    Val::tuple([rid.clone()]),
                                ]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?;
            if world.is_true(&archived).await? {
                world
                    .call(&origins, "append", Args::new([rid.clone()]))
                    .await?;
            }
            if world.is_true(&origins).await? {
                put_item(
                    world,
                    &targets,
                    &new,
                    Val::tuple([Val::None, origins.clone()]),
                )
                .await?;
            } else {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("UPDATE messages SET display_order = ? WHERE id = ?"),
                            Val::tuple([rid.clone(), new.clone()]),
                        ]),
                    )
                    .await?;
            }
        }
        let mut rows = Val::None;
        let mut each_9 = Each::of(
            world,
            &world.call(&targets, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let [part_11, part_12] = unpack(world, &thing_10).await?;
            let mut target = part_11;
            let [part_13, part_14] = unpack(world, &part_12).await?;
            let uid = part_13;
            origins = part_14;
            if !(world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM messages WHERE id = ? AND session_id = ? AND (active = 1 OR compacted = 1)"), Val::tuple([target.clone(), sid.clone()])])).await?, "fetchone", Args::default()).await?).await?) {
if !world.is_true(&uid).await? {
continue;
}
rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id FROM messages WHERE session_id = ? AND active = 1 AND message_uid = ? LIMIT 2"), Val::tuple([sid.clone(), uid.clone()])])).await?, "fetchall", Args::default()).await?;
if !equal(world, &call(world, "builtins:len", Args::new([rows.clone()])).await?, &Val::Int(1)).await? {
continue;
}
target = item(world, &item(world, &rows, &Val::Int(0)).await?, &Val::Int(0)).await?;
}
            world.call(&conn, "executemany", Args::new([text("UPDATE messages SET display_order = ? WHERE id = ? AND display_order IS NOT ?"), list({ let mut all_15 = Vec::new();
let mut each_16 = Each::of(world, &list({ let mut all_18 = Vec::new();
all_18.extend(world.items(&origins).await?);
all_18.push(target.clone());
all_18 })).await?;
while let Some(thing_17) = each_16.next(world).await? {
let rid_2 = thing_17;
all_15.push(Val::tuple([target.clone(), rid_2.clone(), target.clone()]));
}
all_15 })])).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.uid_carry:_new_occurrence_slot`
fn new_occurrence_slot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let row_id = locals.take("row_id");
        world.call(&conn, "execute", Args::new([text("UPDATE messages SET display_order = id WHERE id = ? AND display_order != id"), Val::tuple([row_id.clone()])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.uid_carry:_carry_parent_timestamps`
fn carry_parent_timestamps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let parent_session_id = locals.take("parent_session_id");
        let messages = locals.take("messages");
        let encode_content = world
            .look_up("persistence.sqlite.conversation._store.messages:_encode_content")
            .await?;
        let parse_tool_calls = world
            .look_up("persistence.sqlite.conversation._store.messages:_parse_tool_calls")
            .await?;
        let scrub_surrogates = world
            .look_up("persistence.sqlite.conversation._store.messages:_scrub_surrogates")
            .await?;
        let json = world.look_up("json").await?;
        let consumed = call(
            world,
            "persistence.sqlite.conversation._store.uid_carry:_carry_uid_timestamps",
            Args::new([
                holder.clone(),
                conn.clone(),
                parent_session_id.clone(),
                messages.clone(),
            ]),
        )
        .await?;
        let mut done_1 = block(async {
let candidates = list({ let mut all_2 = Vec::new();
let mut each_3 = Each::of(world, &call(world, "builtins:enumerate", Args::new([messages.clone()])).await?).await?;
while let Some(thing_4) = each_3.next(world).await? {
let [part_5, part_6] = unpack(world, &thing_4).await?;
let i_2 = part_5;
let msg_2 = part_6;
if !(!(world.is_true(&call(world, "persistence.sqlite.conversation._store.uid_carry:message_uid_or_none", Args::new([msg_2.clone()])).await?).await?) && (call(world, "persistence.sqlite.conversation._store.uid_carry:coerce_epoch", Args::new([world.call(&msg_2, "get", Args::new([text("timestamp")])).await?]).with("field", text("message timestamp"))).await?.is_none())) { continue; }
all_2.push(i_2.clone());
}
all_2 });
if !world.is_true(&candidates).await? {
return Ok(Flow::Return(Val::None));
}
let donors = NewDict::default().done();
let mut each_7 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, role, content, timestamp, tool_call_id, tool_calls, tool_name FROM messages WHERE session_id = ? AND active = 1 ORDER BY id"), Val::tuple([parent_session_id.clone()])])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_8) = each_7.next(world).await? {
let row = thing_8;
if contains(world, &consumed, &item(world, &row, &text("id")).await?).await? {
continue;
}
world.call(&world.call(&donors, "setdefault", Args::new([Val::tuple([item(world, &row, &text("role")).await?, item(world, &row, &text("content")).await?, item(world, &row, &text("tool_call_id")).await?, item(world, &row, &text("tool_calls")).await?, item(world, &row, &text("tool_name")).await?]), list(vec![])])).await?, "append", Args::new([item(world, &row, &text("timestamp")).await?])).await?;
}
let mut each_9 = Each::of(world, &candidates).await?;
while let Some(thing_10) = each_9.next(world).await? {
let i = thing_10;
let msg = item(world, &messages, &i).await?;
let tool_calls = world.call(&parse_tool_calls, "__call__", Args::new([world.call(&msg, "get", Args::new([text("tool_calls")])).await?])).await?;
let key = Val::tuple([world.call(&msg, "get", Args::new([text("role"), text("unknown")])).await?, world.call(&encode_content, "__call__", Args::new([world.call(&msg, "get", Args::new([text("content")])).await?])).await?, world.call(&msg, "get", Args::new([text("tool_call_id")])).await?, if world.is_true(&tool_calls).await? { world.call(&json, "dumps", Args::new([tool_calls.clone()])).await? } else { Val::None }, world.call(&scrub_surrogates, "__call__", Args::new([world.call(&msg, "get", Args::new([text("tool_name")])).await?])).await?]);
let queue = world.call(&donors, "get", Args::new([key.clone()])).await?;
if world.is_true(&queue).await? {
put_item(world, &msg, &text("timestamp"), world.call(&queue, "pop", Args::new([Val::Int(0)])).await?).await?;
}
}
Ok(Flow::Next)
}).await;
        if let Err(error_11) = &done_1 {
            let error_11 = error_11.clone();
            if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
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

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.uid_carry:_carry_uid_timestamps",
        carry_uid_timestamps
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_carry:_carry_uid_timestamps.<locals>.<lambda>",
        carry_uid_timestamps_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_carry:recover_legacy_carry_uids",
        recover_legacy_carry_uids
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_carry:legacy_display_copies",
        legacy_display_copies
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_carry:snapshot_display_links",
        snapshot_display_links
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_carry:link_legacy_display_copies",
        link_legacy_display_copies
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_carry:_new_occurrence_slot",
        new_occurrence_slot
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_carry:_carry_parent_timestamps",
        carry_parent_timestamps
    ),
];
