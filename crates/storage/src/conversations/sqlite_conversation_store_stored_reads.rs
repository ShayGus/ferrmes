//! `persistence.sqlite.conversation._store.stored_reads` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.stored_reads:_ids`
fn ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let values = locals.take("values");
        call(
            world,
            "json:dumps",
            Args::new([call(
                world,
                "builtins:sorted",
                Args::new([call(world, "builtins:set", Args::new([values.clone()])).await?]),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.stored_reads:display_generations`
fn display_generations(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let lineage_ids = locals.take("lineage_ids");
        let first_ids = NewDict::default().done();
        let fetched = call(
            world,
            "persistence.sqlite.conversation._store.stored_reads:_fetch_conversation_rows",
            Args::new([holder.clone(), lineage_ids.clone(), text("")])
                .with("with_session_id", Val::Bool(false))
                .with("with_compacted", Val::Bool(true)),
        )
        .await?;
        let rows = call(
            world,
            "persistence.sqlite.conversation._store.stored_reads:_dedupe_display_generations",
            Args::new([
                holder.clone(),
                list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &fetched).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let row = thing_3;
                        all_1.push(
                            call(
                                world,
                                "persistence.sqlite.conversation._store.stored_reads:row_dict",
                                Args::new([row.clone()]),
                            )
                            .await?,
                        );
                    }
                    all_1
                }),
            ])
            .with("drop_removed", Val::Bool(true))
            .with("first_ids", first_ids.clone()),
        )
        .await?;
        let messages = call(
            world,
            "persistence.sqlite.conversation._store.stored_reads:_rows_to_conversation",
            Args::new([holder.clone(), rows.clone()])
                .with("session_id", session_id.clone())
                .with("include_ancestors", Val::Bool(true))
                .with("repair_alternation", Val::Bool(false))
                .with("include_row_ids", Val::Bool(true)),
        )
        .await?;
        Ok(list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &messages).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let message = thing_6;
                all_4.push(Val::tuple([
                    message.clone(),
                    world
                        .call(
                            &first_ids,
                            "get",
                            Args::new([
                                item(world, &message, &text("_row_id")).await?,
                                item(world, &message, &text("_row_id")).await?,
                            ]),
                        )
                        .await?,
                ]));
            }
            all_4
        }))
    })
}

/// `persistence.sqlite.conversation._store.stored_reads:transcript_lineage_ids`
fn transcript_lineage_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let row = call(
            world,
            "persistence.sqlite.conversation._store.stored_reads:get_session",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        let mut cfg = if world.is_true(&row).await? {
            world
                .call(&row, "get", Args::new([text("model_config")]))
                .await?
        } else {
            Val::None
        };
        if world
            .is_instance(&cfg, &world.name("builtins:str")?)
            .await?
        {
            let mut done_1 = block(async {
                cfg = call(world, "json:loads", Args::new([cfg.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                    done_1 = block(async {
                        cfg = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_1?;
        }
        if !(world
            .is_instance(&cfg, &world.name("builtins:dict")?)
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(&cfg, "get", Args::new([text("_delegate_from")]))
                        .await?,
                )
                .await?)
        {
            return Ok(list(vec![session_id.clone()]));
        }
        call(
            world,
            "persistence.sqlite.conversation._store.stored_reads:_resume_lineage_ids",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.stored_reads:transcript_cursor_state`
fn transcript_cursor_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let through_id = locals.take("through_id");
        let lineage_ids = locals.take("lineage_ids");
        let ids = {
            let first_1 = call(world, "builtins:list", Args::new([lineage_ids.clone()])).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                list(vec![session_id.clone()])
            }
        };
        let marks = call(
            world,
            "persistence.sqlite.conversation._store.stored_reads:_placeholders",
            Args::new([ids.clone()]),
        )
        .await?;
        let row = world.call(&holder, "_read_one", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("SELECT (SELECT COUNT(*) FROM messages WHERE session_id IN (");
shown_2 += &shown(world, &marks, ' ', "").await?;
shown_2.push_str(") AND active = 1 AND (session_id <> ? OR id <= ?)), (SELECT COUNT(*) FROM messages WHERE session_id IN (");
shown_2 += &shown(world, &marks, ' ', "").await?;
shown_2.push_str(") AND active = 0), (SELECT COALESCE(SUM(transcript_revision), 0) FROM sessions WHERE id IN (");
shown_2 += &shown(world, &marks, ' ', "").await?;
shown_2.push_str("))");
Val::from(shown_2) }, Val::tuple({ let mut all_3 = Vec::new();
all_3.extend(world.items(&ids).await?);
all_3.push(session_id.clone());
all_3.push(call(world, "builtins:int", Args::new([through_id.clone()])).await?);
all_3.extend(world.items(&ids).await?);
all_3.extend(world.items(&ids).await?);
all_3 })])).await?;
        if row.is_none() {
            return Ok(Val::tuple([Val::Int(0), Val::Int(0), Val::Int(0)]));
        }
        Ok(Val::tuple([
            call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?,
            call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &Val::Int(1)).await?]),
            )
            .await?,
            call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &Val::Int(2)).await?]),
            )
            .await?,
        ]))
    })
}

/// `persistence.sqlite.conversation._store.stored_reads:transcript_display_index_complete`
fn transcript_display_index_complete(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let segment = locals.take("segment");
        let mut columns = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            columns = call(
                world,
                "builtins:set",
                Args::new([call(
                    world,
                    "persistence.sqlite.conversation._store.stored_reads:_message_column_names",
                    Args::new([holder.clone(), conn.clone()]),
                )
                .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if !(ordered(
            world,
            &set(world, vec![text("display_order"), text("display_identity")]).await?,
            &columns,
            std::cmp::Ordering::is_le,
        )
        .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(world.call(&holder, "_read_one", Args::new([world.look_up("persistence.sqlite.conversation._store.stored_reads:_DISPLAY_INDEX_MISSING_SQL").await?, Val::tuple([segment.clone()])])).await?.is_none()))
    })
}

/// `persistence.sqlite.conversation._store.stored_reads:transcript_handoff_rows`
fn transcript_handoff_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let shown_ids = locals.take("shown_ids");
        let segment_ids = locals.take("segment_ids");
        if !world.is_true(&shown_ids).await? {
            return Ok(NewDict::default().done());
        }
        let segments = call(
            world,
            "json:dumps",
            Args::new([call(world, "builtins:list", Args::new([segment_ids.clone()])).await?]),
        )
        .await?;
        let mut shown_ = Val::None;
        let mut copies = Val::None;
        let mut holders = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
shown_ = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.stored_reads:_SHOWN_ROWS_SQL").await?, { let new_4 = NewDict::default();
new_4.put(text("segments"), segments.clone());
new_4.put(text("shown"), call(world, "json:dumps", Args::new([call(world, "builtins:sorted", Args::new([call(world, "builtins:set", Args::new([shown_ids.clone()])).await?])).await?])).await?);
new_4.done() }])).await?, "fetchall", Args::default()).await?;
let uids = set(world, { let mut all_5 = Vec::new();
let mut each_6 = Each::of(world, &shown_).await?;
while let Some(thing_7) = each_6.next(world).await? {
let row_2 = thing_7;
if !(world.is_true(&item(world, &row_2, &text("_shown_uid")).await?).await?) { continue; }
all_5.push(item(world, &row_2, &text("_shown_uid")).await?);
}
all_5 }).await?;
copies = if world.is_true(&uids).await? { world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.stored_reads:_HANDOFF_COPIES_SQL").await?, { let new_8 = NewDict::default();
new_8.put(text("segments"), segments.clone());
new_8.put(text("uids"), call(world, "json:dumps", Args::new([call(world, "builtins:sorted", Args::new([uids.clone()])).await?])).await?);
new_8.put(text("below"), call(world, "builtins:max", Args::new([list({ let mut all_9 = Vec::new();
let mut each_10 = Each::of(world, &shown_).await?;
while let Some(thing_11) = each_10.next(world).await? {
let row_2 = thing_11;
all_9.push(item(world, &row_2, &text("_shown_id")).await?);
}
all_9 })])).await?);
new_8.done() }])).await?, "fetchall", Args::default()).await? } else { list(vec![]) };
let holder_ids = call(world, "builtins:sorted", Args::new([list({ let mut all_12 = Vec::new();
let mut each_13 = Each::of(world, &shown_).await?;
while let Some(thing_14) = each_13.next(world).await? {
let row_2 = thing_14;
if !(world.is_true(&item(world, &row_2, &text("_holds")).await?).await?) { continue; }
all_12.push(call(world, "builtins:int", Args::new([item(world, &row_2, &text("_shown_id")).await?])).await?);
}
all_12 })])).await?;
holders = if world.is_true(&holder_ids).await? { { let new_15 = NewDict::default();
let mut each_16 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.stored_reads:_HOLDER_ROWS_SQL").await?, { let new_18 = NewDict::default();
new_18.put(text("ids"), call(world, "json:dumps", Args::new([holder_ids.clone()])).await?);
new_18.done() }])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_17) = each_16.next(world).await? {
let row_2 = thing_17;
new_15.put(call(world, "builtins:int", Args::new([item(world, &row_2, &text("id")).await?])).await?, row_2.clone());
}
new_15.done() } } else { NewDict::default().done() };
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        let by_uid = NewDict::default().done();
        let mut row = Val::None;
        let mut each_19 = Each::of(world, &call(world, "builtins:sorted", Args::new([copies.clone()]).with("key", world.closure("persistence.sqlite.conversation._store.stored_reads:transcript_handoff_rows.<locals>.<lambda>", &[], transcript_handoff_rows_lambda, vec![Param { name: "row", kind: "", default: None }], &[]))).await?).await?;
        while let Some(thing_20) = each_19.next(world).await? {
            row = thing_20;
            world
                .call(
                    &world
                        .call(
                            &by_uid,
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
        let found = NewDict::default().done();
        let mut copy = Val::None;
        let mut message = Val::None;
        let mut each_21 = Each::of(world, &call(world, "builtins:sorted", Args::new([shown_.clone()]).with("key", world.closure("persistence.sqlite.conversation._store.stored_reads:transcript_handoff_rows.<locals>.<lambda>", &[], transcript_handoff_rows_lambda_2, vec![Param { name: "row", kind: "", default: None }], &[]))).await?).await?;
        while let Some(thing_22) = each_21.next(world).await? {
            row = thing_22;
            let mut held = if world
                .is_true(&item(world, &row, &text("_shown_uid")).await?)
                .await?
            {
                list({
                    let mut all_23 = Vec::new();
                    let mut each_24 = Each::of(
                        world,
                        &world
                            .call(
                                &by_uid,
                                "get",
                                Args::new([
                                    item(world, &row, &text("_shown_uid")).await?,
                                    Val::tuple([]),
                                ]),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_25) = each_24.next(world).await? {
                        let copy_2 = thing_25;
                        if !(ordered(
                            world,
                            &item(world, &copy_2, &text("id")).await?,
                            &item(world, &row, &text("_shown_id")).await?,
                            std::cmp::Ordering::is_lt,
                        )
                        .await?)
                        {
                            continue;
                        }
                        all_23.push(copy_2.clone());
                    }
                    all_23
                })
            } else {
                list(vec![])
            };
            let own = if world
                .is_true(&item(world, &row, &text("_holds")).await?)
                .await?
            {
                world
                    .call(
                        &holders,
                        "get",
                        Args::new([call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &row, &text("_shown_id")).await?]),
                        )
                        .await?]),
                    )
                    .await?
            } else {
                Val::None
            };
            held = change(
                world,
                Op::Add,
                &held,
                &if !own.is_none() {
                    list(vec![own.clone()])
                } else {
                    list(vec![])
                },
            )
            .await?;
            let mut each_26 = Each::of(world, &held).await?;
            while let Some(thing_27) = each_26.next(world).await? {
                copy = thing_27;
                message = call(
                    world,
                    "persistence.sqlite.conversation._store.stored_reads:_row_to_message_dict",
                    Args::new([holder.clone(), copy.clone()])
                        .with("warn_context", text("session.transcript"))
                        .with("summary_flag", Val::Bool(true)),
                )
                .await?;
                world
                    .call(
                        &world
                            .call(
                                &found,
                                "setdefault",
                                Args::new([
                                    call(
                                        world,
                                        "builtins:int",
                                        Args::new([item(world, &row, &text("_shown_id")).await?]),
                                    )
                                    .await?,
                                    list(vec![]),
                                ]),
                            )
                            .await?,
                        "append",
                        Args::new([message.clone()]),
                    )
                    .await?;
            }
        }
        Ok(found.clone())
    })
}

/// `persistence.sqlite.conversation._store.stored_reads:transcript_handoff_rows.<locals>.<lambda>`
fn transcript_handoff_rows_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        Ok(item(world, &row, &text("id")).await?)
    })
}

/// `persistence.sqlite.conversation._store.stored_reads:transcript_handoff_rows.<locals>.<lambda>`
fn transcript_handoff_rows_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        Ok(item(world, &row, &text("_shown_id")).await?)
    })
}

/// `persistence.sqlite.conversation._store.stored_reads:transcript_handoffs_shown_before`
fn transcript_handoffs_shown_before(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let segment = locals.take("segment");
        let before = locals.take("before");
        let mut handoffs = locals.take("handoffs");
        handoffs = call(world, "builtins:list", Args::new([handoffs.clone()])).await?;
        let uids = call(
            world,
            "builtins:sorted",
            Args::new([set(world, {
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &handoffs).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let uid = part_4;
                    let _unused = part_5;
                    if !world.is_true(&uid).await? {
                        continue;
                    }
                    all_1.push(uid.clone());
                }
                all_1
            })
            .await?]),
        )
        .await?;
        let contents = call(
            world,
            "builtins:sorted",
            Args::new([set(world, {
                let mut all_6 = Vec::new();
                let mut each_7 = Each::of(world, &handoffs).await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let [part_9, part_10] = unpack(world, &thing_8).await?;
                    let uid = part_9;
                    let content = part_10;
                    if !(!world.is_true(&uid).await?
                        && world
                            .is_instance(
                                &content,
                                &Val::tuple([
                                    world.name("builtins:str")?,
                                    world.name("builtins:list")?,
                                    world.name("builtins:dict")?,
                                ]),
                            )
                            .await?)
                    {
                        continue;
                    }
                    all_6.push(
                        call(
                            world,
                            "persistence.sqlite.conversation._store.stored_reads:_encode_content",
                            Args::new([content.clone()]),
                        )
                        .await?,
                    );
                }
                all_6
            })
            .await?]),
        )
        .await?;
        let match_ = list({
            let mut all_11 = Vec::new();
            all_11.extend(
                world
                    .items(&if world.is_true(&uids).await? {
                        list(vec![text(
                            "g.message_uid IN (SELECT value FROM json_each(:uids))",
                        )])
                    } else {
                        list(vec![])
                    })
                    .await?,
            );
            all_11.extend(world.items(&if world.is_true(&contents).await? { list(vec![text("(g.message_uid IS NULL OR g.message_uid = '') AND g.content IN (SELECT value FROM json_each(:contents))")]) } else { list(vec![]) }).await?);
            all_11
        });
        if !world.is_true(&match_).await? {
            return Ok(list(vec![]));
        }
        let sql = world.call(&world.look_up("persistence.sqlite.conversation._store.stored_reads:_HANDOFF_SHOWN_BEFORE_SQL").await?, "format", Args::default().with("match", world.call(&text(" OR "), "join", Args::new([list({ let mut all_12 = Vec::new();
let mut each_13 = Each::of(world, &match_).await?;
while let Some(thing_14) = each_13.next(world).await? {
let part = thing_14;
all_12.push({ let mut shown_15 = String::new();
shown_15.push_str("(");
shown_15 += &shown(world, &part, ' ', "").await?;
shown_15.push_str(")");
Val::from(shown_15) });
}
all_12 })])).await?).with("visible", world.look_up("persistence.sqlite.conversation._store.stored_reads:DISPLAY_VISIBLE_SQL").await?).with("later", call(world, "persistence.sqlite.conversation._store.stored_reads:not_a_later_copy_sql", Args::new([text("candidate")])).await?).with("shown_first", call(world, "persistence.sqlite.conversation._store.stored_reads:display_copy_order_sql", Args::new([text("candidate")])).await?)).await?;
        let mut rows = Val::None;
        let scope_16 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_18 = enter(world, &scope_16).await?;
        let done_17 = block(async {
            let conn = entered_18;
            rows = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([sql.clone(), {
                                let new_19 = NewDict::default();
                                new_19.put(text("sid"), segment.clone());
                                new_19.put(
                                    text("before"),
                                    call(world, "builtins:int", Args::new([before.clone()]))
                                        .await?,
                                );
                                new_19.put(
                                    text("uids"),
                                    call(world, "json:dumps", Args::new([uids.clone()])).await?,
                                );
                                new_19.put(
                                    text("contents"),
                                    call(world, "json:dumps", Args::new([contents.clone()]))
                                        .await?,
                                );
                                new_19.done()
                            }]),
                        )
                        .await?,
                    "fetchall",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_16, done_17).await?;
        Ok(list({
            let mut all_20 = Vec::new();
            let mut each_21 = Each::of(world, &rows).await?;
            while let Some(thing_22) = each_21.next(world).await? {
                let row = thing_22;
                all_20.push(
                    call(
                        world,
                        "persistence.sqlite.conversation._store.stored_reads:_row_to_message_dict",
                        Args::new([holder.clone(), row.clone()])
                            .with("warn_context", text("session.transcript"))
                            .with("summary_flag", Val::Bool(true)),
                    )
                    .await?,
                );
            }
            all_20
        }))
    })
}

/// `persistence.sqlite.conversation._store.stored_reads:transcript_segment_page`
fn transcript_segment_page(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let segment = locals.shared("segment");
        let latest = locals.shared("latest");
        let after = locals.shared("after");
        let count = locals.shared("count");
        let inclusive = locals.shared("inclusive");
        let read = world.closure("persistence.sqlite.conversation._store.stored_reads:transcript_segment_page.<locals>.read", &[], transcript_segment_page_read, vec![Param { name: "conn", kind: "", default: None }], &[("after", &after), ("count", &count), ("inclusive", &inclusive), ("latest", &latest), ("segment", &segment)]);
        call(
            world,
            "persistence.sqlite.conversation._store.stored_reads:_in_one_read",
            Args::new([holder.clone(), read.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.stored_reads:transcript_segment_page.<locals>.read`
fn transcript_segment_page_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let after = locals.shared("after");
        let count = locals.shared("count");
        let inclusive = locals.shared("inclusive");
        let latest = locals.shared("latest");
        let segment = locals.shared("segment");
        let mut position = Val::None;
        if !after.get().is_none() {
            let found = call(
                world,
                "persistence.sqlite.conversation._store.stored_reads:_transcript_cursor_slot",
                Args::new([
                    conn.clone(),
                    segment.get(),
                    item(world, &after.get(), &Val::Int(1)).await?,
                ]),
            )
            .await?;
            position = if found.is_none() {
                item(world, &after.get(), &Val::Int(0)).await?
            } else {
                found.clone()
            };
            if world.is_true(&inclusive.get()).await? {
                position = change(
                    world,
                    Op::Add,
                    &position,
                    &if world.is_true(&latest.get()).await? {
                        Val::Int(1)
                    } else {
                        Val::Int(-1)
                    },
                )
                .await?;
            }
        }
        let raw = call(
            world,
            "persistence.sqlite.conversation._store.stored_reads:_display_rows_from_conn",
            Args::new([conn.clone(), segment.get()])
                .with("limit", count.get())
                .with("latest", latest.get())
                .with("after", position.clone()),
        )
        .await?;
        let firsts = call(
            world,
            "persistence.sqlite.conversation._store.stored_reads:_transcript_durable_firsts",
            Args::new([conn.clone(), segment.get(), raw.clone()]),
        )
        .await?;
        let before = if world.is_true(&raw).await? {
            call(
                world,
                "persistence.sqlite.conversation._store.stored_reads:_display_rows_from_conn",
                Args::new([conn.clone(), segment.get()])
                    .with("limit", Val::Int(1))
                    .with("latest", Val::Bool(true))
                    .with(
                        "after",
                        call(
                            world,
                            "builtins:min",
                            Args::new([list({
                                let mut all_1 = Vec::new();
                                let mut each_2 = Each::of(world, &raw).await?;
                                while let Some(thing_3) = each_2.next(world).await? {
                                    let row = thing_3;
                                    all_1.push(item(world, &row, &text("display_order")).await?);
                                }
                                all_1
                            })]),
                        )
                        .await?,
                    ),
            )
            .await?
        } else {
            list(vec![])
        };
        Ok(Val::tuple([raw.clone(), firsts.clone(), before.clone()]))
    })
}

/// `persistence.sqlite.conversation._store.stored_reads:segment_page_messages`
fn segment_page_messages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let segment = locals.take("segment");
        let latest = locals.take("latest");
        let after = locals.take("after");
        let count = locals.take("count");
        let inclusive = locals.take("inclusive");
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.stored_reads:transcript_segment_page",
                Args::new([holder.clone(), segment.clone()])
                    .with("latest", latest.clone())
                    .with("after", after.clone())
                    .with("count", count.clone())
                    .with("inclusive", inclusive.clone()),
            )
            .await?,
        )
        .await?;
        let raw = part_1;
        let firsts = part_2;
        let before = part_3;
        let keys = {
            let new_4 = NewDict::default();
            let mut each_5 = Each::of(world, &raw).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let row = thing_6;
                new_4.put(
                    item(world, &row, &text("id")).await?,
                    Val::tuple([
                        item(world, &row, &text("display_order")).await?,
                        item(world, &firsts, &item(world, &row, &text("id")).await?).await?,
                    ]),
                );
            }
            new_4.done()
        };
        let context = set(world, {
            let mut all_7 = Vec::new();
            let mut each_8 = Each::of(world, &before).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let row = thing_9;
                all_7.push(item(world, &row, &text("id")).await?);
            }
            all_7
        })
        .await?;
        let messages = list({
            let mut all_10 = Vec::new();
            let mut each_11 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.stored_reads:_rows_to_conversation",
                    Args::new([
                        holder.clone(),
                        list({
                            let mut all_13 = Vec::new();
                            all_13.extend(world.items(&before).await?);
                            all_13.extend(world.items(&raw).await?);
                            all_13
                        }),
                    ])
                    .with("session_id", segment.clone())
                    .with("include_ancestors", Val::Bool(false))
                    .with("repair_alternation", Val::Bool(false))
                    .with("include_row_ids", Val::Bool(true)),
                )
                .await?,
            )
            .await?;
            while let Some(thing_12) = each_11.next(world).await? {
                let message = thing_12;
                if !(!contains(
                    world,
                    &context,
                    &item(world, &message, &text("_row_id")).await?,
                )
                .await?)
                {
                    continue;
                }
                all_10.push(message.clone());
            }
            all_10
        });
        let edge = if !world.is_true(&raw).await? {
            Val::None
        } else {
            item(
                world,
                &keys,
                &if world.is_true(&latest).await? {
                    item(world, &item(world, &raw, &Val::Int(0)).await?, &text("id")).await?
                } else {
                    item(world, &item(world, &raw, &Val::Int(-1)).await?, &text("id")).await?
                },
            )
            .await?
        };
        let start = call(
            world,
            "builtins:min",
            Args::new([list({
                let mut all_14 = Vec::new();
                let mut each_15 = Each::of(world, &raw).await?;
                while let Some(thing_16) = each_15.next(world).await? {
                    let row = thing_16;
                    all_14.push(item(world, &row, &text("display_order")).await?);
                }
                all_14
            })])
            .with("default", Val::None),
        )
        .await?;
        Ok(Val::tuple([
            list({
                let mut all_17 = Vec::new();
                let mut each_18 = Each::of(world, &messages).await?;
                while let Some(thing_19) = each_18.next(world).await? {
                    let message = thing_19;
                    all_17.push(Val::tuple([
                        message.clone(),
                        item(
                            world,
                            &keys,
                            &item(world, &message, &text("_row_id")).await?,
                        )
                        .await?,
                    ]));
                }
                all_17
            }),
            Val::Bool(
                equal(
                    world,
                    &call(world, "builtins:len", Args::new([raw.clone()])).await?,
                    &count,
                )
                .await?,
            ),
            edge.clone(),
            start.clone(),
        ]))
    })
}

/// `persistence.sqlite.conversation._store.stored_reads:_transcript_cursor_slot`
fn transcript_cursor_slot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let segment = locals.take("segment");
        let durable = locals.take("durable");
        let row = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.stored_reads:_CURSOR_ROW_SQL").await?, { let new_1 = NewDict::default();
new_1.put(text("sid"), segment.clone());
new_1.put(text("durable"), durable.clone());
new_1.done() }])).await?, "fetchone", Args::default()).await?;
        if row.is_none() {
            return Ok(Val::None);
        }
        if !(world
            .is_true(&item(world, &row, &text("active")).await?)
            .await?)
            && !(world
                .is_true(&item(world, &row, &text("compacted")).await?)
                .await?)
        {
            let copy = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id FROM messages WHERE session_id = ? AND display_order = ? AND display_identity = ? AND active = 1 LIMIT 1"), Val::tuple([segment.clone(), durable.clone(), item(world, &row, &text("display_identity")).await?])])).await?, "fetchone", Args::default()).await?;
            if !copy.is_none() {
                return item(world, &copy, &Val::Int(0)).await;
            }
        }
        let mut shown_ = Val::None;
        if world
            .is_true(&item(world, &row, &text("message_uid")).await?)
            .await?
        {
            shown_ = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("SELECT ");
shown_2 += &shown(world, &call(world, "persistence.sqlite.conversation._store.stored_reads:slot_sql", Args::new([text("m")])).await?, ' ', "").await?;
shown_2.push_str(" FROM messages m WHERE m.session_id = :sid AND m.message_uid = :uid AND (m.active = 1 OR m.compacted = 1)");
shown_2 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.stored_reads:DISPLAY_VISIBLE_SQL").await?, ' ', "").await?;
shown_2 += &shown(world, &call(world, "persistence.sqlite.conversation._store.stored_reads:uid_admit_sql", Args::new([conn.clone(), text("m")]).with("sid", text(":sid"))).await?, ' ', "").await?;
shown_2.push_str(" ORDER BY m.id = :durable DESC, m.id LIMIT 1");
Val::from(shown_2) }, { let new_3 = NewDict::default();
new_3.put(text("sid"), segment.clone());
new_3.put(text("uid"), item(world, &row, &text("message_uid")).await?);
new_3.put(text("durable"), durable.clone());
new_3.done() }])).await?, "fetchone", Args::default()).await?;
            if !shown_.is_none() {
                return item(world, &shown_, &Val::Int(0)).await;
            }
        } else {
            return Ok(
                if world
                    .is_true(&item(world, &row, &text("active")).await?)
                    .await?
                    || world
                        .is_true(&item(world, &row, &text("compacted")).await?)
                        .await?
                {
                    durable.clone()
                } else {
                    Val::None
                },
            );
        }
        if world
            .is_true(&item(world, &row, &text("message_uid")).await?)
            .await?
        {
            let carrier = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.stored_reads:_CURSOR_CARRIER_SQL").await?, { let new_4 = NewDict::default();
new_4.put(text("sid"), segment.clone());
new_4.put(text("uid"), item(world, &row, &text("message_uid")).await?);
new_4.done() }])).await?, "fetchone", Args::default()).await?;
            if !carrier.is_none() {
                return item(world, &carrier, &Val::Int(0)).await;
            }
        }
        shown_ = {
            let first_5 = Val::Bool(
                (equal(
                    world,
                    &item(world, &row, &text("active")).await?,
                    &Val::Int(1),
                )
                .await?)
                    || (equal(
                        world,
                        &item(world, &row, &text("compacted")).await?,
                        &Val::Int(1),
                    )
                    .await?),
            );
            if world.is_true(&first_5).await? {
                Val::Bool(!item(world, &row, &text("display_order")).await?.is_none())
            } else {
                first_5
            }
        };
        Ok(if world.is_true(&shown_).await? {
            item(world, &row, &text("display_order")).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation._store.stored_reads:_transcript_durable_firsts`
fn transcript_durable_firsts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let segment = locals.take("segment");
        let raw = locals.take("raw");
        let carriers = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &raw).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                if !(world
                    .is_true(&item(world, &row, &text("message_uid")).await?)
                    .await?
                    && (!item(world, &row, &text("timestamp")).await?.is_none()))
                {
                    continue;
                }
                all_1.push(row.clone());
            }
            all_1
        });
        let [part_10, part_11] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "builtins:list",
                    Args::new([set(world, {
                        let mut all_4 = Vec::new();
                        let mut each_5 = Each::of(world, &carriers).await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let row = thing_6;
                            all_4.push(item(world, &row, &text("message_uid")).await?);
                        }
                        all_4
                    })
                    .await?]),
                )
                .await?,
                call(
                    world,
                    "builtins:list",
                    Args::new([set(world, {
                        let mut all_7 = Vec::new();
                        let mut each_8 = Each::of(world, &carriers).await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let row = thing_9;
                            all_7.push(item(world, &row, &text("timestamp")).await?);
                        }
                        all_7
                    })
                    .await?]),
                )
                .await?,
            ]),
        )
        .await?;
        let uids = part_10;
        let carrier_stamps = part_11;
        let by_uid = if world.is_true(&carriers).await? {
            call(world, "builtins:dict", Args::new([world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_12 = String::new();
shown_12.push_str("SELECT message_uid, MIN(id) FROM messages INDEXED BY idx_messages_session_active WHERE session_id = ? AND active = 0 AND timestamp IN (");
shown_12 += &shown(world, &call(world, "persistence.sqlite.conversation._store.stored_reads:_placeholders", Args::new([carrier_stamps.clone()])).await?, ' ', "").await?;
shown_12.push_str(") AND message_uid IN (");
shown_12 += &shown(world, &call(world, "persistence.sqlite.conversation._store.stored_reads:_placeholders", Args::new([uids.clone()])).await?, ' ', "").await?;
shown_12.push_str(") GROUP BY message_uid");
Val::from(shown_12) }, Val::tuple({ let mut all_13 = Vec::new();
all_13.push(segment.clone());
all_13.extend(world.items(&carrier_stamps).await?);
all_13.extend(world.items(&uids).await?);
all_13 })])).await?, "fetchall", Args::default()).await?])).await?
        } else {
            NewDict::default().done()
        };
        let multiple = if world.is_true(&by_uid).await? {
            set(world, { let mut all_14 = Vec::new();
let mut each_15 = Each::of(world, &world.call(&conn, "execute", Args::new([{ let mut shown_17 = String::new();
shown_17.push_str("SELECT message_uid FROM messages WHERE session_id = ? AND active = 1 AND message_uid IN (");
shown_17 += &shown(world, &call(world, "persistence.sqlite.conversation._store.stored_reads:_placeholders", Args::new([uids.clone()])).await?, ' ', "").await?;
shown_17.push_str(") GROUP BY message_uid HAVING COUNT(*) > 1");
Val::from(shown_17) }, Val::tuple({ let mut all_18 = Vec::new();
all_18.push(segment.clone());
all_18.extend(world.items(&uids).await?);
all_18 })])).await?).await?;
while let Some(thing_16) = each_15.next(world).await? {
let r = thing_16;
all_14.push(item(world, &r, &Val::Int(0)).await?);
}
all_14 }).await?
        } else {
            call(world, "builtins:set", Args::default()).await?
        };
        let legacy = if world.is_true(&carriers).await? {
            call(world, "builtins:dict", Args::new([world.call(&conn, "execute", Args::new([text("SELECT m.id, old.id FROM messages m JOIN messages old ON old.id = m.display_order WHERE m.id IN (SELECT value FROM json_each(?)) AND m.session_id = old.session_id AND old.active = 0 AND old.compacted = 0 AND old.display_identity = m.display_identity"), Val::tuple([call(world, "json:dumps", Args::new([list({ let mut all_19 = Vec::new();
let mut each_20 = Each::of(world, &carriers).await?;
while let Some(thing_21) = each_20.next(world).await? {
let row = thing_21;
all_19.push(item(world, &row, &text("id")).await?);
}
all_19 })])).await?])])).await?])).await?
        } else {
            NewDict::default().done()
        };
        Ok({
            let new_22 = NewDict::default();
            let mut each_23 = Each::of(world, &raw).await?;
            while let Some(thing_24) = each_23.next(world).await? {
                let row = thing_24;
                new_22.put(
                    item(world, &row, &text("id")).await?,
                    if contains(
                        world,
                        &multiple,
                        &item(world, &row, &text("message_uid")).await?,
                    )
                    .await?
                    {
                        item(world, &row, &text("display_order")).await?
                    } else {
                        call(
                            world,
                            "builtins:min",
                            Args::new([
                                item(world, &row, &text("display_order")).await?,
                                world
                                    .call(
                                        &by_uid,
                                        "get",
                                        Args::new([
                                            item(world, &row, &text("message_uid")).await?,
                                            item(world, &row, &text("id")).await?,
                                        ]),
                                    )
                                    .await?,
                                world
                                    .call(
                                        &legacy,
                                        "get",
                                        Args::new([
                                            item(world, &row, &text("id")).await?,
                                            item(world, &row, &text("id")).await?,
                                        ]),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?
                    },
                );
            }
            new_22.done()
        })
    })
}

/// `persistence.sqlite.conversation._store.stored_reads:transcript_tool_calls_before`
fn transcript_tool_calls_before(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let segment_ids = locals.take("segment_ids");
        let before_id = locals.take("before_id");
        let limit = locals.take("limit");
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
return Ok(Flow::Return(list({ let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT tool_calls, tool_call_uids FROM messages WHERE session_id IN (SELECT value FROM json_each(?)) AND role = 'assistant' AND tool_calls IS NOT NULL AND id < ? ORDER BY id DESC LIMIT ?"), Val::tuple([call(world, "json:dumps", Args::new([call(world, "builtins:list", Args::new([segment_ids.clone()])).await?])).await?, call(world, "builtins:int", Args::new([before_id.clone()])).await?, call(world, "builtins:int", Args::new([limit.clone()])).await?])])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let row = thing_6;
all_4.push(call(world, "builtins:tuple", Args::new([row.clone()])).await?);
}
all_4 })));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.stored_reads:sessions_in_workspace`
fn sessions_in_workspace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_ids = locals.take("session_ids");
        let workspace = locals.take("workspace");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.stored_reads:_workspace_key_clause",
                Args::new([workspace.clone()]),
            )
            .await?,
        )
        .await?;
        let clause = part_1;
        let params = part_2;
        let mut rows = Val::None;
        let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_5 = enter(world, &scope_3).await?;
        let done_4 = block(async {
let conn = entered_5;
rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("SELECT s.id FROM sessions s WHERE s.id IN (SELECT value FROM json_each(?)) AND ");
shown_6 += &shown(world, &clause, ' ', "").await?;
Val::from(shown_6) }, Val::tuple({ let mut all_7 = Vec::new();
all_7.push(call(world, "json:dumps", Args::new([call(world, "builtins:list", Args::new([session_ids.clone()])).await?])).await?);
all_7.extend(world.items(&params).await?);
all_7 })])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_3, done_4).await?;
        set(world, {
            let mut all_8 = Vec::new();
            let mut each_9 = Each::of(world, &rows).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let row = thing_10;
                all_8.push(item(world, &row, &Val::Int(0)).await?);
            }
            all_8
        })
        .await
    })
}

/// `persistence.sqlite.conversation._store.stored_reads:_last_reply`
fn last_reply(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let candidates = locals.take("candidates");
        let mut each_1 = Each::of(world, &candidates).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5] = unpack(world, &thing_2).await?;
            let content = part_3;
            let summary = part_4;
            let tool_calls = part_5;
            let shown_ = call(world, "persistence.sqlite.conversation._store.stored_reads:project_compaction_message_for_display", Args::new([{ let new_6 = NewDict::default();
new_6.put(text("role"), text("assistant"));
new_6.put(text("content"), content.clone());
new_6.put(text("_compressed_summary"), summary.clone());
new_6.put(text("tool_calls"), tool_calls.clone());
new_6.done() }])).await?;
            let text_ = if !shown_.is_none() {
                call(
                    world,
                    "persistence.sqlite.conversation._store.stored_reads:_shape_preview",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation._store.stored_reads:flatten_message_text",
                        Args::new([item(world, &shown_, &text("content")).await?]),
                    )
                    .await?]),
                )
                .await?
            } else {
                text("")
            };
            if world.is_true(&text_).await? {
                return Ok(text_.clone());
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.stored_reads:picker_session_facts`
fn picker_session_facts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let root_ids = locals.take("root_ids");
        let mut unlisted_ids = locals.take("unlisted_ids");
        let segment_ids = locals.take("segment_ids");
        unlisted_ids = call(world, "builtins:list", Args::new([unlisted_ids.clone()])).await?;
        let mut roots = Val::None;
        let mut unlisted = Val::None;
        let mut replies = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
roots = { let new_4 = NewDict::default();
let mut each_5 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, cwd, git_repo_root FROM sessions WHERE id IN (SELECT value FROM json_each(?))"), Val::tuple([call(world, "persistence.sqlite.conversation._store.stored_reads:_ids", Args::new([root_ids.clone()])).await?])])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let row = thing_6;
new_4.put(item(world, &row, &text("id")).await?, call(world, "builtins:dict", Args::new([row.clone()])).await?);
}
new_4.done() };
unlisted = if world.is_true(&unlisted_ids).await? { { let new_7 = NewDict::default();
let mut each_8 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_10 = String::new();
shown_10.push_str("SELECT s.id, s.git_branch, s.pinned, ");
shown_10 += &shown(world, &call(world, "persistence.sqlite.conversation._store.stored_reads:_sql_preview_raw", Args::new([text("s.id")])).await?, ' ', "").await?;
shown_10.push_str(", ");
shown_10 += &shown(world, &call(world, "persistence.sqlite.conversation._store.stored_reads:_sql_session_last_active", Args::new([text("s")])).await?, ' ', "").await?;
shown_10.push_str(" AS last_active FROM sessions s WHERE s.id IN (SELECT value FROM json_each(?))");
Val::from(shown_10) }, Val::tuple([call(world, "persistence.sqlite.conversation._store.stored_reads:_ids", Args::new([unlisted_ids.clone()])).await?])])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_9) = each_8.next(world).await? {
let row = thing_9;
new_7.put(item(world, &row, &text("id")).await?, call(world, "builtins:dict", Args::new([row.clone()])).await?);
}
new_7.done() } } else { NewDict::default().done() };
let sql = world.call(&world.look_up("persistence.sqlite.conversation._store.stored_reads:_LAST_REPLIES_SQL").await?, "format", Args::default().with("visible", world.look_up("persistence.sqlite.conversation._store.stored_reads:DISPLAY_VISIBLE_SQL").await?)).await?;
replies = { let new_11 = NewDict::default();
let mut each_12 = Each::of(world, &call(world, "builtins:set", Args::new([segment_ids.clone()])).await?).await?;
while let Some(thing_13) = each_12.next(world).await? {
let segment = thing_13;
new_11.put(segment.clone(), list({ let mut all_14 = Vec::new();
let mut each_15 = Each::of(world, &world.call(&conn, "execute", Args::new([sql.clone(), Val::tuple([segment.clone()])])).await?).await?;
while let Some(thing_16) = each_15.next(world).await? {
let [part_17, part_18, part_19] = unpack(world, &thing_16).await?;
let content = part_17;
let summary = part_18;
let tool_calls = part_19;
all_14.push(Val::tuple([call(world, "persistence.sqlite.conversation._store.stored_reads:_decode_content", Args::new([content.clone()])).await?, call(world, "builtins:bool", Args::new([summary.clone()])).await?, tool_calls.clone()]));
}
all_14 }));
}
new_11.done() };
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::tuple([roots.clone(), unlisted.clone(), {
            let new_20 = NewDict::default();
            let mut each_21 = Each::of(
                world,
                &world.call(&replies, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_22) = each_21.next(world).await? {
                let [part_23, part_24] = unpack(world, &thing_22).await?;
                let segment = part_23;
                let candidates = part_24;
                new_20.put(
                    segment.clone(),
                    call(
                        world,
                        "persistence.sqlite.conversation._store.stored_reads:_last_reply",
                        Args::new([candidates.clone()]),
                    )
                    .await?,
                );
            }
            new_20.done()
        }]))
    })
}

/// `persistence.sqlite.conversation._store.stored_reads:session_current_segments`
fn session_current_segments(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_ids = locals.take("session_ids");
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation._store.stored_reads:current_segments_on",
                    Args::new([holder.clone(), conn.clone(), session_ids.clone()]),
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

/// `persistence.sqlite.conversation._store.stored_reads:current_segments_on`
fn current_segments_on(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_ids = locals.take("session_ids");
        let target_expr = call(
            world,
            "persistence.sqlite.conversation._store.stored_reads:local_policy_target_expr",
            Args::new([text("m.value")]),
        )
        .await?;
        let rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT s.id, s.end_reason, (SELECT ");
shown_1 += &shown(world, &target_expr, ' ', "").await?;
shown_1.push_str(" FROM state_meta m WHERE m.key GLOB ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.stored_reads:LOCAL_POLICY_GLOB_LITERAL").await?, ' ', "").await?;
shown_1.push_str(" AND m.key >= ? || s.id AND m.key <= ? || s.id) AS entry FROM sessions s WHERE s.id IN (SELECT value FROM json_each(?))");
Val::from(shown_1) }, Val::tuple([world.look_up("persistence.sqlite.conversation._store.stored_reads:POLICY_PREFIX").await?, world.look_up("persistence.sqlite.conversation._store.stored_reads:POLICY_PREFIX").await?, call(world, "persistence.sqlite.conversation._store.stored_reads:_ids", Args::new([session_ids.clone()])).await?])])).await?, "fetchall", Args::default()).await?;
        Ok({
            let new_2 = NewDict::default();
            let mut each_3 = Each::of(world, &rows).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let row = thing_4;
                new_2.put(item(world, &row, &text("id")).await?, { let first_5 = item(world, &row, &text("entry")).await?;
if world.is_true(&first_5).await? { first_5 } else { if equal(world, &item(world, &row, &text("end_reason")).await?, &text("compression")).await? { call(world, "persistence.sqlite.conversation._store.stored_reads:_compression_tip_on", Args::new([holder.clone(), conn.clone(), item(world, &row, &text("id")).await?])).await? } else { item(world, &row, &text("id")).await? } } });
            }
            new_2.done()
        })
    })
}

/// `persistence.sqlite.conversation._store.stored_reads:subagent_session_ids`
fn subagent_session_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let subagent_id = locals.take("subagent_id");
        let marker_key = locals.take("marker_key");
        let rows = world.call(&holder, "_read_all", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT id FROM sessions WHERE source = 'subagent' AND ");
shown_1 += &shown(world, &call(world, "persistence.sqlite.conversation._store.stored_reads:_sql_json_extract", Args::new([text("model_config"), op(world, Op::Add, &text("$."), &marker_key).await?])).await?, ' ', "").await?;
shown_1.push_str(" = ? ORDER BY started_at DESC, id DESC");
Val::from(shown_1) }, Val::tuple([subagent_id.clone()])])).await?;
        Ok(list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &rows).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let row = thing_4;
                all_2.push(item(world, &row, &text("id")).await?);
            }
            all_2
        }))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.stored_reads:_ids",
        ids
    ),
    code!(
        "persistence.sqlite.conversation._store.stored_reads:display_generations",
        display_generations
    ),
    code!(
        "persistence.sqlite.conversation._store.stored_reads:transcript_lineage_ids",
        transcript_lineage_ids
    ),
    code!(
        "persistence.sqlite.conversation._store.stored_reads:transcript_cursor_state",
        transcript_cursor_state
    ),
    code!(
        "persistence.sqlite.conversation._store.stored_reads:transcript_display_index_complete",
        transcript_display_index_complete
    ),
    code!(
        "persistence.sqlite.conversation._store.stored_reads:transcript_handoff_rows",
        transcript_handoff_rows
    ),
    code!(
        "persistence.sqlite.conversation._store.stored_reads:transcript_handoffs_shown_before",
        transcript_handoffs_shown_before
    ),
    code!(
        "persistence.sqlite.conversation._store.stored_reads:transcript_segment_page",
        transcript_segment_page
    ),
    code!(
        "persistence.sqlite.conversation._store.stored_reads:transcript_segment_page.<locals>.read",
        transcript_segment_page_read
    ),
    code!(
        "persistence.sqlite.conversation._store.stored_reads:segment_page_messages",
        segment_page_messages
    ),
    code!(
        "persistence.sqlite.conversation._store.stored_reads:_transcript_cursor_slot",
        transcript_cursor_slot
    ),
    code!(
        "persistence.sqlite.conversation._store.stored_reads:_transcript_durable_firsts",
        transcript_durable_firsts
    ),
    code!(
        "persistence.sqlite.conversation._store.stored_reads:transcript_tool_calls_before",
        transcript_tool_calls_before
    ),
    code!(
        "persistence.sqlite.conversation._store.stored_reads:sessions_in_workspace",
        sessions_in_workspace
    ),
    code!(
        "persistence.sqlite.conversation._store.stored_reads:_last_reply",
        last_reply
    ),
    code!(
        "persistence.sqlite.conversation._store.stored_reads:picker_session_facts",
        picker_session_facts
    ),
    code!(
        "persistence.sqlite.conversation._store.stored_reads:session_current_segments",
        session_current_segments
    ),
    code!(
        "persistence.sqlite.conversation._store.stored_reads:current_segments_on",
        current_segments_on
    ),
    code!(
        "persistence.sqlite.conversation._store.stored_reads:subagent_session_ids",
        subagent_session_ids
    ),
];
