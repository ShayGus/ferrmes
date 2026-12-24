//! `persistence.sqlite.conversation._store.compaction_display` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.compaction_display:carried_text`
fn carried_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let messages = locals.take("messages");
        let mut uid = Val::None;
        let uids = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &messages).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let msg = thing_3;
                if !((contains(world, &Val::tuple([text("user"), text("assistant")]), &world.call(&msg, "get", Args::new([text("role")])).await?).await?) && world.is_instance(&world.call(&msg, "get", Args::new([text("content")])).await?, &world.name("builtins:str")?).await? && world.is_true(&{ uid = call(world, "persistence.sqlite.conversation._store.compaction_display:message_uid_or_none", Args::new([msg.clone()])).await?; uid.clone() }).await?) { continue; }
                all_1.push(uid.clone());
            }
            all_1
        });
        if !world.is_true(&uids).await? {
            return Ok(NewDict::default().done());
        }
        let rows = world.call(&conn, "execute", Args::new([text("SELECT message_uid, role, timestamp, display_kind, content FROM messages WHERE session_id = ? AND active = 1 AND message_uid IN (SELECT value FROM json_each(?)) AND _compressed_summary = 0 AND tool_calls IS NULL AND content IS NOT NULL"), Val::tuple([session_id.clone(), call(world, "json:dumps", Args::new([uids.clone()])).await?])])).await?;
        Ok({
            let new_4 = NewDict::default();
            let mut each_5 = Each::of(world, &rows).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let row = thing_6;
                new_4.put(item(world, &row, &text("message_uid")).await?, row.clone());
            }
            new_4.done()
        })
    })
}

/// `persistence.sqlite.conversation._store.compaction_display:durable_copy`
fn durable_copy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let originals = locals.take("originals");
        let timestamp = locals.take("timestamp");
        let original = world
            .call(
                &originals,
                "get",
                Args::new([item(world, &msg, &text("message_uid")).await?]),
            )
            .await?;
        if !original.is_none()
            && (equal(
                world,
                &item(world, &original, &text("role")).await?,
                &world.call(&msg, "get", Args::new([text("role")])).await?,
            )
            .await?)
            && (equal(
                world,
                &item(world, &original, &text("timestamp")).await?,
                &timestamp,
            )
            .await?)
            && ('compare: {
                let side_4 = item(world, &original, &text("display_kind")).await?;
                let side_2 = world
                    .call(&msg, "get", Args::new([text("display_kind")]))
                    .await?;
                if !(equal(world, &side_4, &side_2).await?) {
                    break 'compare false;
                }
                let side_3 = world.look_up("persistence.sqlite.conversation._store.compaction_display:STEER_DISPLAY_KIND").await?;
                if !(!equal(world, &side_2, &side_3).await?) {
                    break 'compare false;
                }
                true
            })
            && !(world
                .is_true(
                    &world
                        .call(&msg, "get", Args::new([text("_compressed_summary")]))
                        .await?,
                )
                .await?)
            && !(world
                .is_true(
                    &world
                        .call(&msg, "get", Args::new([text("tool_calls")]))
                        .await?,
                )
                .await?)
            && world
                .is_instance(
                    &item(world, &original, &text("content")).await?,
                    &world.name("builtins:str")?,
                )
                .await?
            && (!equal(
                world,
                &item(world, &original, &text("content")).await?,
                &world
                    .call(&msg, "get", Args::new([text("content")]))
                    .await?,
            )
            .await?)
            && (equal(
                world,
                &world
                    .call(
                        &item(world, &original, &text("content")).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                &world
                    .call(&msg, "get", Args::new([text("content")]))
                    .await?,
            )
            .await?)
        {
            return Ok({
                let new_1 = NewDict::default();
                new_1.all(&msg, world).await?;
                new_1.put(
                    text("content"),
                    item(world, &original, &text("content")).await?,
                );
                new_1.done()
            });
        }
        Ok(msg.clone())
    })
}

/// `persistence.sqlite.conversation._store.compaction_display:display_copy_order_sql`
fn display_copy_order_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let alias = locals.take("alias");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("CASE WHEN ");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".display_kind = '");
            shown_1 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.compaction_display:STEER_DISPLAY_KIND").await?, ' ', "").await?;
            shown_1.push_str("' THEN instr(COALESCE(");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".content, ''), '");
            shown_1 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.compaction_display:_STEER_MARKER_LEAD").await?, ' ', "").await?;
            shown_1.push_str("') = 0 ELSE 0 END, ");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".active DESC, ");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".id DESC");
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite.conversation._store.compaction_display:not_a_later_copy_sql`
fn not_a_later_copy_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let alias = locals.take("alias");
        let users_only = locals.take("users_only");
        let indexed = locals.take("indexed");
        let plain = if world.is_true(&users_only).await? {
            text("")
        } else {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("AND original.tool_calls IS NULL AND ");
                shown_1 += &shown(world, &alias, ' ', "").await?;
                shown_1.push_str(".tool_calls IS NULL ");
                Val::from(shown_1)
            }
        };
        let order = if world.is_true(&indexed).await? {
            text("display_order")
        } else {
            text("id")
        };
        let roles = if world.is_true(&indexed).await? {
            text("'tool', 'user', 'assistant'")
        } else {
            text("'user', 'assistant'")
        };
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str(" AND NOT (");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".role IN (");
            shown_2 += &shown(world, &roles, ' ', "").await?;
            shown_2.push_str(") AND ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".message_uid IS NOT NULL AND ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".message_uid != '' AND EXISTS (SELECT 1 FROM messages AS original WHERE original.session_id = ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".session_id AND original.timestamp = ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".timestamp AND original.message_uid = ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".message_uid AND original.role = ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(
                ".role AND original.active = 0 AND original.compacted = 1 AND +original.",
            );
            shown_2 += &shown(world, &order, ' ', "").await?;
            shown_2.push_str(" < ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".");
            shown_2 += &shown(world, &order, ' ', "").await?;
            shown_2.push_str(" AND ");
            shown_2 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.compaction_display:_ORIGINAL_VISIBLE_SQL").await?, ' ', "").await?;
            shown_2.push_str(" AND (original.role = 'tool' OR (original.display_kind IS ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".display_kind AND original.display_kind IS NOT '");
            shown_2 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.compaction_display:STEER_DISPLAY_KIND").await?, ' ', "").await?;
            shown_2.push_str("' AND original._compressed_summary = 0 AND ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str("._compressed_summary = 0 ");
            shown_2 += &shown(world, &plain, ' ', "").await?;
            shown_2.push_str("AND original.content != ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".content AND trim(original.content, ");
            shown_2 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite.conversation._store.compaction_display:_SPACE_SQL")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str(") = ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".content))))");
            Val::from(shown_2)
        })
    })
}

/// `persistence.sqlite.conversation._store.compaction_display:legacy_copy_filter`
fn legacy_copy_filter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let users_only = locals.take("users_only");
        let columns = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("PRAGMA table_info(messages)")]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(item(world, &row, &Val::Int(1)).await?);
            }
            all_1
        })
        .await?;
        if !(ordered(
            world,
            &set(
                world,
                vec![
                    text("message_uid"),
                    text("_compressed_summary"),
                    text("compacted"),
                ],
            )
            .await?,
            &columns,
            std::cmp::Ordering::is_le,
        )
        .await?)
        {
            return Ok(text(""));
        }
        call(
            world,
            "persistence.sqlite.conversation._store.compaction_display:not_a_later_copy_sql",
            Args::new([text("messages")])
                .with("users_only", users_only.clone())
                .with("indexed", Val::Bool(false)),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.compaction_display:_text_copy_ids`
fn text_copy_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let rows = locals.take("rows");
        let is_model_only_row = world
            .look_up("persistence.sqlite.conversation._store.messages:_is_model_only_row")
            .await?;
        let originals = NewDict::default().done();
        let later = call(world, "builtins:set", Args::default()).await?;
        let mut original = Val::None;
        let mut stripped = Val::None;
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            if (!contains(world, &Val::tuple([text("user"), text("assistant")]), &item(world, &row, &text("role")).await?).await?) || !(world.is_true(&item(world, &row, &text("message_uid")).await?).await?) || !(world.is_true(&item(world, &row, &text("active")).await?).await? || world.is_true(&item(world, &row, &text("compacted")).await?).await?) || (equal(world, &item(world, &row, &text("display_kind")).await?, &world.look_up("persistence.sqlite.conversation._store.compaction_display:STEER_DISPLAY_KIND").await?).await?) || world.is_true(&item(world, &row, &text("_compressed_summary")).await?).await? || (!item(world, &row, &text("tool_calls")).await?.is_none()) {
continue;
}
            let text_ = item(world, &row, &text("content")).await?;
            if !(world
                .is_instance(&text_, &world.name("builtins:str")?)
                .await?)
            {
                continue;
            }
            let key = Val::tuple([
                item(world, &row, &text("message_uid")).await?,
                item(world, &row, &text("role")).await?,
                item(world, &row, &text("timestamp")).await?,
                item(world, &row, &text("display_kind")).await?,
            ]);
            if !{
                original = world
                    .call(
                        &originals,
                        "get",
                        Args::new([Val::tuple({
                            let mut all_3 = Vec::new();
                            all_3.extend(world.items(&key).await?);
                            all_3.push(text_.clone());
                            all_3
                        })]),
                    )
                    .await?;
                original.clone()
            }
            .is_none()
            {
                if !(world
                    .is_true(&item(world, &original, &text("active")).await?)
                    .await?)
                    || (!equal(
                        world,
                        &item(world, &original, &text("session_id")).await?,
                        &item(world, &row, &text("session_id")).await?,
                    )
                    .await?)
                {
                    world
                        .call(
                            &later,
                            "add",
                            Args::new([item(world, &row, &text("id")).await?]),
                        )
                        .await?;
                }
            } else if (!equal(
                world,
                &{
                    stripped = world.call(&text_, "strip", Args::default()).await?;
                    stripped.clone()
                },
                &text_,
            )
            .await?)
                && !(world
                    .is_true(
                        &world
                            .call(
                                &is_model_only_row,
                                "__call__",
                                Args::new([db.clone(), row.clone()]),
                            )
                            .await?,
                    )
                    .await?)
            {
                world
                    .call(
                        &originals,
                        "setdefault",
                        Args::new([
                            Val::tuple({
                                let mut all_4 = Vec::new();
                                all_4.extend(world.items(&key).await?);
                                all_4.push(stripped.clone());
                                all_4
                            }),
                            row.clone(),
                        ]),
                    )
                    .await?;
            }
        }
        Ok(later.clone())
    })
}

/// `persistence.sqlite.conversation._store.compaction_display:later_copy_ids`
fn later_copy_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let rows = locals.take("rows");
        let display = locals.take("display");
        if !world.is_true(&rows).await?
            || (!contains(
                world,
                &world
                    .call(
                        &item(world, &rows, &Val::Int(0)).await?,
                        "keys",
                        Args::default(),
                    )
                    .await?,
                &text("compacted"),
            )
            .await?)
        {
            return call(world, "builtins:set", Args::default()).await;
        }
        let skipped = call(
            world,
            "persistence.sqlite.conversation._store.compaction_display:_later_tool_copy_ids",
            Args::new([db.clone(), rows.clone()]),
        )
        .await?;
        if world.is_true(&display).await? {
            world
                .call(
                    &skipped,
                    "update",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation._store.compaction_display:_text_copy_ids",
                        Args::new([db.clone(), rows.clone()]),
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(skipped.clone())
    })
}

/// `persistence.sqlite.conversation._store.compaction_display:_later_tool_copy_ids`
fn later_tool_copy_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let rows = locals.take("rows");
        let is_model_only_row = world
            .look_up("persistence.sqlite.conversation._store.messages:_is_model_only_row")
            .await?;
        let tools = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &rows).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row_2 = thing_3;
                if !(equal(
                    world,
                    &item(world, &row_2, &text("role")).await?,
                    &text("tool"),
                )
                .await?)
                {
                    continue;
                }
                all_1.push(row_2.clone());
            }
            all_1
        });
        let candidates = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &tools).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let row_2 = thing_6;
                if !(world
                    .is_true(&item(world, &row_2, &text("active")).await?)
                    .await?
                    || world
                        .is_true(&item(world, &row_2, &text("compacted")).await?)
                        .await?)
                {
                    continue;
                }
                all_4.push(row_2.clone());
            }
            all_4
        });
        if !world.is_true(&candidates).await?
            || (!contains(
                world,
                &world
                    .call(
                        &item(world, &candidates, &Val::Int(0)).await?,
                        "keys",
                        Args::default(),
                    )
                    .await?,
                &text("display_order"),
            )
            .await?)
        {
            return call(world, "builtins:set", Args::default()).await;
        }
        let owner = Shared::of(world.closure("persistence.sqlite.conversation._store.compaction_display:_later_tool_copy_ids.<locals>.owner", &[], later_tool_copy_ids_owner, vec![Param { name: "row", kind: "", default: None }], &[]));
        let first = Shared::of(NewDict::default().done());
        let mut original = Val::None;
        let mut each_7 = Each::of(world, &candidates).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let row = thing_8;
            let slot = item(world, &row, &text("display_order")).await?;
            if world
                .is_true(&item(world, &row, &text("message_uid")).await?)
                .await?
                && !slot.is_none()
                && !(world
                    .is_true(
                        &world
                            .call(
                                &is_model_only_row,
                                "__call__",
                                Args::new([db.clone(), row.clone()]),
                            )
                            .await?,
                    )
                    .await?)
            {
                original = world
                    .call(
                        &first.get(),
                        "get",
                        Args::new([world
                            .call(&owner.get(), "__call__", Args::new([row.clone()]))
                            .await?]),
                    )
                    .await?;
                if original.is_none()
                    || (ordered(
                        world,
                        &slot,
                        &item(world, &original, &text("display_order")).await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?)
                {
                    let new_9 = row.clone();
                    put_item(
                        world,
                        &first.get(),
                        &world
                            .call(&owner.get(), "__call__", Args::new([row.clone()]))
                            .await?,
                        new_9,
                    )
                    .await?;
                }
            }
        }
        let later_copy = world.closure("persistence.sqlite.conversation._store.compaction_display:_later_tool_copy_ids.<locals>.later_copy", &[], later_tool_copy_ids_later_copy, vec![Param { name: "row", kind: "", default: None }], &[("first", &first), ("owner", &owner)]);
        set(world, {
            let mut all_10 = Vec::new();
            let mut each_11 = Each::of(world, &candidates).await?;
            while let Some(thing_12) = each_11.next(world).await? {
                let row_2 = thing_12;
                if !(world
                    .is_true(&item(world, &row_2, &text("message_uid")).await?)
                    .await?
                    && (!item(world, &row_2, &text("display_order")).await?.is_none())
                    && world
                        .is_true(
                            &world
                                .call(&later_copy, "__call__", Args::new([row_2.clone()]))
                                .await?,
                        )
                        .await?)
                {
                    continue;
                }
                all_10.push(item(world, &row_2, &text("id")).await?);
            }
            all_10
        })
        .await
    })
}

/// `persistence.sqlite.conversation._store.compaction_display:_later_tool_copy_ids.<locals>.owner`
fn later_tool_copy_ids_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        Ok(Val::tuple([
            item(world, &row, &text("message_uid")).await?,
            item(world, &row, &text("timestamp")).await?,
        ]))
    })
}

/// `persistence.sqlite.conversation._store.compaction_display:_later_tool_copy_ids.<locals>.later_copy`
fn later_tool_copy_ids_later_copy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let first = locals.shared("first");
        let owner = locals.shared("owner");
        let original = world
            .call(
                &first.get(),
                "get",
                Args::new([world
                    .call(&owner.get(), "__call__", Args::new([row.clone()]))
                    .await?]),
            )
            .await?;
        if original.is_none()
            || (ordered(
                world,
                &item(world, &original, &text("display_order")).await?,
                &item(world, &row, &text("display_order")).await?,
                std::cmp::Ordering::is_ge,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            !(world
                .is_true(&item(world, &original, &text("active")).await?)
                .await?)
                || (!equal(
                    world,
                    &item(world, &original, &text("content")).await?,
                    &item(world, &row, &text("content")).await?,
                )
                .await?),
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.compaction_display:carried_text",
        carried_text
    ),
    code!(
        "persistence.sqlite.conversation._store.compaction_display:durable_copy",
        durable_copy
    ),
    code!(
        "persistence.sqlite.conversation._store.compaction_display:display_copy_order_sql",
        display_copy_order_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.compaction_display:not_a_later_copy_sql",
        not_a_later_copy_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.compaction_display:legacy_copy_filter",
        legacy_copy_filter
    ),
    code!(
        "persistence.sqlite.conversation._store.compaction_display:_text_copy_ids",
        text_copy_ids
    ),
    code!(
        "persistence.sqlite.conversation._store.compaction_display:later_copy_ids",
        later_copy_ids
    ),
    code!(
        "persistence.sqlite.conversation._store.compaction_display:_later_tool_copy_ids",
        later_tool_copy_ids
    ),
    code!(
        "persistence.sqlite.conversation._store.compaction_display:_later_tool_copy_ids.<locals>.owner",
        later_tool_copy_ids_owner
    ),
    code!(
        "persistence.sqlite.conversation._store.compaction_display:_later_tool_copy_ids.<locals>.later_copy",
        later_tool_copy_ids_later_copy
    ),
];
