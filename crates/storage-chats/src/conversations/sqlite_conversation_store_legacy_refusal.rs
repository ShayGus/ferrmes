//! `persistence.sqlite.conversation._store.legacy_refusal` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.legacy_refusal:_discover_sql`
fn discover_sql(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sources = world.call(&text(", "), "join", Args::new([list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.look_up("persistence.sqlite.conversation._store.legacy_refusal:_NON_CHAT_SOURCES").await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let source = thing_3;
all_1.push({ let mut shown_4 = String::new();
shown_4.push_str("'");
shown_4 += &shown(world, &source, ' ', "").await?;
shown_4.push_str("'");
Val::from(shown_4) });
}
all_1 })])).await?;
        Ok({
            let mut shown_5 = String::new();
            shown_5.push_str("\nSELECT s.id, (SELECT CASE WHEN m.display_kind = 'failed_turn' THEN COALESCE(m.display_metadata, '') END\n              FROM messages m INDEXED BY idx_messages_session_id\n              WHERE m.session_id = s.id AND m.active = 1 AND m.role = 'assistant'\n                AND (m.display_kind = 'failed_turn'\n                     OR (COALESCE(m.display_kind, '') = '' AND COALESCE(m.tool_calls, '') IN ('', '[]')))\n              ORDER BY m.id DESC LIMIT 1) AS boundary\nFROM sessions s\nWHERE s.id > ? AND s.source NOT IN (");
            shown_5 += &shown(world, &sources, ' ', "").await?;
            shown_5.push_str(")\n  AND ");
            shown_5 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.legacy_refusal:_sql_json_extract",
                    Args::new([text("s.model_config"), text("$._delegate_from")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_5.push_str(" IS NULL AND NOT ");
            shown_5 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.legacy_refusal:_ephemeral_child_sql",
                    Args::new([text("s")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_5.push_str("\nORDER BY s.id LIMIT ?");
            Val::from(shown_5)
        })
    })
}

/// `persistence.sqlite.conversation._store.legacy_refusal:_meta`
fn meta(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let key = locals.take("key");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key = ?"),
                            Val::tuple([key.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        Ok(if row.is_none() {
            Val::None
        } else {
            item(world, &row, &Val::Int(0)).await?
        })
    })
}

/// `persistence.sqlite.conversation._store.legacy_refusal:_set_meta`
fn set_meta(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let key = locals.take("key");
        let value = locals.take("value");
        world.call(&conn, "execute", Args::new([text("INSERT INTO state_meta (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value"), Val::tuple([key.clone(), value.clone()])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.legacy_refusal:_is_refusal_boundary`
fn is_refusal_boundary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let decode_display_metadata = world
            .look_up("persistence.sqlite.conversation._store.messages:_decode_display_metadata")
            .await?;
        if (!equal(
            world,
            &item(world, &row, &text("role")).await?,
            &text("assistant"),
        )
        .await?)
            || (!equal(
                world,
                &item(world, &row, &text("display_kind")).await?,
                &text("failed_turn"),
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let surface = world
            .call(
                &{
                    let first_1 = world
                        .call(
                            &decode_display_metadata,
                            "__call__",
                            Args::new([item(world, &row, &text("display_metadata")).await?]),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                },
                "get",
                Args::new([text("error_surface")]),
            )
            .await?;
        Ok({
            let first_2 = Val::Bool(
                world
                    .is_instance(&surface, &world.name("builtins:dict")?)
                    .await?,
            );
            if world.is_true(&first_2).await? {
                Val::Bool(
                    equal(
                        world,
                        &world
                            .call(&surface, "get", Args::new([text("code")]))
                            .await?,
                        &world
                            .look_up("persistence.sqlite.conversation._store.legacy_refusal:_CODE")
                            .await?,
                    )
                    .await?,
                )
            } else {
                first_2
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.legacy_refusal:_is_final_reply`
fn is_final_reply(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        Ok(Val::Bool(
            (equal(
                world,
                &item(world, &row, &text("role")).await?,
                &text("assistant"),
            )
            .await?)
                && !(world
                    .is_true(&item(world, &row, &text("display_kind")).await?)
                    .await?)
                && (contains(
                    world,
                    &Val::tuple([Val::None, text(""), text("[]")]),
                    &item(world, &row, &text("tool_calls")).await?,
                )
                .await?),
        ))
    })
}

/// `persistence.sqlite.conversation._store.legacy_refusal:_continued_parent_sql`
fn continued_parent_sql(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(world, Op::Add, &text("SELECT p.id FROM sessions c JOIN sessions p ON p.id = c.parent_session_id WHERE c.id = ? AND p.end_reason = 'compression'\n"), &call(world, "persistence.sqlite.conversation._store.legacy_refusal:_non_continuation_child_sql", Args::new([text("c."), text("p.id")])).await?).await
    })
}

/// `persistence.sqlite.conversation._store.legacy_refusal:_compaction_holds_refusal`
fn compaction_holds_refusal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let mut rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT role, display_kind, display_metadata FROM messages WHERE session_id = ? AND active = 0 AND display_kind = 'failed_turn'"), Val::tuple([session_id.clone()])])).await?, "fetchall", Args::default()).await?;
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &rows).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let r = thing_4;
                if world.is_true(&call(world, "persistence.sqlite.conversation._store.legacy_refusal:_is_refusal_boundary", Args::new([r.clone()])).await?).await? {
found_1 = true;
break 'search_2;
}
            }
            found_1
        } {
            return Ok(Val::Bool(true));
        }
        let continued_parent_sql = call(
            world,
            "persistence.sqlite.conversation._store.legacy_refusal:_continued_parent_sql",
            Args::default(),
        )
        .await?;
        let [part_5, part_6] = unpack(
            world,
            &Val::tuple([
                session_id.clone(),
                set(world, vec![session_id.clone()]).await?,
            ]),
        )
        .await?;
        let mut current = part_5;
        let seen = part_6;
        loop {
            let row = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                continued_parent_sql.clone(),
                                Val::tuple([current.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            let parent = if world.is_true(&row).await? {
                item(world, &row, &Val::Int(0)).await?
            } else {
                Val::None
            };
            if !world.is_true(&parent).await? || (contains(world, &seen, &parent).await?) {
                return Ok(Val::Bool(false));
            }
            rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT role, display_kind, display_metadata FROM messages WHERE session_id = ? AND display_kind = 'failed_turn'"), Val::tuple([parent.clone()])])).await?, "fetchall", Args::default()).await?;
            if {
                let mut found_7 = false;
                let mut each_9 = Each::of(world, &rows).await?;
                'search_8: while let Some(thing_10) = each_9.next(world).await? {
                    let r = thing_10;
                    if world.is_true(&call(world, "persistence.sqlite.conversation._store.legacy_refusal:_is_refusal_boundary", Args::new([r.clone()])).await?).await? {
found_7 = true;
break 'search_8;
}
                }
                found_7
            } {
                return Ok(Val::Bool(true));
            }
            world
                .call(&seen, "add", Args::new([parent.clone()]))
                .await?;
            current = parent.clone();
        }
    })
}

/// `persistence.sqlite.conversation._store.legacy_refusal:_locked_tail`
fn locked_tail(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let is_compaction_summary_message = world
            .look_up("session_rules.turns:is_compaction_summary_message")
            .await?;
        let user_originated_turn_view = world
            .look_up("session_rules.turns:user_originated_turn_view")
            .await?;
        let decode_content = world
            .look_up("persistence.sqlite.conversation._store.messages:_decode_content")
            .await?;
        let decode_display_metadata = world
            .look_up("persistence.sqlite.conversation._store.messages:_decode_display_metadata")
            .await?;
        let last_boundary = call(world, "builtins:max", Args::new([list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &call(world, "builtins:enumerate", Args::new([rows.clone()])).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let [part_4, part_5] = unpack(world, &thing_3).await?;
let i = part_4;
let r = part_5;
if !((equal(world, &item(world, &r, &text("display_kind")).await?, &text("failed_turn")).await?) || world.is_true(&call(world, "persistence.sqlite.conversation._store.legacy_refusal:_is_final_reply", Args::new([r.clone()])).await?).await?) { continue; }
all_1.push(i.clone());
}
all_1 })]).with("default", Val::Int(-1))).await?;
        if (ordered(world, &last_boundary, &Val::Int(0), std::cmp::Ordering::is_lt).await?) || !(world.is_true(&call(world, "persistence.sqlite.conversation._store.legacy_refusal:_is_refusal_boundary", Args::new([item(world, &rows, &last_boundary).await?])).await?).await?) {
return Ok(Val::None);
}
        let start = op(world, Op::Add, &Val::Int(1), &call(world, "builtins:max", Args::new([list({ let mut all_6 = Vec::new();
let mut each_7 = Each::of(world, &call(world, "builtins:enumerate", Args::new([item(world, &rows, &slice(world, Val::None, last_boundary.clone(), Val::None).await?).await?])).await?).await?;
while let Some(thing_8) = each_7.next(world).await? {
let [part_9, part_10] = unpack(world, &thing_8).await?;
let i = part_9;
let r = part_10;
if !(world.is_true(&call(world, "persistence.sqlite.conversation._store.legacy_refusal:_is_final_reply", Args::new([r.clone()])).await?).await?) { continue; }
all_6.push(i.clone());
}
all_6 })]).with("default", Val::Int(-1))).await?).await?;
        if !world.is_true(&start).await? && {
            let mut found_11 = false;
            let mut each_13 = Each::of(
                world,
                &item(
                    world,
                    &rows,
                    &slice(world, Val::None, last_boundary.clone(), Val::None).await?,
                )
                .await?,
            )
            .await?;
            'search_12: while let Some(thing_14) = each_13.next(world).await? {
                let r = thing_14;
                if equal(world, &item(world, &r, &text("role")).await?, &text("tool")).await? {
                    found_11 = true;
                    break 'search_12;
                }
            }
            found_11
        } {
            return Ok(Val::None);
        }
        let [part_15, part_16] = unpack(world, &Val::tuple([list(vec![]), list(vec![])])).await?;
        let turns = part_15;
        let mut current = part_16;
        let mut each_17 = Each::of(
            world,
            &item(
                world,
                &rows,
                &slice(
                    world,
                    start.clone(),
                    op(world, Op::Add, &last_boundary, &Val::Int(1)).await?,
                    Val::None,
                )
                .await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_18) = each_17.next(world).await? {
            let row = thing_18;
            world
                .call(&current, "append", Args::new([row.clone()]))
                .await?;
            if equal(
                world,
                &item(world, &row, &text("display_kind")).await?,
                &text("failed_turn"),
            )
            .await?
            {
                world
                    .call(&turns, "append", Args::new([current.clone()]))
                    .await?;
                current = list(vec![]);
            }
        }
        let first = {
            let mut found_19 = None;
            let mut each_21 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([turns.clone()])).await?,
            )
            .await?;
            'search_20: while let Some(thing_22) = each_21.next(world).await? {
                let [part_23, part_24] = unpack(world, &thing_22).await?;
                let i = part_23;
                let turn_2 = part_24;
                if !(world.is_true(&call(world, "persistence.sqlite.conversation._store.legacy_refusal:_is_refusal_boundary", Args::new([item(world, &turn_2, &Val::Int(-1)).await?])).await?).await?) { continue; }
                found_19 = Some(i.clone());
                break 'search_20;
            }
            match found_19 {
                Some(found_19) => found_19,
                None => Val::None,
            }
        };
        let locked = item(
            world,
            &turns,
            &slice(world, first.clone(), Val::None, Val::None).await?,
        )
        .await?;
        if {
            let mut found_25 = false;
            let mut each_27 = Each::of(world, &locked).await?;
            'search_26: while let Some(thing_28) = each_27.next(world).await? {
                let turn_2 = thing_28;
                if !(world.is_true(&call(world, "persistence.sqlite.conversation._store.legacy_refusal:_is_refusal_boundary", Args::new([item(world, &turn_2, &Val::Int(-1)).await?])).await?).await?) {
found_25 = true;
break 'search_26;
}
            }
            found_25
        } {
            return Ok(Val::None);
        }
        let plan = list(vec![]);
        let mut each_29 = Each::of(world, &locked).await?;
        while let Some(thing_30) = each_29.next(world).await? {
            let turn = thing_30;
            let head = item(world, &turn, &Val::Int(0)).await?;
            if (!equal(
                world,
                &item(world, &head, &text("role")).await?,
                &text("user"),
            )
            .await?)
                || world
                    .is_true(&item(world, &head, &text("_compressed_summary")).await?)
                    .await?
                || world
                    .is_true(
                        &world
                            .call(
                                &is_compaction_summary_message,
                                "__call__",
                                Args::new([{
                                    let new_31 = NewDict::default();
                                    new_31.put(text("role"), text("user"));
                                    new_31.put(
                                        text("content"),
                                        world
                                            .call(
                                                &decode_content,
                                                "__call__",
                                                Args::new([
                                                    item(world, &head, &text("content")).await?
                                                ]),
                                            )
                                            .await?,
                                    );
                                    new_31.done()
                                }]),
                            )
                            .await?,
                    )
                    .await?
            {
                return Ok(Val::None);
            }
            let view = {
                let new_32 = NewDict::default();
                new_32.put(text("role"), text("user"));
                new_32.put(
                    text("content"),
                    world
                        .call(
                            &decode_content,
                            "__call__",
                            Args::new([item(world, &head, &text("content")).await?]),
                        )
                        .await?,
                );
                new_32.put(
                    text("display_kind"),
                    item(world, &head, &text("display_kind")).await?,
                );
                new_32.put(
                    text("display_metadata"),
                    world
                        .call(
                            &decode_display_metadata,
                            "__call__",
                            Args::new([item(world, &head, &text("display_metadata")).await?]),
                        )
                        .await?,
                );
                new_32.done()
            };
            let shown_ = if !world
                .call(
                    &user_originated_turn_view,
                    "__call__",
                    Args::new([view.clone()]),
                )
                .await?
                .is_none()
            {
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &head, &text("id")).await?]),
                )
                .await?
            } else {
                Val::None
            };
            world
                .call(
                    &plan,
                    "append",
                    Args::new([Val::tuple([
                        shown_.clone(),
                        list({
                            let mut all_33 = Vec::new();
                            let mut each_34 = Each::of(world, &turn).await?;
                            while let Some(thing_35) = each_34.next(world).await? {
                                let r = thing_35;
                                all_33.push(
                                    call(
                                        world,
                                        "builtins:int",
                                        Args::new([item(world, &r, &text("id")).await?]),
                                    )
                                    .await?,
                                );
                            }
                            all_33
                        }),
                    ])]),
                )
                .await?;
        }
        Ok(plan.clone())
    })
}

/// `persistence.sqlite.conversation._store.legacy_refusal:_repair_session`
fn repair_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let notice = locals.take("notice");
        let sessioncompressioninprogresserror = world
            .look_up("persistence.sqlite._state.errors:SessionCompressionInProgressError")
            .await?;
        let sessionturnleaselosterror = world
            .look_up("persistence.sqlite._state.errors:SessionTurnLeaseLostError")
            .await?;
        let active_transcript_counts = world
            .look_up("persistence.sqlite.conversation._store.messages:_active_transcript_counts")
            .await?;
        let check_transcript_write_guards = world
            .look_up(
                "persistence.sqlite.conversation._store.messages:_check_transcript_write_guards",
            )
            .await?;
        let decode_display_metadata = world
            .look_up("persistence.sqlite.conversation._store.messages:_decode_display_metadata")
            .await?;
        let encode_display_metadata = world
            .look_up("persistence.sqlite.conversation._store.messages:_encode_display_metadata")
            .await?;
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT end_reason FROM sessions WHERE id = ?"),
                            Val::tuple([session_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none() || (equal(world, &item(world, &row, &Val::Int(0)).await?, &text("compression")).await?) || world.is_true(&call(world, "persistence.sqlite.conversation._store.legacy_refusal:_compaction_holds_refusal", Args::new([conn.clone(), session_id.clone()])).await?).await? {
return Ok(text("skipped"));
}
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, role, content, tool_calls, display_kind, display_metadata, _compressed_summary FROM messages WHERE session_id = ? AND active = 1 AND role NOT IN ('session_meta', 'system') ORDER BY id"), Val::tuple([session_id.clone()])])).await?, "fetchall", Args::default()).await?;
        let plan = call(
            world,
            "persistence.sqlite.conversation._store.legacy_refusal:_locked_tail",
            Args::new([rows.clone()]),
        )
        .await?;
        if !world.is_true(&plan).await? {
            return Ok(text("skipped"));
        }
        let mut done_1 = block(async {
            world
                .call(
                    &check_transcript_write_guards,
                    "__call__",
                    Args::new([holder.clone(), conn.clone(), session_id.clone(), Val::None])
                        .with("reject_active_turn_lease", Val::Bool(true))
                        .with("reject_active_compression_lock", Val::Bool(true)),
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
                    sessionturnleaselosterror.clone(),
                    sessioncompressioninprogresserror.clone(),
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(text("deferred")));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut each_3 = Each::of(world, &plan).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let user_row_id = part_5;
            let turn_ids = part_6;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        {
                            let mut shown_7 = String::new();
                            shown_7.push_str("UPDATE messages SET active = 0 WHERE id IN (");
                            shown_7 += &shown(
                                world,
                                &world
                                    .call(
                                        &text(","),
                                        "join",
                                        Args::new([list({
                                            let mut all_8 = Vec::new();
                                            let mut each_9 = Each::of(world, &turn_ids).await?;
                                            while let Some(thing_10) = each_9.next(world).await? {
                                                let _unused = thing_10;
                                                all_8.push(text("?"));
                                            }
                                            all_8
                                        })]),
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_7.push_str(")");
                            Val::from(shown_7)
                        },
                        turn_ids.clone(),
                    ]),
                )
                .await?;
            if user_row_id.is_none() {
                continue;
            }
            let meta = {
                let first_11 = world.call(&decode_display_metadata, "__call__", Args::new([item(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT display_metadata FROM messages WHERE id = ?"), Val::tuple([user_row_id.clone()])])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?])).await?;
                if world.is_true(&first_11).await? {
                    first_11
                } else {
                    NewDict::default().done()
                }
            };
            let new_13 = {
                let new_12 = NewDict::default();
                new_12.put(text("notice"), notice.clone());
                new_12.done()
            };
            put_item(world, &meta, &world.look_up("persistence.sqlite.conversation._store.legacy_refusal:CONTENT_REFUSED_METADATA_KEY").await?, new_13).await?;
            world.call(&conn, "execute", Args::new([text("UPDATE messages SET compacted = 1, display_kind = ?, display_metadata = ? WHERE id = ?"), Val::tuple([world.look_up("persistence.sqlite.conversation._store.legacy_refusal:CONTENT_REFUSED_DISPLAY_KIND").await?, world.call(&encode_display_metadata, "__call__", Args::new([meta.clone()])).await?, user_row_id.clone()])])).await?;
        }
        let [part_14, part_15] = unpack(
            world,
            &world
                .call(
                    &active_transcript_counts,
                    "__call__",
                    Args::new([conn.clone(), session_id.clone()]),
                )
                .await?,
        )
        .await?;
        let message_count = part_14;
        let tool_call_count = part_15;
        world.call(&conn, "execute", Args::new([text("UPDATE sessions SET message_count = ?, tool_call_count = ?, rewind_count = COALESCE(rewind_count, 0) + 1 WHERE id = ?"), Val::tuple([message_count.clone(), tool_call_count.clone(), session_id.clone()])])).await?;
        Ok(text("repaired"))
    })
}

/// `persistence.sqlite.conversation._store.legacy_refusal:_discover`
fn discover(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut cursor = locals.take("cursor");
        let deadline = locals.take("deadline");
        let mut found = list(vec![]);
        loop {
            let rows = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.legacy_refusal:_DISCOVER_SQL").await?, Val::tuple([cursor.clone(), world.look_up("persistence.sqlite.conversation._store.legacy_refusal:_DISCOVER_BATCH").await?])])).await?, "fetchall", Args::default()).await?;
            found = change(world, Op::Add, &found, &list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &rows).await?;
while let Some(thing_3) = each_2.next(world).await? {
let r = thing_3;
if !((!item(world, &r, &Val::Int(1)).await?.is_none()) && (contains(world, &item(world, &r, &Val::Int(1)).await?, &world.look_up("persistence.sqlite.conversation._store.legacy_refusal:_CODE").await?).await?)) { continue; }
all_1.push(item(world, &r, &Val::Int(0)).await?);
}
all_1 })).await?;
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([rows.clone()])).await?,
                &world
                    .look_up(
                        "persistence.sqlite.conversation._store.legacy_refusal:_DISCOVER_BATCH",
                    )
                    .await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                return Ok(Val::tuple([
                    found.clone(),
                    if !world.is_true(&rows).await? {
                        cursor.clone()
                    } else {
                        item(
                            world,
                            &item(world, &rows, &Val::Int(-1)).await?,
                            &Val::Int(0),
                        )
                        .await?
                    },
                    Val::Bool(true),
                ]));
            }
            cursor = item(
                world,
                &item(world, &rows, &Val::Int(-1)).await?,
                &Val::Int(0),
            )
            .await?;
            if ordered(
                world,
                &call(world, "time:monotonic", Args::default()).await?,
                &deadline,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                return Ok(Val::tuple([
                    found.clone(),
                    cursor.clone(),
                    Val::Bool(false),
                ]));
            }
        }
    })
}

/// `persistence.sqlite.conversation._store.legacy_refusal:_write_txn`
fn write_txn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        world
            .call(&conn, "execute", Args::new([text("BEGIN IMMEDIATE")]))
            .await?;
        let mut done_1 = block(async {
            locals.give(Val::None).await?;
            world
                .call(&conn, "execute", Args::new([text("COMMIT")]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:BaseException")?).await? {
                done_1 = block(async {
                    if world
                        .is_true(&world.get(&conn, "in_transaction").await?)
                        .await?
                    {
                        world
                            .call(&conn, "execute", Args::new([text("ROLLBACK")]))
                            .await?;
                    }
                    return Err(error_2.clone());
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.legacy_refusal:_pending`
fn pending(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        call(
            world,
            "json:loads",
            Args::new([{
                let first_1 = call(
                    world,
                    "persistence.sqlite.conversation._store.legacy_refusal:_meta",
                    Args::new([
                        conn.clone(),
                        world
                            .look_up(
                                "persistence.sqlite.conversation._store.legacy_refusal:_PENDING",
                            )
                            .await?,
                    ]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("[]")
                }
            }]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.legacy_refusal:repair_legacy_refused_turns`
fn repair_legacy_refused_turns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let counts = {
            let new_1 = NewDict::default();
            new_1.put(text("repaired"), Val::Int(0));
            new_1.put(text("skipped"), Val::Int(0));
            new_1.put(text("deferred"), Val::Int(0));
            new_1.done()
        };
        if !call(world, "persistence.sqlite.conversation._store.legacy_refusal:_meta", Args::new([conn.clone(), world.look_up("persistence.sqlite.conversation._store.legacy_refusal:LEGACY_REFUSAL_REPAIR_DONE").await?])).await?.is_none() {
return Ok(counts.clone());
}
        let started = call(world, "time:monotonic", Args::default()).await?;
        let mut cursor = {
            let first_2 = call(
                world,
                "persistence.sqlite.conversation._store.legacy_refusal:_meta",
                Args::new([
                    conn.clone(),
                    world
                        .look_up(
                            "persistence.sqlite.conversation._store.legacy_refusal:_SCAN_CURSOR",
                        )
                        .await?,
                ]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                text("")
            }
        };
        let mut complete = Val::Bool(
            !call(
                world,
                "persistence.sqlite.conversation._store.legacy_refusal:_meta",
                Args::new([
                    conn.clone(),
                    world
                        .look_up(
                            "persistence.sqlite.conversation._store.legacy_refusal:_SCAN_COMPLETE",
                        )
                        .await?,
                ]),
            )
            .await?
            .is_none(),
        );
        let mut found = list(vec![]);
        if !world.is_true(&complete).await? {
            let [part_3, part_4, part_5] = unpack(world, &call(world, "persistence.sqlite.conversation._store.legacy_refusal:_discover", Args::new([conn.clone(), cursor.clone(), op(world, Op::Add, &started, &world.look_up("persistence.sqlite.conversation._store.legacy_refusal:_SCAN_BUDGET_S").await?).await?])).await?).await?;
            found = part_3;
            cursor = part_4;
            complete = part_5;
        }
        let queue = call(world, "builtins:list", Args::new([world.call(&world.name("builtins:dict")?, "fromkeys", Args::new([list({ let mut all_6 = Vec::new();
all_6.extend(world.items(&call(world, "persistence.sqlite.conversation._store.legacy_refusal:_pending", Args::new([conn.clone()])).await?).await?);
all_6.extend(world.items(&found).await?);
all_6 })])).await?])).await?;
        let handled = call(world, "builtins:set", Args::default()).await?;
        let mut keep = list(vec![]);
        let mut outcome = Val::None;
        let mut each_7 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([queue.clone()])).await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10] = unpack(world, &thing_8).await?;
            let index = part_9;
            let session_id = part_10;
            if world.is_true(&index).await? && (ordered(world, &call(world, "time:monotonic", Args::default()).await?, &op(world, Op::Add, &started, &world.look_up("persistence.sqlite.conversation._store.legacy_refusal:_SCAN_BUDGET_S").await?).await?, std::cmp::Ordering::is_ge).await?) {
keep = change(world, Op::Add, &keep, &item(world, &queue, &slice(world, index.clone(), Val::None, Val::None).await?).await?).await?;
break;
}
            let scope_11 = call(
                world,
                "persistence.sqlite.conversation._store.legacy_refusal:_write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
            enter(world, &scope_11).await?;
            let done_12 = block(async {
outcome = call(world, "persistence.sqlite.conversation._store.legacy_refusal:_repair_session", Args::new([holder.clone(), conn.clone(), session_id.clone(), world.look_up("persistence.sqlite.conversation._store.legacy_refusal:CONTENT_REFUSED_NOTICE").await?])).await?;
Ok(Flow::Next)
}).await;
            leave(world, &scope_11, done_12).await?;
            let own_13 = counts.clone();
            let index_14 = outcome.clone();
            let new = change(
                world,
                Op::Add,
                &item(world, &own_13, &index_14).await?,
                &Val::Int(1),
            )
            .await?;
            put_item(world, &own_13, &index_14, new).await?;
            world
                .call(&handled, "add", Args::new([session_id.clone()]))
                .await?;
            if equal(world, &outcome, &text("deferred")).await? {
                world
                    .call(&keep, "append", Args::new([session_id.clone()]))
                    .await?;
            }
        }
        let scope_15 = call(
            world,
            "persistence.sqlite.conversation._store.legacy_refusal:_write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_15).await?;
        let done_16 = block(async {
if call(world, "persistence.sqlite.conversation._store.legacy_refusal:_meta", Args::new([conn.clone(), world.look_up("persistence.sqlite.conversation._store.legacy_refusal:LEGACY_REFUSAL_REPAIR_DONE").await?])).await?.is_none() {
let stored = list({ let mut all_17 = Vec::new();
let mut each_18 = Each::of(world, &call(world, "persistence.sqlite.conversation._store.legacy_refusal:_pending", Args::new([conn.clone()])).await?).await?;
while let Some(thing_19) = each_18.next(world).await? {
let sid = thing_19;
if !((!contains(world, &handled, &sid).await?) && (!contains(world, &keep, &sid).await?)) { continue; }
all_17.push(sid.clone());
}
all_17 });
let remaining = call(world, "builtins:list", Args::new([world.call(&world.name("builtins:dict")?, "fromkeys", Args::new([list({ let mut all_20 = Vec::new();
all_20.extend(world.items(&stored).await?);
all_20.extend(world.items(&keep).await?);
all_20 })])).await?])).await?;
complete = { let first_21 = complete.clone();
if world.is_true(&first_21).await? { first_21 } else { Val::Bool(!call(world, "persistence.sqlite.conversation._store.legacy_refusal:_meta", Args::new([conn.clone(), world.look_up("persistence.sqlite.conversation._store.legacy_refusal:_SCAN_COMPLETE").await?])).await?.is_none()) } };
if world.is_true(&complete).await? && !world.is_true(&remaining).await? {
call(world, "persistence.sqlite.conversation._store.legacy_refusal:_set_meta", Args::new([conn.clone(), world.look_up("persistence.sqlite.conversation._store.legacy_refusal:LEGACY_REFUSAL_REPAIR_DONE").await?, text("1")])).await?;
world.call(&conn, "execute", Args::new([text("DELETE FROM state_meta WHERE key IN (?, ?, ?)"), Val::tuple([world.look_up("persistence.sqlite.conversation._store.legacy_refusal:_SCAN_CURSOR").await?, world.look_up("persistence.sqlite.conversation._store.legacy_refusal:_SCAN_COMPLETE").await?, world.look_up("persistence.sqlite.conversation._store.legacy_refusal:_PENDING").await?])])).await?;
}
else {
call(world, "persistence.sqlite.conversation._store.legacy_refusal:_set_meta", Args::new([conn.clone(), world.look_up("persistence.sqlite.conversation._store.legacy_refusal:_SCAN_CURSOR").await?, call(world, "builtins:max", Args::new([cursor.clone(), { let first_22 = call(world, "persistence.sqlite.conversation._store.legacy_refusal:_meta", Args::new([conn.clone(), world.look_up("persistence.sqlite.conversation._store.legacy_refusal:_SCAN_CURSOR").await?])).await?;
if world.is_true(&first_22).await? { first_22 } else { text("") } }])).await?])).await?;
if world.is_true(&complete).await? {
call(world, "persistence.sqlite.conversation._store.legacy_refusal:_set_meta", Args::new([conn.clone(), world.look_up("persistence.sqlite.conversation._store.legacy_refusal:_SCAN_COMPLETE").await?, text("1")])).await?;
}
call(world, "persistence.sqlite.conversation._store.legacy_refusal:_set_meta", Args::new([conn.clone(), world.look_up("persistence.sqlite.conversation._store.legacy_refusal:_PENDING").await?, call(world, "json:dumps", Args::new([remaining.clone()])).await?])).await?;
}
}
Ok(Flow::Next)
}).await;
        leave(world, &scope_15, done_16).await?;
        if world
            .is_true(&item(world, &counts, &text("repaired")).await?)
            .await?
            || world
                .is_true(&item(world, &counts, &text("deferred")).await?)
                .await?
        {
            world.call(&world.look_up("persistence.sqlite.conversation._store.legacy_refusal:logger").await?, "info", Args::new([text("Legacy safety-refusal repair: %(repaired)d chat(s) unlocked, %(skipped)d left as-is, %(deferred)d deferred (busy)"), counts.clone()])).await?;
        }
        Ok(counts.clone())
    })
}

/// `persistence.sqlite.conversation._store.legacy_refusal:advance_legacy_refusal_repair`
fn advance_legacy_refusal_repair(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let mut done_1 = block(async {
            call(
                world,
                "persistence.sqlite.conversation._store.legacy_refusal:repair_legacy_refused_turns",
                Args::new([holder.clone(), conn.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
world.call(&world.look_up("persistence.sqlite.conversation._store.legacy_refusal:logger").await?, "warning", Args::new([text("Legacy safety-refusal repair skipped this open; it retries on the next one")]).with("exc_info", error_2.clone())).await?;
Ok(Flow::Next)
}).await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.legacy_refusal:_discover_sql",
        discover_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.legacy_refusal:_meta",
        meta
    ),
    code!(
        "persistence.sqlite.conversation._store.legacy_refusal:_set_meta",
        set_meta
    ),
    code!(
        "persistence.sqlite.conversation._store.legacy_refusal:_is_refusal_boundary",
        is_refusal_boundary
    ),
    code!(
        "persistence.sqlite.conversation._store.legacy_refusal:_is_final_reply",
        is_final_reply
    ),
    code!(
        "persistence.sqlite.conversation._store.legacy_refusal:_continued_parent_sql",
        continued_parent_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.legacy_refusal:_compaction_holds_refusal",
        compaction_holds_refusal
    ),
    code!(
        "persistence.sqlite.conversation._store.legacy_refusal:_locked_tail",
        locked_tail
    ),
    code!(
        "persistence.sqlite.conversation._store.legacy_refusal:_repair_session",
        repair_session
    ),
    code!(
        "persistence.sqlite.conversation._store.legacy_refusal:_discover",
        discover
    ),
    code!(
        "persistence.sqlite.conversation._store.legacy_refusal:_write_txn",
        write_txn
    ),
    code!(
        "persistence.sqlite.conversation._store.legacy_refusal:_pending",
        pending
    ),
    code!(
        "persistence.sqlite.conversation._store.legacy_refusal:repair_legacy_refused_turns",
        repair_legacy_refused_turns
    ),
    code!(
        "persistence.sqlite.conversation._store.legacy_refusal:advance_legacy_refusal_repair",
        advance_legacy_refusal_repair
    ),
];
