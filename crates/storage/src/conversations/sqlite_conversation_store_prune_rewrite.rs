//! `persistence.sqlite.conversation._store.prune_rewrite` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.prune_rewrite:rewritten_held_row_ids`
fn rewritten_held_row_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let held = locals.shared("held");
        world.call(&holder.get(), "_read_retrying_ioerr", Args::new([world.closure("persistence.sqlite.conversation._store.prune_rewrite:rewritten_held_row_ids.<locals>.<lambda>", &[], rewritten_held_row_ids_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("held", &held), ("holder", &holder), ("session_id", &session_id)])])).await
    })
}

/// `persistence.sqlite.conversation._store.prune_rewrite:rewritten_held_row_ids.<locals>.<lambda>`
fn rewritten_held_row_ids_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let held = locals.shared("held");
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        Ok(call(
            world,
            "persistence.sqlite.conversation._store.prune_rewrite:held_row_mismatches",
            Args::new([holder.get(), conn.clone(), session_id.get(), held.get()]),
        )
        .await?)
    })
}

/// `persistence.sqlite.conversation._store.prune_rewrite:held_row_mismatches`
fn held_row_mismatches(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let held = locals.take("held");
        let message_uid_or_none = world
            .look_up("session_rules.turns:message_uid_or_none")
            .await?;
        let transcript_row_snapshot = world
            .look_up(
                "persistence.sqlite.conversation._store.transcript_repair:transcript_row_snapshot",
            )
            .await?;
        let exact_id = world.closure("persistence.sqlite.conversation._store.prune_rewrite:held_row_mismatches.<locals>._exact_id", &[], held_row_mismatches_exact_id, vec![Param { name: "message", kind: "", default: None }], &[]);
        let exact = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &held).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let message_2 = thing_3;
                if !(world.is_instance(&message_2, &world.name("builtins:dict")?).await? && world.is_true(&world.call(&message_2, "get", Args::new([world.look_up("persistence.sqlite.conversation._store.prune_rewrite:_DB_PERSISTED_MARKER_KEY").await?])).await?).await? && (contains(world, &Val::tuple([text("user"), text("assistant"), text("tool")]), &world.call(&message_2, "get", Args::new([text("role")])).await?).await?)) { continue; }
                all_1.push(Val::tuple([
                    message_2.clone(),
                    world
                        .call(&exact_id, "__call__", Args::new([message_2.clone()]))
                        .await?,
                ]));
            }
            all_1
        });
        let by_id = {
            let new_4 = NewDict::default();
            let mut each_5 = Each::of(world, &exact).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let [part_7, part_8] = unpack(world, &thing_6).await?;
                let message_2 = part_7;
                let row_id_2 = part_8;
                if !!row_id_2.is_none() {
                    continue;
                }
                new_4.put(row_id_2.clone(), message_2.clone());
            }
            new_4.done()
        };
        let by_uid = NewDict::default().done();
        let mut message = Val::None;
        let mut row_id = Val::None;
        let mut uid = Val::None;
        let mut each_9 = Each::of(world, &exact).await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let [part_11, part_12] = unpack(world, &thing_10).await?;
            message = part_11;
            row_id = part_12;
            if row_id.is_none() && world.is_instance(&world.call(&message, "get", Args::new([world.look_up("persistence.sqlite.conversation._store.prune_rewrite:DB_ROW_SNAPSHOT").await?])).await?, &world.name("builtins:str")?).await? {
uid = world.call(&message_uid_or_none, "__call__", Args::new([message.clone()])).await?;
if !uid.is_none() {
put_item(world, &by_uid, &uid, message.clone()).await?;
}
}
        }
        if !world.is_true(&session_id).await?
            || !(world.is_true(&by_id).await? || world.is_true(&by_uid).await?)
        {
            return Ok(list(vec![]));
        }
        let stored = NewDict::default().done();
        let mut row = Val::None;
        let mut each_13 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.prune_rewrite:_id_chunks",
                Args::new([by_id.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_14) = each_13.next(world).await? {
            let chunk = thing_14;
            let mut each_15 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_17 = String::new();
shown_17.push_str("SELECT * FROM messages WHERE session_id = ? AND id IN (");
shown_17 += &shown(world, &call(world, "persistence.sqlite.conversation._store.prune_rewrite:_placeholders", Args::new([chunk.clone()])).await?, ' ', "").await?;
shown_17.push_str(")");
Val::from(shown_17) }, Val::tuple({ let mut all_18 = Vec::new();
all_18.push(session_id.clone());
all_18.extend(world.items(&chunk).await?);
all_18 })])).await?, "fetchall", Args::default()).await?).await?;
            while let Some(thing_16) = each_15.next(world).await? {
                row = thing_16;
                let new_19 = row.clone();
                put_item(
                    world,
                    &stored,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &row, &text("id")).await?]),
                    )
                    .await?,
                    new_19,
                )
                .await?;
            }
        }
        let by_uid_row = NewDict::default().done();
        let mut each_20 =
            Each::of(world, &world.call(&by_uid, "items", Args::default()).await?).await?;
        while let Some(thing_21) = each_20.next(world).await? {
            let [part_22, part_23] = unpack(world, &thing_21).await?;
            uid = part_22;
            message = part_23;
            row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM messages WHERE session_id = ? AND active = 1 AND role = ? AND message_uid = ? ORDER BY id DESC LIMIT 1"), Val::tuple([session_id.clone(), world.call(&message, "get", Args::new([text("role")])).await?, uid.clone()])])).await?, "fetchone", Args::default()).await?;
            if !row.is_none() {
                put_item(world, &by_uid_row, &uid, row.clone()).await?;
                let new_24 = row.clone();
                put_item(
                    world,
                    &stored,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &row, &text("id")).await?]),
                    )
                    .await?,
                    new_24,
                )
                .await?;
            }
        }
        let mismatches = list(vec![]);
        let mut each_25 = Each::of(world, &exact).await?;
        while let Some(thing_26) = each_25.next(world).await? {
            let [part_27, part_28] = unpack(world, &thing_26).await?;
            message = part_27;
            row_id = part_28;
            row = if !row_id.is_none() {
                world
                    .call(&stored, "get", Args::new([row_id.clone()]))
                    .await?
            } else {
                world
                    .call(
                        &by_uid_row,
                        "get",
                        Args::new([{
                            let first_29 = world
                                .call(
                                    &message_uid_or_none,
                                    "__call__",
                                    Args::new([message.clone()]),
                                )
                                .await?;
                            if world.is_true(&first_29).await? {
                                first_29
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?
            };
            if row.is_none()
                || !(world
                    .is_true(
                        &call(
                            world,
                            "builtins:int",
                            Args::new([{
                                let first_30 = item(world, &row, &text("active")).await?;
                                if world.is_true(&first_30).await? {
                                    first_30
                                } else {
                                    Val::Int(0)
                                }
                            }]),
                        )
                        .await?,
                    )
                    .await?)
            {
                continue;
            }
            let snapshot = world
                .call(
                    &message,
                    "get",
                    Args::new([world
                        .look_up(
                            "persistence.sqlite.conversation._store.prune_rewrite:DB_ROW_SNAPSHOT",
                        )
                        .await?]),
                )
                .await?;
            if world
                .is_instance(&snapshot, &world.name("builtins:str")?)
                .await?
            {
                if !equal(
                    world,
                    &world
                        .call(
                            &transcript_row_snapshot,
                            "__call__",
                            Args::new([row.clone()]),
                        )
                        .await?,
                    &snapshot,
                )
                .await?
                {
                    world
                        .call(
                            &mismatches,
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
                continue;
            }
            let held_identity = call(
                world,
                "persistence.sqlite.conversation._store.prune_rewrite:_row_identity",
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
                        "persistence.sqlite.conversation._store.prune_rewrite:_parse_tool_calls",
                        Args::new([world
                            .call(&message, "get", Args::new([text("tool_calls")]))
                            .await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
            let stored_identity = call(
                world,
                "persistence.sqlite.conversation._store.prune_rewrite:_row_identity",
                Args::new([
                    item(world, &row, &text("role")).await?,
                    call(
                        world,
                        "persistence.sqlite.conversation._store.prune_rewrite:_decode_content",
                        Args::new([item(world, &row, &text("content")).await?]),
                    )
                    .await?,
                    item(world, &row, &text("tool_call_id")).await?,
                    call(
                        world,
                        "persistence.sqlite.conversation._store.prune_rewrite:_parse_tool_calls",
                        Args::new([item(world, &row, &text("tool_calls")).await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
            if !equal(world, &held_identity, &stored_identity).await? {
                world
                    .call(
                        &mismatches,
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
        Ok(mismatches.clone())
    })
}

/// `persistence.sqlite.conversation._store.prune_rewrite:held_row_mismatches.<locals>._exact_id`
fn held_row_mismatches_exact_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let rid = world
            .call(&message, "get", Args::new([text("_row_id")]))
            .await?;
        if world
            .is_instance(&rid, &world.name("builtins:int")?)
            .await?
            && !(world
                .is_instance(&rid, &world.name("builtins:bool")?)
                .await?)
            && (ordered(world, &rid, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
        {
            return Ok(rid.clone());
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.prune_rewrite:rewrite_pruned_rows`
fn rewrite_pruned_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let changes = locals.shared("changes");
        let model_config_patch = locals.shared("model_config_patch");
        let turn_lease_holder = locals.shared("turn_lease_holder");
        let turn_lease_ttl_seconds = locals.shared("turn_lease_ttl_seconds");
        let absorbed_row_ids = Shared::of(
            world
                .look_up("persistence.sqlite.conversation._store.rules:ABSORBED_ROW_IDS")
                .await?,
        );
        let db_row_snapshot = Shared::of(
            world
                .look_up("persistence.sqlite.conversation._store.rules:DB_ROW_SNAPSHOT")
                .await?,
        );
        let transcript_row_snapshot = Shared::of(world.look_up("persistence.sqlite.conversation._store.transcript_repair:transcript_row_snapshot").await?);
        let prunerowstaleerror = Shared::of(
            world
                .look_up("persistence.sqlite._state.errors:PruneRowStaleError")
                .await?,
        );
        let prunerowunresolvederror = Shared::of(
            world
                .look_up("persistence.sqlite._state.errors:PruneRowUnresolvedError")
                .await?,
        );
        let call_ids = Shared::of(world.closure("persistence.sqlite.conversation._store.prune_rewrite:rewrite_pruned_rows.<locals>._call_ids", &[], rewrite_pruned_rows_call_ids, vec![Param { name: "tool_calls", kind: "", default: None }], &[]));
        let resolve = Shared::of(world.closure("persistence.sqlite.conversation._store.prune_rewrite:rewrite_pruned_rows.<locals>._resolve", &[], rewrite_pruned_rows_resolve, vec![Param { name: "conn", kind: "", default: None }, Param { name: "original", kind: "", default: None }], &[("ABSORBED_ROW_IDS", &absorbed_row_ids), ("DB_ROW_SNAPSHOT", &db_row_snapshot), ("PruneRowStaleError", &prunerowstaleerror), ("PruneRowUnresolvedError", &prunerowunresolvederror), ("_call_ids", &call_ids), ("holder", &holder), ("session_id", &session_id), ("transcript_row_snapshot", &transcript_row_snapshot)]));
        let do_ = world.closure(
            "persistence.sqlite.conversation._store.prune_rewrite:rewrite_pruned_rows.<locals>._do",
            &[],
            rewrite_pruned_rows_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("DB_ROW_SNAPSHOT", &db_row_snapshot),
                ("PruneRowUnresolvedError", &prunerowunresolvederror),
                ("_resolve", &resolve),
                ("changes", &changes),
                ("holder", &holder),
                ("model_config_patch", &model_config_patch),
                ("session_id", &session_id),
                ("transcript_row_snapshot", &transcript_row_snapshot),
                ("turn_lease_holder", &turn_lease_holder),
                ("turn_lease_ttl_seconds", &turn_lease_ttl_seconds),
            ],
        );
        call(
            world,
            "persistence.sqlite.conversation._store.prune_rewrite:_ensure_display_order",
            Args::new([holder.get(), session_id.get()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.prune_rewrite:_execute_transcript_write",
            Args::new([
                holder.get(),
                do_.clone(),
                list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &changes.get()).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let [part_4, part_5] = unpack(world, &thing_3).await?;
                        let _unused = part_4;
                        let replacement = part_5;
                        all_1.push(replacement.clone());
                    }
                    all_1
                }),
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.prune_rewrite:rewrite_pruned_rows.<locals>._call_ids`
fn rewrite_pruned_rows_call_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool_calls = locals.take("tool_calls");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &{
                let first_4 = call(
                    world,
                    "persistence.sqlite.conversation._store.prune_rewrite:_parse_tool_calls",
                    Args::new([tool_calls.clone()]),
                )
                .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    list(vec![])
                }
            })
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let call_ = thing_3;
                all_1.push(
                    if world
                        .is_instance(&call_, &world.name("builtins:dict")?)
                        .await?
                    {
                        world.call(&call_, "get", Args::new([text("id")])).await?
                    } else {
                        Val::None
                    },
                );
            }
            all_1
        }))
    })
}

/// `persistence.sqlite.conversation._store.prune_rewrite:rewrite_pruned_rows.<locals>._resolve`
fn rewrite_pruned_rows_resolve(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let original = locals.take("original");
        let absorbed_row_ids = locals.shared("ABSORBED_ROW_IDS");
        let db_row_snapshot = locals.shared("DB_ROW_SNAPSHOT");
        let prunerowstaleerror = locals.shared("PruneRowStaleError");
        let prunerowunresolvederror = locals.shared("PruneRowUnresolvedError");
        let call_ids = locals.shared("_call_ids");
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let transcript_row_snapshot = locals.shared("transcript_row_snapshot");
        let role = world
            .call(&original, "get", Args::new([text("role")]))
            .await?;
        if (!contains(world, &Val::tuple([text("assistant"), text("tool")]), &role).await?)
            || world
                .is_true(
                    &world
                        .call(&original, "get", Args::new([absorbed_row_ids.get()]))
                        .await?,
                )
                .await?
        {
            return Err(raised(
                world,
                &world
                    .call(
                        &prunerowunresolvederror.get(),
                        "__call__",
                        Args::new([{
                            let mut shown_1 = String::new();
                            shown_1.push_str("a ");
                            shown_1 += &shown(world, &role, ' ', "").await?;
                            shown_1.push_str(" message is not rewritten in place");
                            Val::from(shown_1)
                        }]),
                    )
                    .await?,
            )
            .await);
        }
        let row_id = world
            .call(&original, "get", Args::new([text("_row_id")]))
            .await?;
        let mut ids = Val::None;
        if world
            .is_instance(&row_id, &world.name("builtins:int")?)
            .await?
            && !(world
                .is_instance(&row_id, &world.name("builtins:bool")?)
                .await?)
            && (ordered(world, &row_id, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
        {
            ids = list(vec![row_id.clone()]);
        } else if (equal(world, &role, &text("tool")).await?)
            && world
                .is_true(
                    &world
                        .call(&original, "get", Args::new([text("tool_call_id")]))
                        .await?,
                )
                .await?
        {
            ids = list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT id FROM messages WHERE session_id = ? AND active = 1 AND role = 'tool' AND tool_call_id = ?"), Val::tuple([session_id.get(), item(world, &original, &text("tool_call_id")).await?])])).await?, "fetchall", Args::default()).await?).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let row_2 = thing_4;
                    all_2.push(
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &row_2, &text("id")).await?]),
                        )
                        .await?,
                    );
                }
                all_2
            });
        } else if (equal(world, &role, &text("assistant")).await?)
            && world
                .is_true(
                    &world
                        .call(
                            &call_ids.get(),
                            "__call__",
                            Args::new([world
                                .call(&original, "get", Args::new([text("tool_calls")]))
                                .await?]),
                        )
                        .await?,
                )
                .await?
        {
            let wanted = world
                .call(
                    &call_ids.get(),
                    "__call__",
                    Args::new([world
                        .call(&original, "get", Args::new([text("tool_calls")]))
                        .await?]),
                )
                .await?;
            ids = list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, tool_calls FROM messages WHERE session_id = ? AND active = 1 AND role = 'assistant' AND tool_calls IS NOT NULL"), Val::tuple([session_id.get()])])).await?, "fetchall", Args::default()).await?).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let row_2 = thing_7;
                    if !(equal(
                        world,
                        &world
                            .call(
                                &call_ids.get(),
                                "__call__",
                                Args::new([item(world, &row_2, &text("tool_calls")).await?]),
                            )
                            .await?,
                        &wanted,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_5.push(
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &row_2, &text("id")).await?]),
                        )
                        .await?,
                    );
                }
                all_5
            });
        } else {
            ids = call(
                world,
                "persistence.sqlite.conversation._store.prune_rewrite:_matching_active_ids",
                Args::new([
                    holder.get(),
                    conn.clone(),
                    session_id.get(),
                    original.clone(),
                ]),
            )
            .await?;
        }
        if !equal(
            world,
            &call(world, "builtins:len", Args::new([ids.clone()])).await?,
            &Val::Int(1),
        )
        .await?
        {
            return Err(raised(
                world,
                &world
                    .call(
                        &prunerowunresolvederror.get(),
                        "__call__",
                        Args::new([{
                            let mut shown_8 = String::new();
                            shown_8 += &shown(
                                world,
                                &call(world, "builtins:len", Args::new([ids.clone()])).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_8.push_str(" live rows match a pruned ");
                            shown_8 += &shown(world, &role, ' ', "").await?;
                            shown_8.push_str(" message");
                            Val::from(shown_8)
                        }]),
                    )
                    .await?,
            )
            .await);
        }
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM messages WHERE id = ? AND session_id = ? AND active = 1"), Val::tuple([item(world, &ids, &Val::Int(0)).await?, session_id.get()])])).await?, "fetchone", Args::default()).await?;
        if row.is_none() || (!equal(world, &item(world, &row, &text("role")).await?, &role).await?)
        {
            return Err(raised(
                world,
                &world
                    .call(
                        &prunerowstaleerror.get(),
                        "__call__",
                        Args::new([{
                            let mut shown_9 = String::new();
                            shown_9.push_str("row ");
                            shown_9 +=
                                &shown(world, &item(world, &ids, &Val::Int(0)).await?, ' ', "")
                                    .await?;
                            shown_9.push_str(" no longer holds the pruned ");
                            shown_9 += &shown(world, &role, ' ', "").await?;
                            shown_9.push_str(" message");
                            Val::from(shown_9)
                        }]),
                    )
                    .await?,
            )
            .await);
        }
        let snapshot = world
            .call(&original, "get", Args::new([db_row_snapshot.get()]))
            .await?;
        if world
            .is_instance(&snapshot, &world.name("builtins:str")?)
            .await?
        {
            if !equal(
                world,
                &world
                    .call(
                        &transcript_row_snapshot.get(),
                        "__call__",
                        Args::new([row.clone()]),
                    )
                    .await?,
                &snapshot,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &world
                        .call(
                            &prunerowstaleerror.get(),
                            "__call__",
                            Args::new([{
                                let mut shown_10 = String::new();
                                shown_10.push_str("row ");
                                shown_10 +=
                                    &shown(world, &item(world, &ids, &Val::Int(0)).await?, ' ', "")
                                        .await?;
                                shown_10.push_str(" no longer holds the pruned ");
                                shown_10 += &shown(world, &role, ' ', "").await?;
                                shown_10.push_str(" message");
                                Val::from(shown_10)
                            }]),
                        )
                        .await?,
                )
                .await);
            }
        } else if !equal(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.prune_rewrite:_row_identity",
                Args::new([
                    role.clone(),
                    world
                        .call(&original, "get", Args::new([text("content")]))
                        .await?,
                    world
                        .call(&original, "get", Args::new([text("tool_call_id")]))
                        .await?,
                    call(
                        world,
                        "persistence.sqlite.conversation._store.prune_rewrite:_parse_tool_calls",
                        Args::new([world
                            .call(&original, "get", Args::new([text("tool_calls")]))
                            .await?]),
                    )
                    .await?,
                ]),
            )
            .await?,
            &call(
                world,
                "persistence.sqlite.conversation._store.prune_rewrite:_row_identity",
                Args::new([
                    item(world, &row, &text("role")).await?,
                    call(
                        world,
                        "persistence.sqlite.conversation._store.prune_rewrite:_decode_content",
                        Args::new([item(world, &row, &text("content")).await?]),
                    )
                    .await?,
                    item(world, &row, &text("tool_call_id")).await?,
                    call(
                        world,
                        "persistence.sqlite.conversation._store.prune_rewrite:_parse_tool_calls",
                        Args::new([item(world, &row, &text("tool_calls")).await?]),
                    )
                    .await?,
                ]),
            )
            .await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &world
                    .call(
                        &prunerowstaleerror.get(),
                        "__call__",
                        Args::new([{
                            let mut shown_11 = String::new();
                            shown_11.push_str("row ");
                            shown_11 +=
                                &shown(world, &item(world, &ids, &Val::Int(0)).await?, ' ', "")
                                    .await?;
                            shown_11.push_str(" no longer holds the pruned ");
                            shown_11 += &shown(world, &role, ' ', "").await?;
                            shown_11.push_str(" message");
                            Val::from(shown_11)
                        }]),
                    )
                    .await?,
            )
            .await);
        }
        Ok(row.clone())
    })
}

/// `persistence.sqlite.conversation._store.prune_rewrite:rewrite_pruned_rows.<locals>._do`
fn rewrite_pruned_rows_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let db_row_snapshot = locals.shared("DB_ROW_SNAPSHOT");
        let prunerowunresolvederror = locals.shared("PruneRowUnresolvedError");
        let resolve = locals.shared("_resolve");
        let changes = locals.shared("changes");
        let holder = locals.shared("holder");
        let model_config_patch = locals.shared("model_config_patch");
        let session_id = locals.shared("session_id");
        let transcript_row_snapshot = locals.shared("transcript_row_snapshot");
        let turn_lease_holder = locals.shared("turn_lease_holder");
        let turn_lease_ttl_seconds = locals.shared("turn_lease_ttl_seconds");
        if world.is_true(&turn_lease_holder.get()).await? {
            call(world, "persistence.sqlite.conversation._store.prune_rewrite:_check_transcript_write_guards", Args::new([holder.get(), conn.clone(), session_id.get(), Val::None]).with("turn_lease_holder", turn_lease_holder.get()).with("turn_lease_ttl_seconds", turn_lease_ttl_seconds.get())).await?;
        }
        let patch = Val::Bool(!model_config_patch.get().is_none());
        let patched_model_config = if world.is_true(&patch).await? {
            call(
                world,
                "persistence.sqlite.conversation._store.prune_rewrite:_merge_model_config_json",
                Args::new([
                    holder.get(),
                    conn.clone(),
                    session_id.get(),
                    model_config_patch.get(),
                ])
                .with("on_missing", text("raise")),
            )
            .await?
        } else {
            Val::None
        };
        let updates = list(vec![]);
        let mut replacement = Val::None;
        let mut each_1 = Each::of(world, &changes.get()).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let original = part_3;
            replacement = part_4;
            let row = world
                .call(
                    &resolve.get(),
                    "__call__",
                    Args::new([conn.clone(), original.clone()]),
                )
                .await?;
            let [part_5, part_6] = unpack(
                world,
                &Val::tuple([
                    item(world, &row, &text("role")).await?,
                    item(world, &row, &text("timestamp")).await?,
                ]),
            )
            .await?;
            let role = part_5;
            let timestamp = part_6;
            if !equal(
                world,
                &world
                    .call(&replacement, "get", Args::new([text("role")]))
                    .await?,
                &role,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &world
                        .call(
                            &prunerowunresolvederror.get(),
                            "__call__",
                            Args::new([text("a prune replacement changed the message role")]),
                        )
                        .await?,
                )
                .await);
            }
            let before = call(
                world,
                "persistence.sqlite.conversation._store.prune_rewrite:_message_row_params",
                Args::new([
                    holder.get(),
                    session_id.get(),
                    role.clone(),
                    original.clone(),
                    call(
                        world,
                        "persistence.sqlite.conversation._store.prune_rewrite:_parse_tool_calls",
                        Args::new([world
                            .call(&original, "get", Args::new([text("tool_calls")]))
                            .await?]),
                    )
                    .await?,
                    timestamp.clone(),
                ])
                .with(
                    "keep_reasoning",
                    Val::Bool(equal(world, &role, &text("assistant")).await?),
                ),
            )
            .await?;
            let after = call(
                world,
                "persistence.sqlite.conversation._store.prune_rewrite:_message_row_params",
                Args::new([
                    holder.get(),
                    session_id.get(),
                    role.clone(),
                    replacement.clone(),
                    call(
                        world,
                        "persistence.sqlite.conversation._store.prune_rewrite:_parse_tool_calls",
                        Args::new([world
                            .call(&replacement, "get", Args::new([text("tool_calls")]))
                            .await?]),
                    )
                    .await?,
                    timestamp.clone(),
                ])
                .with(
                    "keep_reasoning",
                    Val::Bool(equal(world, &role, &text("assistant")).await?),
                ),
            )
            .await?;
            let changed = list({
                let mut all_7 = Vec::new();
                let mut each_8 = Each::of(world, &call(world, "builtins:zip", Args::new([world.look_up("persistence.sqlite.conversation._store.prune_rewrite:_MESSAGE_ROW_COLUMNS").await?, before.clone(), after.clone()])).await?).await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let [part_10, part_11, part_12] = unpack(world, &thing_9).await?;
                    let column = part_10;
                    let old = part_11;
                    let new = part_12;
                    if !((!equal(world, &old, &new).await?) && (!contains(world, &world.look_up("persistence.sqlite.conversation._store.prune_rewrite:_PRUNE_FIXED_COLUMNS").await?, &column).await?)) { continue; }
                    all_7.push(column.clone());
                }
                all_7
            });
            if world.is_true(&changed).await? {
                world.call(&updates, "append", Args::new([Val::tuple([call(world, "builtins:int", Args::new([item(world, &row, &text("id")).await?])).await?, changed.clone(), list({ let mut all_13 = Vec::new();
let mut each_14 = Each::of(world, &call(world, "builtins:zip", Args::new([world.look_up("persistence.sqlite.conversation._store.prune_rewrite:_MESSAGE_ROW_COLUMNS").await?, after.clone()])).await?).await?;
while let Some(thing_15) = each_14.next(world).await? {
let [part_16, part_17] = unpack(world, &thing_15).await?;
let column = part_16;
let value = part_17;
if !(contains(world, &changed, &column).await?) { continue; }
all_13.push(value.clone());
}
all_13 }), item(world, &row, &text("display_identity")).await?, if !item(world, &row, &text("display_order")).await?.is_none() { call(world, "builtins:int", Args::new([item(world, &row, &text("display_order")).await?])).await? } else { call(world, "builtins:int", Args::new([item(world, &row, &text("id")).await?])).await? }, replacement.clone()])])).await?;
            }
        }
        let twin_columns = world.call(&text(", "), "join", Args::new([list({ let mut all_18 = Vec::new();
let mut each_19 = Each::of(world, &call(world, "persistence.sqlite.conversation._store.prune_rewrite:_message_column_names", Args::new([holder.get(), conn.clone()])).await?).await?;
while let Some(thing_20) = each_19.next(world).await? {
let c = thing_20;
if !(!contains(world, &Val::tuple([text("id"), text("active"), text("compacted"), text("display_order")]), &c).await?) { continue; }
all_18.push(c.clone());
}
all_18 })])).await?;
        let mut each_21 = Each::of(world, &updates).await?;
        while let Some(thing_22) = each_21.next(world).await? {
            let [part_23, part_24, part_25, part_26, part_27, part_28] =
                unpack(world, &thing_22).await?;
            let row_id = part_23;
            let columns = part_24;
            let values = part_25;
            let identity = part_26;
            let order = part_27;
            replacement = part_28;
            let twin_id = world
                .get(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                {
                                    let mut shown_29 = String::new();
                                    shown_29.push_str("INSERT INTO messages (");
                                    shown_29 += &shown(world, &twin_columns, ' ', "").await?;
                                    shown_29.push_str(", active, compacted) SELECT ");
                                    shown_29 += &shown(world, &twin_columns, ' ', "").await?;
                                    shown_29.push_str(", 0, 1 FROM messages WHERE id = ?");
                                    Val::from(shown_29)
                                },
                                Val::tuple([row_id.clone()]),
                            ]),
                        )
                        .await?,
                    "lastrowid",
                )
                .await?;
            let peers = if !identity.is_none() {
                world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, display_order FROM messages WHERE session_id = ? AND id <> ? AND display_identity = ? AND (active = 1 OR compacted = 1)"), Val::tuple([session_id.get(), row_id.clone(), identity.clone()])])).await?, "fetchall", Args::default()).await?
            } else {
                list(vec![Val::tuple([twin_id.clone(), order.clone()])])
            };
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        {
                            let mut shown_30 = String::new();
                            shown_30.push_str("UPDATE messages SET ");
                            shown_30 += &shown(
                                world,
                                &world
                                    .call(
                                        &text(", "),
                                        "join",
                                        Args::new([list({
                                            let mut all_31 = Vec::new();
                                            let mut each_32 = Each::of(world, &columns).await?;
                                            while let Some(thing_33) = each_32.next(world).await? {
                                                let column = thing_33;
                                                all_31.push({
                                                    let mut shown_34 = String::new();
                                                    shown_34 +=
                                                        &shown(world, &column, ' ', "").await?;
                                                    shown_34.push_str(" = ?");
                                                    Val::from(shown_34)
                                                });
                                            }
                                            all_31
                                        })]),
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_30.push_str(" WHERE id = ?");
                            Val::from(shown_30)
                        },
                        list({
                            let mut all_35 = Vec::new();
                            all_35.extend(world.items(&values).await?);
                            all_35.push(row_id.clone());
                            all_35
                        }),
                    ]),
                )
                .await?;
            world.call(&conn, "executemany", Args::new([text("UPDATE messages SET display_identity = ?, display_order = ? WHERE id = ?"), list({ let mut all_36 = Vec::new();
let mut each_37 = Each::of(world, &peers).await?;
while let Some(thing_38) = each_37.next(world).await? {
let [part_39, part_40] = unpack(world, &thing_38).await?;
let peer_id = part_39;
let peer_order = part_40;
all_36.push(Val::tuple([identity.clone(), if peer_order.is_none() { order.clone() } else { peer_order.clone() }, peer_id.clone()]));
}
all_36 })])).await?;
            let live = world.call(&world.call(&conn, "execute", Args::new([text("SELECT role, content, timestamp, tool_call_id, tool_calls, tool_name, display_kind, display_metadata, api_content FROM messages WHERE id = ?"), Val::tuple([row_id.clone()])])).await?, "fetchone", Args::default()).await?;
            world.call(&conn, "execute", Args::new([text("UPDATE messages SET display_identity = ?, display_order = ? WHERE id = ?"), Val::tuple([call(world, "persistence.sqlite.conversation._store.prune_rewrite:_display_identity", Args::new([call(world, "persistence.sqlite.conversation._store.prune_rewrite:_display_dedupe_key", Args::new([holder.get(), live.clone()])).await?])).await?, order.clone(), row_id.clone()])])).await?;
            let final_row = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT * FROM messages WHERE id = ?"),
                                Val::tuple([row_id.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            let new_41 = world
                .call(
                    &transcript_row_snapshot.get(),
                    "__call__",
                    Args::new([final_row.clone()]),
                )
                .await?;
            put_item(world, &replacement, &db_row_snapshot.get(), new_41).await?;
        }
        if world.is_true(&patch).await? {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("UPDATE sessions SET model_config = ? WHERE id = ?"),
                        Val::tuple([patched_model_config.clone(), session_id.get()]),
                    ]),
                )
                .await?;
        }
        call(world, "builtins:len", Args::new([updates.clone()])).await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.prune_rewrite:rewritten_held_row_ids",
        rewritten_held_row_ids
    ),
    code!(
        "persistence.sqlite.conversation._store.prune_rewrite:rewritten_held_row_ids.<locals>.<lambda>",
        rewritten_held_row_ids_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.prune_rewrite:held_row_mismatches",
        held_row_mismatches
    ),
    code!(
        "persistence.sqlite.conversation._store.prune_rewrite:held_row_mismatches.<locals>._exact_id",
        held_row_mismatches_exact_id
    ),
    code!(
        "persistence.sqlite.conversation._store.prune_rewrite:rewrite_pruned_rows",
        rewrite_pruned_rows
    ),
    code!(
        "persistence.sqlite.conversation._store.prune_rewrite:rewrite_pruned_rows.<locals>._call_ids",
        rewrite_pruned_rows_call_ids
    ),
    code!(
        "persistence.sqlite.conversation._store.prune_rewrite:rewrite_pruned_rows.<locals>._resolve",
        rewrite_pruned_rows_resolve
    ),
    code!(
        "persistence.sqlite.conversation._store.prune_rewrite:rewrite_pruned_rows.<locals>._do",
        rewrite_pruned_rows_do
    ),
];
