//! `persistence.sqlite.conversation._store.timeline` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.timeline:_steer_without_marker`
fn steer_without_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        let display_kind = locals.take("display_kind");
        Ok(Val::Bool(
            (equal(
                world,
                &display_kind,
                &world
                    .look_up("persistence.sqlite.conversation._store.timeline:STEER_DISPLAY_KIND")
                    .await?,
            )
            .await?)
                && (call(
                    world,
                    "persistence.sqlite.conversation._store.timeline:steer_marker_text",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation._store.timeline:flatten_message_text",
                        Args::new([call(
                            world,
                            "persistence.sqlite.conversation._store.timeline:_decode_content",
                            Args::new([content.clone()]),
                        )
                        .await?]),
                    )
                    .await?]),
                )
                .await?
                .is_none()),
        ))
    })
}

/// `persistence.sqlite.conversation._store.timeline:_prompt_preview`
fn prompt_preview(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut content = locals.take("content");
        let display_kind = locals.take("display_kind");
        let summary = locals.take("summary");
        let display_metadata = locals.take("display_metadata");
        let message = call(world, "persistence.sqlite.conversation._store.timeline:project_compaction_message_for_display", Args::new([{ let new_1 = NewDict::default();
new_1.put(text("role"), text("user"));
new_1.put(text("content"), call(world, "persistence.sqlite.conversation._store.timeline:_decode_content", Args::new([content.clone()])).await?);
new_1.put(text("display_kind"), display_kind.clone());
new_1.put(text("_compressed_summary"), call(world, "builtins:bool", Args::new([summary.clone()])).await?);
new_1.put(text("display_metadata"), call(world, "persistence.sqlite.conversation._store.timeline:_decode_display_metadata", Args::new([display_metadata.clone()])).await?);
new_1.done() }])).await?;
        if message.is_none()
            || (call(
                world,
                "persistence.sqlite.conversation._store.timeline:user_originated_turn_view",
                Args::new([message.clone()]),
            )
            .await?
            .is_none())
        {
            return Ok(text(""));
        }
        content = world
            .call(&message, "get", Args::new([text("content")]))
            .await?;
        if equal(
            world,
            &display_kind,
            &world
                .look_up("persistence.sqlite.conversation._store.timeline:STEER_DISPLAY_KIND")
                .await?,
        )
        .await?
        {
            content = call(
                world,
                "persistence.sqlite.conversation._store.timeline:steer_marker_text",
                Args::new([call(
                    world,
                    "persistence.sqlite.conversation._store.timeline:flatten_message_text",
                    Args::new([content.clone()]),
                )
                .await?]),
            )
            .await?;
            if content.is_none() {
                return Ok(text(""));
            }
        }
        if world
            .is_instance(&content, &world.name("builtins:list")?)
            .await?
        {
            content = world
                .call(
                    &text(" "),
                    "join",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(world, &content).await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let part = thing_4;
                            if !(world
                                .is_instance(
                                    &part,
                                    &Val::tuple([
                                        world.name("builtins:str")?,
                                        world.name("builtins:dict")?,
                                    ]),
                                )
                                .await?)
                            {
                                continue;
                            }
                            all_2.push(
                                if world
                                    .is_instance(&part, &world.name("builtins:str")?)
                                    .await?
                                {
                                    part.clone()
                                } else {
                                    world
                                        .call(&part, "get", Args::new([text("text"), text("")]))
                                        .await?
                                },
                            );
                        }
                        all_2
                    })]),
                )
                .await?;
        }
        if !(world
            .is_instance(&content, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(text(""));
        }
        let text_ = world
            .call(
                &text(" "),
                "join",
                Args::new([world.call(&content, "split", Args::default()).await?]),
            )
            .await?;
        if !world.is_true(&text_).await? || world.is_true(&world.call(&world.look_up("persistence.sqlite.conversation._store.timeline:_SYNTHETIC_PROMPT").await?, "match", Args::new([text_.clone()])).await?).await? {
return Ok(text(""));
}
        Ok(
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([text_.clone()])).await?,
                &Val::Int(120),
                std::cmp::Ordering::is_le,
            )
            .await?
            {
                text_.clone()
            } else {
                op(
                    world,
                    Op::Add,
                    &world
                        .call(
                            &item(
                                world,
                                &text_,
                                &slice(world, Val::None, Val::Int(119), Val::None).await?,
                            )
                            .await?,
                            "rstrip",
                            Args::default(),
                        )
                        .await?,
                    &text("…"),
                )
                .await?
            },
        )
    })
}

/// `persistence.sqlite.conversation._store.timeline:_snapshot`
fn snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let scope_1 = world.call(&db, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            world
                .call(&conn, "execute", Args::new([text("BEGIN")]))
                .await?;
            let done_4 = block(async {
                locals.give(conn.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            block(async {
                if world
                    .is_true(&world.get(&conn, "in_transaction").await?)
                    .await?
                {
                    world
                        .call(&conn, "execute", Args::new([text("ROLLBACK")]))
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await?;
            done_4?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.timeline:_display_rows_sql`
fn display_rows_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let users_only = locals.take("users_only");
        let filters = op(
            world,
            Op::Add,
            &if world.is_true(&users_only).await? {
                text(" AND role = 'user'")
            } else {
                text("")
            },
            &world
                .look_up("persistence.sqlite.conversation._store.timeline:DISPLAY_VISIBLE_SQL")
                .await?,
        )
        .await?;
        let indexed = Val::Bool(world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT 1 FROM messages WHERE session_id = ? AND (active = 1 OR compacted = 1) ");
shown_1 += &shown(world, &filters, ' ', "").await?;
shown_1.push_str(" AND (display_order IS NULL OR display_identity IS NULL) LIMIT 1");
Val::from(shown_1) }, Val::tuple([session_id.clone()])])).await?, "fetchone", Args::default()).await?.is_none());
        let prompts = if world.is_true(&users_only).await? {
            text(" AND NOT timeline_steer_without_marker({0}content, {0}display_kind)")
        } else {
            text("")
        };
        let mut copies = call(
            world,
            "persistence.sqlite.conversation._store.timeline:legacy_copy_filter",
            Args::new([conn.clone()]).with("users_only", users_only.clone()),
        )
        .await?;
        let admit = call(
            world,
            "persistence.sqlite.conversation._store.timeline:partial",
            Args::new([
                world
                    .look_up("persistence.sqlite.conversation._store.timeline:uid_admit_sql")
                    .await?,
                conn.clone(),
            ])
            .with("sid", text(":sid"))
            .with("users_only", users_only.clone())
            .with("indexed", indexed.clone()),
        )
        .await?;
        if world.is_true(&indexed).await? && world.is_true(&copies).await? {
            return Ok({
                let mut shown_2 = String::new();
                shown_2.push_str("WITH display_slots AS (\n            SELECT (SELECT candidate.id FROM messages candidate\n                    WHERE candidate.session_id = :sid\n                      AND candidate.display_order = m.display_order AND ");
                shown_2 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.timeline:slot_sql",
                        Args::new([text("candidate")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str(" = ");
                shown_2 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.timeline:slot_sql",
                        Args::new([text("m")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str(
                    "\n                      AND (candidate.active = 1 OR candidate.compacted = 1)",
                );
                shown_2 += &shown(
                    world,
                    &world
                        .look_up(
                            "persistence.sqlite.conversation._store.timeline:DISPLAY_VISIBLE_SQL",
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.timeline:not_a_later_copy_sql",
                        Args::new([text("candidate")]).with("users_only", users_only.clone()),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2 += &shown(
                    world,
                    &world
                        .call(&admit, "__call__", Args::new([text("candidate")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2 += &shown(
                    world,
                    &world
                        .call(&prompts, "format", Args::new([text("candidate.")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str("\n                    ORDER BY ");
                shown_2 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.timeline:display_copy_order_sql",
                        Args::new([text("candidate")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str(" LIMIT 1) AS slot_id,\n                   ");
                shown_2 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.timeline:slot_sql",
                        Args::new([text("m")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str(" AS sort_id\n            FROM messages m WHERE session_id = :sid AND (active = 1 OR compacted = 1)");
                shown_2 += &shown(world, &filters, ' ', "").await?;
                shown_2 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.timeline:not_a_later_copy_sql",
                        Args::new([text("m")]).with("users_only", users_only.clone()),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2 += &shown(
                    world,
                    &world
                        .call(&admit, "__call__", Args::new([text("m")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str(
                    "\n            GROUP BY sort_id\n        ), display_rows AS (SELECT ",
                );
                shown_2 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.timeline:shown_id_sql",
                        Args::new([text("display_slots.slot_id")])
                            .with("users_only", users_only.clone()),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str(" AS row_id, sort_id FROM display_slots)");
                Val::from(shown_2)
            });
        }
        if world.is_true(&copies).await? {
            copies = change(
                world,
                Op::Add,
                &copies,
                &world
                    .call(&admit, "__call__", Args::new([text("messages")]))
                    .await?,
            )
            .await?;
        }
        let shown_ = if world.is_true(&copies).await? {
            call(
                world,
                "persistence.sqlite.conversation._store.timeline:shown_id_sql",
                Args::new([text("ranked.id")])
                    .with("users_only", users_only.clone())
                    .with("indexed", Val::Bool(false)),
            )
            .await?
        } else {
            text("ranked.id")
        };
        let tools = if world.is_true(&users_only).await? {
            text("")
        } else {
            text(", tool_call_id, tool_calls, tool_name")
        };
        Ok({
            let mut shown_3 = String::new();
            shown_3.push_str("WITH ranked AS (\n        SELECT id, MIN(id) OVER identity AS sort_id,\n               ROW_NUMBER() OVER (identity ORDER BY active DESC, id DESC) AS preference\n        FROM messages WHERE session_id = :sid AND (active = 1 OR compacted = 1)");
            shown_3 += &shown(world, &filters, ' ', "").await?;
            shown_3 += &shown(world, &copies, ' ', "").await?;
            shown_3 += &shown(
                world,
                &world
                    .call(&prompts, "format", Args::new([text("")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_3.push_str("\n        WINDOW identity AS (PARTITION BY ");
            shown_3 += &shown(
                world,
                &if world.is_true(&copies).await? {
                    text("id, ")
                } else {
                    text("")
                },
                ' ',
                "",
            )
            .await?;
            shown_3.push_str("role,\n            CASE WHEN role = 'user' THEN timeline_identity_content(content, display_kind) ELSE content END,\n            timestamp");
            shown_3 += &shown(world, &tools, ' ', "").await?;
            shown_3.push_str(")\n    ), display_rows AS (SELECT ");
            shown_3 += &shown(world, &shown_, ' ', "").await?;
            shown_3.push_str(" AS row_id, sort_id FROM ranked WHERE preference = 1)");
            Val::from(shown_3)
        })
    })
}

/// `persistence.sqlite.conversation._store.timeline:_lineage_display_rows`
fn lineage_display_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let lineage = locals.take("lineage");
        let users_only = locals.take("users_only");
        let first_ids = NewDict::default().done();
        let sql = call(world, "persistence.sqlite.conversation._store.timeline:_lineage_rows_sql", Args::new([world.look_up("persistence.sqlite.conversation._store.timeline:_DEDUPE_COLUMNS").await?, lineage.clone(), op(world, Op::Add, &world.look_up("persistence.sqlite.conversation._store.timeline:_DISPLAY_ACTIVE_CLAUSE").await?, &if world.is_true(&users_only).await? { text(" AND role = 'user'") } else { text("") }).await?])).await?;
        let rows = call(
            world,
            "persistence.sqlite.conversation._store.timeline:_dedupe_display_generations",
            Args::new([
                db.clone(),
                call(
                    world,
                    "persistence.sqlite.conversation._store.timeline:_display_set",
                    Args::new([db.clone(), sql.clone(), lineage.clone()]),
                )
                .await?,
            ])
            .with("drop_removed", Val::Bool(true))
            .with("first_ids", first_ids.clone()),
        )
        .await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &rows).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(Val::tuple([
                    row.clone(),
                    world
                        .call(
                            &first_ids,
                            "get",
                            Args::new([
                                item(world, &row, &text("id")).await?,
                                item(world, &row, &text("id")).await?,
                            ]),
                        )
                        .await?,
                ]));
            }
            all_1
        }))
    })
}

/// `persistence.sqlite.conversation._store.timeline:_row_preview`
fn row_preview(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let row = locals.take("row");
        call(
            world,
            "persistence.sqlite.conversation._store.timeline:_prompt_preview",
            Args::new([
                db.clone(),
                item(world, &row, &text("content")).await?,
                item(world, &row, &text("display_kind")).await?,
                item(world, &row, &text("_compressed_summary")).await?,
                item(world, &row, &text("display_metadata")).await?,
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.timeline:_lineage_read`
fn lineage_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let session_id = locals.take("session_id");
        let read = locals.take("read");
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([call(
                    world,
                    "persistence.sqlite.conversation._store.timeline:_resume_lineage_ids",
                    Args::new([db.clone(), session_id.clone()]),
                )
                .await?]),
            )
            .await?,
            &Val::Int(2),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let scope_1 = world
            .call(&db, "transcript_read_snapshot", Args::default())
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let lineage = call(
                world,
                "persistence.sqlite.conversation._store.timeline:_resume_lineage_ids",
                Args::new([db.clone(), session_id.clone()]),
            )
            .await?;
            return Ok(Flow::Return(
                if ordered(
                    world,
                    &call(world, "builtins:len", Args::new([lineage.clone()])).await?,
                    &Val::Int(1),
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    Val::tuple([world
                        .call(&read, "__call__", Args::new([lineage.clone()]))
                        .await?])
                } else {
                    Val::None
                },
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

/// `persistence.sqlite.conversation._store.timeline:_lineage_prompt_page`
fn lineage_prompt_page(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let lineage = locals.take("lineage");
        let row_id = locals.take("row_id");
        let limit = locals.take("limit");
        let tool_preview_chars = locals.take("tool_preview_chars");
        let extra_whole_tool_names = locals.take("extra_whole_tool_names");
        let [part_1, part_2, part_3, part_4] = unpack(
            world,
            &Val::tuple([
                list(vec![]),
                Val::Int(0),
                list(vec![]),
                NewDict::default().done(),
            ]),
        )
        .await?;
        let mut shown_ = part_1;
        let mut at = part_2;
        let mut ids = part_3;
        let full = Shared::of(part_4);
        let mut conn = Val::None;
        let mut stamps = Val::None;
        let mut each_5 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([world
                    .look_up("persistence.sqlite.conversation._store.timeline:_STABLE_READS")
                    .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let _unused = thing_6;
            shown_ = list({
                let mut all_7 = Vec::new();
                let mut each_8 = Each::of(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.timeline:_lineage_display_rows",
                        Args::new([db.clone(), lineage.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let [part_10, part_11] = unpack(world, &thing_9).await?;
                    let row = part_10;
                    let _unused = part_11;
                    all_7.push(row.clone());
                }
                all_7
            });
            at = {
                let mut found_12 = None;
                let mut each_14 = Each::of(
                    world,
                    &call(world, "builtins:enumerate", Args::new([shown_.clone()])).await?,
                )
                .await?;
                'search_13: while let Some(thing_15) = each_14.next(world).await? {
                    let [part_16, part_17] = unpack(world, &thing_15).await?;
                    let i = part_16;
                    let row = part_17;
                    if !(equal(world, &item(world, &row, &text("id")).await?, &row_id).await?) {
                        continue;
                    }
                    found_12 = Some(i.clone());
                    break 'search_13;
                }
                match found_12 {
                    Some(found_12) => found_12,
                    None => Val::None,
                }
            };
            if at.is_none()
                || (!equal(
                    world,
                    &item(world, &item(world, &shown_, &at).await?, &text("role")).await?,
                    &text("user"),
                )
                .await?)
                || !(world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite.conversation._store.timeline:_row_preview",
                            Args::new([db.clone(), item(world, &shown_, &at).await?]),
                        )
                        .await?,
                    )
                    .await?)
            {
                return Ok(Val::None);
            }
            ids = list({
                let mut all_18 = Vec::new();
                let mut each_19 = Each::of(
                    world,
                    &item(
                        world,
                        &shown_,
                        &slice(
                            world,
                            at.clone(),
                            op(world, Op::Add, &at, &limit).await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_20) = each_19.next(world).await? {
                    let row = thing_20;
                    all_18.push(item(world, &row, &text("id")).await?);
                }
                all_18
            });
            let scope_21 = world.call(&db, "_read_ctx", Args::default()).await?;
            let entered_23 = enter(world, &scope_21).await?;
            let done_22 = block(async {
conn = entered_23;
full.set({ let new_24 = NewDict::default();
let mut each_25 = Each::of(world, &if tool_preview_chars.is_none() { world.call(&conn, "execute", Args::new([{ let mut shown_27 = String::new();
shown_27.push_str("SELECT * FROM messages WHERE id IN (");
shown_27 += &shown(world, &call(world, "persistence.sqlite.conversation._store.timeline:_placeholders", Args::new([ids.clone()])).await?, ' ', "").await?;
shown_27.push_str(")");
Val::from(shown_27) }, ids.clone()])).await? } else { call(world, "persistence.sqlite.conversation._store.timeline:fetch_rows_by_ids_with_preview", Args::new([conn.clone(), ids.clone()]).with("tool_preview_chars", tool_preview_chars.clone()).with("extra_whole_tool_names", extra_whole_tool_names.clone())).await? }).await?;
while let Some(thing_26) = each_25.next(world).await? {
let row = thing_26;
new_24.put(item(world, &row, &text("id")).await?, row.clone());
}
new_24.done() });
Ok(Flow::Next)
}).await;
            leave(world, &scope_21, done_22).await?;
            stamps = {
                let new_28 = NewDict::default();
                let mut each_29 = Each::of(
                    world,
                    &item(
                        world,
                        &shown_,
                        &slice(
                            world,
                            at.clone(),
                            op(world, Op::Add, &at, &limit).await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_30) = each_29.next(world).await? {
                    let row = thing_30;
                    new_28.put(
                        item(world, &row, &text("id")).await?,
                        item(world, &row, &text("timestamp")).await?,
                    );
                }
                new_28.done()
            };
            if equal(
                world,
                &call(world, "builtins:len", Args::new([full.get()])).await?,
                &call(world, "builtins:len", Args::new([ids.clone()])).await?,
            )
            .await?
            {
                return Ok(Val::tuple([
                    list({
                        let mut all_31 = Vec::new();
                        let mut each_32 = Each::of(world, &ids).await?;
                        while let Some(thing_33) = each_32.next(world).await? {
                            let i = thing_33;
                            all_31.push(call(world, "persistence.sqlite.conversation._store.timeline:with_timestamp", Args::new([item(world, &full.get(), &i).await?, item(world, &stamps, &i).await?])).await?);
                        }
                        all_31
                    }),
                    at.clone(),
                    call(world, "builtins:len", Args::new([shown_.clone()])).await?,
                ]));
            }
        }
        let run = call(world, "builtins:list", Args::new([call(world, "persistence.sqlite.conversation._store.timeline:takewhile", Args::new([world.closure("persistence.sqlite.conversation._store.timeline:_lineage_prompt_page.<locals>.<lambda>", &[], lineage_prompt_page_lambda, vec![Param { name: "i", kind: "", default: None }], &[("full", &full)]), ids.clone()])).await?])).await?;
        Ok(if world.is_true(&run).await? {
            Val::tuple([
                list({
                    let mut all_34 = Vec::new();
                    let mut each_35 = Each::of(world, &run).await?;
                    while let Some(thing_36) = each_35.next(world).await? {
                        let i = thing_36;
                        all_34.push(
                            call(
                                world,
                                "persistence.sqlite.conversation._store.timeline:with_timestamp",
                                Args::new([
                                    item(world, &full.get(), &i).await?,
                                    item(world, &stamps, &i).await?,
                                ]),
                            )
                            .await?,
                        );
                    }
                    all_34
                }),
                at.clone(),
                call(world, "builtins:len", Args::new([shown_.clone()])).await?,
            ])
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation._store.timeline:_lineage_prompt_page.<locals>.<lambda>`
fn lineage_prompt_page_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let i = locals.take("i");
        let full = locals.shared("full");
        Ok(Val::Bool(contains(world, &full.get(), &i).await?))
    })
}

/// `persistence.sqlite.conversation._store.timeline:_register_functions`
fn register_functions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.shared("db");
        let conn = locals.take("conn");
        let split_user_originated_turn = Shared::of(
            world
                .look_up("session_rules.turns:split_user_originated_turn")
                .await?,
        );
        let identity_content = world.closure("persistence.sqlite.conversation._store.timeline:_register_functions.<locals>.identity_content", &[], register_functions_identity_content, vec![Param { name: "content", kind: "", default: None }, Param { name: "display_kind", kind: "", default: None }], &[("split_user_originated_turn", &split_user_originated_turn)]);
        world
            .call(
                &conn,
                "create_function",
                Args::new([
                    text("timeline_identity_content"),
                    Val::Int(2),
                    identity_content.clone(),
                ])
                .with("deterministic", Val::Bool(true)),
            )
            .await?;
        world
            .call(
                &conn,
                "create_function",
                Args::new([
                    text("timeline_steer_without_marker"),
                    Val::Int(2),
                    world
                        .look_up(
                            "persistence.sqlite.conversation._store.timeline:_steer_without_marker",
                        )
                        .await?,
                ])
                .with("deterministic", Val::Bool(true)),
            )
            .await?;
        world.call(&conn, "create_function", Args::new([text("timeline_preview"), Val::Int(4), world.closure("persistence.sqlite.conversation._store.timeline:_register_functions.<locals>.<lambda>", &[], register_functions_lambda, vec![Param { name: "content", kind: "", default: None }, Param { name: "kind", kind: "", default: None }, Param { name: "summary", kind: "", default: None }, Param { name: "metadata", kind: "", default: None }], &[("db", &db)])]).with("deterministic", Val::Bool(true))).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.timeline:_register_functions.<locals>.identity_content`
fn register_functions_identity_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        let display_kind = locals.take("display_kind");
        let split_user_originated_turn = locals.shared("split_user_originated_turn");
        let [part_2, part_3] = unpack(
            world,
            &world
                .call(
                    &split_user_originated_turn.get(),
                    "__call__",
                    Args::new([{
                        let new_1 = NewDict::default();
                        new_1.put(text("role"), text("user"));
                        new_1.put(
                            text("content"),
                            call(
                                world,
                                "persistence.sqlite.conversation._store.timeline:_decode_content",
                                Args::new([content.clone()]),
                            )
                            .await?,
                        );
                        new_1.put(text("display_kind"), display_kind.clone());
                        new_1.done()
                    }]),
                )
                .await?,
        )
        .await?;
        let handoff = part_2;
        let live = part_3;
        Ok(if !handoff.is_none() && !live.is_none() {
            call(
                world,
                "persistence.sqlite.conversation._store.timeline:_encode_content",
                Args::new([world
                    .call(&live, "get", Args::new([text("content")]))
                    .await?]),
            )
            .await?
        } else {
            content.clone()
        })
    })
}

/// `persistence.sqlite.conversation._store.timeline:_register_functions.<locals>.<lambda>`
fn register_functions_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        let kind = locals.take("kind");
        let summary = locals.take("summary");
        let metadata = locals.take("metadata");
        let db = locals.shared("db");
        Ok(call(
            world,
            "persistence.sqlite.conversation._store.timeline:_prompt_preview",
            Args::new([
                db.get(),
                content.clone(),
                kind.clone(),
                summary.clone(),
                metadata.clone(),
            ]),
        )
        .await?)
    })
}

/// `persistence.sqlite.conversation._store.timeline:get_session_messages_around`
fn get_session_messages_around(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.shared("db");
        let session_id = locals.take("session_id");
        let row_id = locals.shared("row_id");
        let limit = locals.shared("limit");
        let tool_preview_chars = locals.shared("tool_preview_chars");
        let extra_whole_tool_names = locals.shared("extra_whole_tool_names");
        let mut found = call(world, "persistence.sqlite.conversation._store.timeline:_lineage_read", Args::new([db.get(), session_id.clone(), world.closure("persistence.sqlite.conversation._store.timeline:get_session_messages_around.<locals>.<lambda>", &[], get_session_messages_around_lambda, vec![Param { name: "lineage", kind: "", default: None }], &[("db", &db), ("extra_whole_tool_names", &extra_whole_tool_names), ("limit", &limit), ("row_id", &row_id), ("tool_preview_chars", &tool_preview_chars)])])).await?;
        let mut rows = Val::None;
        let mut offset = Val::None;
        let mut total = Val::None;
        if !found.is_none() {
            let [part_1] = unpack(world, &found).await?;
            let page = part_1;
            if page.is_none() {
                return Ok(Val::None);
            }
            let [part_2, part_3, part_4] = unpack(world, &page).await?;
            rows = part_2;
            offset = part_3;
            total = part_4;
        } else {
            found = call(
                world,
                "persistence.sqlite.conversation._store.timeline:_segment_prompt_page",
                Args::new([
                    db.get(),
                    session_id.clone(),
                    row_id.get(),
                    limit.get(),
                    tool_preview_chars.get(),
                    extra_whole_tool_names.get(),
                ]),
            )
            .await?;
            if found.is_none() {
                return Ok(Val::None);
            }
            let [part_5, part_6, part_7] = unpack(world, &found).await?;
            rows = part_5;
            offset = part_6;
            total = part_7;
        }
        let messages = list({
            let mut all_8 = Vec::new();
            let mut each_9 = Each::of(world, &rows).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let row = thing_10;
                all_8.push(
                    call(
                        world,
                        "persistence.sqlite.conversation._store.timeline:_row_to_message_dict",
                        Args::new([db.get(), row.clone()])
                            .with("warn_context", text("timeline jump"))
                            .with("summary_flag", Val::Bool(true)),
                    )
                    .await?,
                );
            }
            all_8
        });
        Ok({
            let new_11 = NewDict::default();
            new_11.put(text("messages"), messages.clone());
            new_11.put(text("pagination"), {
                let new_12 = NewDict::default();
                new_12.put(text("row_id"), row_id.get());
                new_12.put(text("limit"), limit.get());
                new_12.put(
                    text("returned"),
                    call(world, "builtins:len", Args::new([messages.clone()])).await?,
                );
                new_12.put(text("order"), text("oldest"));
                new_12.put(text("offset"), offset.clone());
                new_12.put(text("total"), total.clone());
                new_12.put(
                    text("has_older"),
                    Val::Bool(
                        ordered(world, &offset, &Val::Int(0), std::cmp::Ordering::is_gt).await?,
                    ),
                );
                new_12.put(
                    text("has_newer"),
                    Val::Bool(
                        ordered(
                            world,
                            &op(
                                world,
                                Op::Add,
                                &offset,
                                &call(world, "builtins:len", Args::new([messages.clone()])).await?,
                            )
                            .await?,
                            &total,
                            std::cmp::Ordering::is_lt,
                        )
                        .await?,
                    ),
                );
                new_12.done()
            });
            new_11.done()
        })
    })
}

/// `persistence.sqlite.conversation._store.timeline:get_session_messages_around.<locals>.<lambda>`
fn get_session_messages_around_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lineage = locals.take("lineage");
        let db = locals.shared("db");
        let extra_whole_tool_names = locals.shared("extra_whole_tool_names");
        let limit = locals.shared("limit");
        let row_id = locals.shared("row_id");
        let tool_preview_chars = locals.shared("tool_preview_chars");
        Ok(call(
            world,
            "persistence.sqlite.conversation._store.timeline:_lineage_prompt_page",
            Args::new([
                db.get(),
                lineage.clone(),
                row_id.get(),
                limit.get(),
                tool_preview_chars.get(),
                extra_whole_tool_names.get(),
            ]),
        )
        .await?)
    })
}

/// `persistence.sqlite.conversation._store.timeline:_segment_prompt_page`
fn segment_prompt_page(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let session_id = locals.take("session_id");
        let row_id = locals.take("row_id");
        let limit = locals.take("limit");
        let tool_preview_chars = locals.take("tool_preview_chars");
        let extra_whole_tool_names = locals.take("extra_whole_tool_names");
        let mut counts = Val::None;
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation._store.timeline:_snapshot",
            Args::new([db.clone()]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
call(world, "persistence.sqlite.conversation._store.timeline:_register_functions", Args::new([db.clone(), conn.clone()])).await?;
let anchor = world.call(&world.call(&conn, "execute", Args::new([text("SELECT content, display_kind, _compressed_summary, display_metadata FROM messages WHERE session_id = ? AND id = ? AND role = 'user' AND (active = 1 OR compacted = 1)"), Val::tuple([session_id.clone(), row_id.clone()])])).await?, "fetchone", Args::default()).await?;
if anchor.is_none() || !(world.is_true(&call(world, "persistence.sqlite.conversation._store.timeline:_prompt_preview", Args::new([db.clone()]).all(&anchor, world).await?).await?).await?) {
return Ok(Flow::Return(Val::None));
}
let sql = call(world, "persistence.sqlite.conversation._store.timeline:_display_rows_sql", Args::new([conn.clone(), session_id.clone()])).await?;
let params = { let new_4 = NewDict::default();
new_4.put(text("sid"), session_id.clone());
new_4.put(text("row_id"), row_id.clone());
new_4.put(text("limit"), limit.clone());
new_4.done() };
let selected = world.call(&world.call(&conn, "execute", Args::new([op(world, Op::Add, &sql, &text("\n            SELECT sort_id FROM display_rows WHERE row_id = :row_id\n        ")).await?, params.clone()])).await?, "fetchone", Args::default()).await?;
if selected.is_none() {
return Ok(Flow::Return(Val::None));
}
put_item(world, &params, &text("start"), item(world, &selected, &text("sort_id")).await?).await?;
counts = world.call(&world.call(&conn, "execute", Args::new([op(world, Op::Add, &sql, &text("\n            SELECT COUNT(*) AS total, COALESCE(SUM(sort_id < :start), 0) AS offset FROM display_rows\n        ")).await?, params.clone()])).await?, "fetchone", Args::default()).await?;
let mut cols_sql = Val::None;
let mut row_params = Val::None;
if !tool_preview_chars.is_none() {
let [part_5, part_6] = unpack(world, &call(world, "persistence.sqlite.conversation._store.timeline:build_tool_preview_select", Args::new([conn.clone(), text("m")]).with("limit", tool_preview_chars.clone()).with("extra_whole_tool_names", extra_whole_tool_names.clone()).with("named", Val::Bool(true))).await?).await?;
cols_sql = part_5;
let preview_params = part_6;
row_params = { let new_7 = NewDict::default();
new_7.all(&params, world).await?;
new_7.all(&preview_params, world).await?;
new_7.done() };
}
else {
let [part_8, part_9] = unpack(world, &Val::tuple([text("m.*"), params.clone()])).await?;
cols_sql = part_8;
row_params = part_9;
}
rows = world.call(&world.call(&conn, "execute", Args::new([op(world, Op::Add, &sql, &{ let mut shown_10 = String::new();
shown_10.push_str("\n            SELECT ");
shown_10 += &shown(world, &cols_sql, ' ', "").await?;
shown_10.push_str(" FROM (SELECT row_id, sort_id FROM display_rows\n                            WHERE sort_id >= :start ORDER BY sort_id LIMIT :limit) AS page\n            JOIN messages m ON m.id = page.row_id ORDER BY page.sort_id\n        ");
Val::from(shown_10) }).await?, row_params.clone()])).await?, "fetchall", Args::default()).await?;
if world.is_true(&call(world, "persistence.sqlite.conversation._store.timeline:legacy_copy_filter", Args::new([conn.clone()])).await?).await? {
rows = call(world, "persistence.sqlite.conversation._store.timeline:with_earliest_timestamps", Args::new([conn.clone(), session_id.clone(), rows.clone()])).await?;
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([
            rows.clone(),
            item(world, &counts, &text("offset")).await?,
            item(world, &counts, &text("total")).await?,
        ]))
    })
}

/// `persistence.sqlite.conversation._store.timeline:get_session_timeline`
fn get_session_timeline(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.shared("db");
        let session_id = locals.take("session_id");
        let limit = locals.take("limit");
        let after_row_id = locals.take("after_row_id");
        let found = call(world, "persistence.sqlite.conversation._store.timeline:_lineage_read", Args::new([db.get(), session_id.clone(), world.closure("persistence.sqlite.conversation._store.timeline:get_session_timeline.<locals>.<lambda>", &[], get_session_timeline_lambda, vec![Param { name: "lineage", kind: "", default: None }], &[("db", &db)])])).await?;
        let mut total = Val::None;
        let mut rows = Val::None;
        if !found.is_none() {
            let [part_1] = unpack(world, &found).await?;
            let prompts = part_1;
            total = call(world, "builtins:len", Args::new([prompts.clone()])).await?;
            rows = item(
                world,
                &item(
                    world,
                    &prompts,
                    &slice(
                        world,
                        call(
                            world,
                            "persistence.sqlite.conversation._store.timeline:_lineage_resume_at",
                            Args::new([prompts.clone(), after_row_id.clone()]),
                        )
                        .await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?,
                &slice(
                    world,
                    Val::None,
                    op(world, Op::Add, &limit, &Val::Int(1)).await?,
                    Val::None,
                )
                .await?,
            )
            .await?;
        } else {
            let [part_2, part_3] = unpack(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.timeline:_segment_timeline",
                    Args::new([db.get(), session_id.clone()])
                        .with("limit", limit.clone())
                        .with("after_row_id", after_row_id.clone()),
                )
                .await?,
            )
            .await?;
            rows = part_2;
            total = part_3;
        }
        let has_more = Val::Bool(
            ordered(
                world,
                &call(world, "builtins:len", Args::new([rows.clone()])).await?,
                &limit,
                std::cmp::Ordering::is_gt,
            )
            .await?,
        );
        let page = item(
            world,
            &rows,
            &slice(world, Val::None, limit.clone(), Val::None).await?,
        )
        .await?;
        Ok({
            let new_4 = NewDict::default();
            new_4.put(
                text("entries"),
                list({
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(world, &page).await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let row = thing_7;
                        all_5.push({
                            let new_8 = NewDict::default();
                            new_8.put(text("row_id"), item(world, &row, &text("row_id")).await?);
                            new_8.put(text("preview"), item(world, &row, &text("preview")).await?);
                            new_8.put(
                                text("timestamp"),
                                item(world, &row, &text("timestamp")).await?,
                            );
                            new_8.done()
                        });
                    }
                    all_5
                }),
            );
            new_4.put(text("pagination"), {
                let new_9 = NewDict::default();
                new_9.put(text("limit"), limit.clone());
                new_9.put(text("after_row_id"), after_row_id.clone());
                new_9.put(
                    text("returned"),
                    call(world, "builtins:len", Args::new([page.clone()])).await?,
                );
                new_9.put(text("total"), total.clone());
                new_9.put(text("has_more"), has_more.clone());
                new_9.put(
                    text("next_cursor"),
                    if world.is_true(&has_more).await? {
                        item(
                            world,
                            &item(world, &page, &Val::Int(-1)).await?,
                            &text("sort_id"),
                        )
                        .await?
                    } else {
                        Val::None
                    },
                );
                new_9.done()
            });
            new_4.done()
        })
    })
}

/// `persistence.sqlite.conversation._store.timeline:get_session_timeline.<locals>.<lambda>`
fn get_session_timeline_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lineage = locals.take("lineage");
        let db = locals.shared("db");
        let mut preview = Val::None;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.timeline:_lineage_display_rows",
                    Args::new([db.get(), lineage.clone()]).with("users_only", Val::Bool(true)),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let row = part_4;
                let first_id = part_5;
                if !(world
                    .is_true(&{
                        preview = call(
                            world,
                            "persistence.sqlite.conversation._store.timeline:_row_preview",
                            Args::new([db.get(), row.clone()]),
                        )
                        .await?;
                        preview.clone()
                    })
                    .await?)
                {
                    continue;
                }
                all_1.push({
                    let new_6 = NewDict::default();
                    new_6.put(text("row_id"), item(world, &row, &text("id")).await?);
                    new_6.put(text("sort_id"), first_id.clone());
                    new_6.put(
                        text("timestamp"),
                        item(world, &row, &text("timestamp")).await?,
                    );
                    new_6.put(text("preview"), preview.clone());
                    new_6.done()
                });
            }
            all_1
        }))
    })
}

/// `persistence.sqlite.conversation._store.timeline:_lineage_resume_at`
fn lineage_resume_at(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prompts = locals.take("prompts");
        let after_row_id = locals.take("after_row_id");
        if !world.is_true(&after_row_id).await? {
            return Ok(Val::Int(0));
        }
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([prompts.clone()])).await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let i = part_5;
                let prompt = part_6;
                if !(equal(
                    world,
                    &item(world, &prompt, &text("sort_id")).await?,
                    &after_row_id,
                )
                .await?)
                {
                    continue;
                }
                found_1 = Some(op(world, Op::Add, &i, &Val::Int(1)).await?);
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::Int(0),
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.timeline:_segment_timeline`
fn segment_timeline(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let session_id = locals.take("session_id");
        let limit = locals.take("limit");
        let after_row_id = locals.take("after_row_id");
        let mut rows = Val::None;
        let mut total = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation._store.timeline:_snapshot",
            Args::new([db.clone()]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
call(world, "persistence.sqlite.conversation._store.timeline:_register_functions", Args::new([db.clone(), conn.clone()])).await?;
let sql = op(world, Op::Add, &call(world, "persistence.sqlite.conversation._store.timeline:_display_rows_sql", Args::new([conn.clone(), session_id.clone()]).with("users_only", Val::Bool(true))).await?, &text(",\n            prompts AS MATERIALIZED (\n                SELECT row_id, sort_id, m.timestamp,\n                       timeline_preview(m.content, m.display_kind, m._compressed_summary, m.display_metadata) AS preview\n                FROM display_rows JOIN messages m ON m.id = row_id\n            ), eligible AS MATERIALIZED (SELECT * FROM prompts WHERE preview <> '')\n        ")).await?;
let params = { let new_4 = NewDict::default();
new_4.put(text("sid"), session_id.clone());
new_4.put(text("after"), after_row_id.clone());
new_4.put(text("limit"), op(world, Op::Add, &limit, &Val::Int(1)).await?);
new_4.done() };
rows = world.call(&world.call(&conn, "execute", Args::new([op(world, Op::Add, &sql, &text("\n            SELECT row_id, sort_id, timestamp, preview, (SELECT COUNT(*) FROM eligible) AS total\n            FROM eligible WHERE sort_id > :after ORDER BY sort_id LIMIT :limit\n        ")).await?, params.clone()])).await?, "fetchall", Args::default()).await?;
total = if world.is_true(&rows).await? { item(world, &item(world, &rows, &Val::Int(0)).await?, &text("total")).await? } else { item(world, &world.call(&world.call(&conn, "execute", Args::new([op(world, Op::Add, &sql, &text("SELECT COUNT(*) FROM eligible")).await?, params.clone()])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await? };
if world.is_true(&call(world, "persistence.sqlite.conversation._store.timeline:legacy_copy_filter", Args::new([conn.clone()]).with("users_only", Val::Bool(true))).await?).await? {
rows = call(world, "persistence.sqlite.conversation._store.timeline:_at_earliest_timestamps", Args::new([conn.clone(), session_id.clone(), rows.clone()])).await?;
}
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::tuple([rows.clone(), total.clone()]))
    })
}

/// `persistence.sqlite.conversation._store.timeline:_at_earliest_timestamps`
fn at_earliest_timestamps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let entries = locals.take("entries");
        if !world.is_true(&entries).await? {
            return Ok(entries.clone());
        }
        let ids = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &entries).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let entry = thing_3;
                all_1.push(item(world, &entry, &text("row_id")).await?);
            }
            all_1
        });
        let shown_ = {
            let new_4 = NewDict::default();
            let mut each_5 = Each::of(world, &call(world, "persistence.sqlite.conversation._store.timeline:with_earliest_timestamps", Args::new([conn.clone(), session_id.clone(), world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("SELECT id, timestamp, active, compacted, message_uid, _compressed_summary, display_metadata, content FROM messages WHERE id IN (");
shown_7 += &shown(world, &call(world, "persistence.sqlite.conversation._store.timeline:_placeholders", Args::new([ids.clone()])).await?, ' ', "").await?;
shown_7.push_str(")");
Val::from(shown_7) }, ids.clone()])).await?, "fetchall", Args::default()).await?]).with("users_only", Val::Bool(true))).await?).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let row = thing_6;
                new_4.put(item(world, &row, &text("id")).await?, row.clone());
            }
            new_4.done()
        };
        Ok(list({
            let mut all_8 = Vec::new();
            let mut each_9 = Each::of(world, &entries).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let entry = thing_10;
                all_8.push(
                    if contains(world, &shown_, &item(world, &entry, &text("row_id")).await?)
                        .await?
                    {
                        op(
                            world,
                            Op::Or,
                            &call(world, "builtins:dict", Args::new([entry.clone()])).await?,
                            &{
                                let new_11 = NewDict::default();
                                new_11.put(
                                    text("timestamp"),
                                    item(
                                        world,
                                        &item(
                                            world,
                                            &shown_,
                                            &item(world, &entry, &text("row_id")).await?,
                                        )
                                        .await?,
                                        &text("timestamp"),
                                    )
                                    .await?,
                                );
                                new_11.done()
                            },
                        )
                        .await?
                    } else {
                        entry.clone()
                    },
                );
            }
            all_8
        }))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.timeline:_steer_without_marker",
        steer_without_marker
    ),
    code!(
        "persistence.sqlite.conversation._store.timeline:_prompt_preview",
        prompt_preview
    ),
    code!(
        "persistence.sqlite.conversation._store.timeline:_snapshot",
        snapshot
    ),
    code!(
        "persistence.sqlite.conversation._store.timeline:_display_rows_sql",
        display_rows_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.timeline:_lineage_display_rows",
        lineage_display_rows
    ),
    code!(
        "persistence.sqlite.conversation._store.timeline:_row_preview",
        row_preview
    ),
    code!(
        "persistence.sqlite.conversation._store.timeline:_lineage_read",
        lineage_read
    ),
    code!(
        "persistence.sqlite.conversation._store.timeline:_lineage_prompt_page",
        lineage_prompt_page
    ),
    code!(
        "persistence.sqlite.conversation._store.timeline:_lineage_prompt_page.<locals>.<lambda>",
        lineage_prompt_page_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.timeline:_register_functions",
        register_functions
    ),
    code!(
        "persistence.sqlite.conversation._store.timeline:_register_functions.<locals>.identity_content",
        register_functions_identity_content
    ),
    code!(
        "persistence.sqlite.conversation._store.timeline:_register_functions.<locals>.<lambda>",
        register_functions_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.timeline:get_session_messages_around",
        get_session_messages_around
    ),
    code!(
        "persistence.sqlite.conversation._store.timeline:get_session_messages_around.<locals>.<lambda>",
        get_session_messages_around_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.timeline:_segment_prompt_page",
        segment_prompt_page
    ),
    code!(
        "persistence.sqlite.conversation._store.timeline:get_session_timeline",
        get_session_timeline
    ),
    code!(
        "persistence.sqlite.conversation._store.timeline:get_session_timeline.<locals>.<lambda>",
        get_session_timeline_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.timeline:_lineage_resume_at",
        lineage_resume_at
    ),
    code!(
        "persistence.sqlite.conversation._store.timeline:_segment_timeline",
        segment_timeline
    ),
    code!(
        "persistence.sqlite.conversation._store.timeline:_at_earliest_timestamps",
        at_earliest_timestamps
    ),
];
