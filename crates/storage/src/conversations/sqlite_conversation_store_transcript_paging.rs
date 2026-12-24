//! `persistence.sqlite.conversation._store.transcript_paging` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.transcript_paging:_validate_page_args`
fn validate_page_args(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let after_id = locals.take("after_id");
        let latest = locals.take("latest");
        let offset = locals.take("offset");
        let include_compacted = locals.take("include_compacted");
        let include_ancestors = locals.take("include_ancestors");
        let tool_preview_chars = locals.take("tool_preview_chars");
        let before_cursor = locals.take("before_cursor");
        let session_ids = locals.take("session_ids");
        let view = locals.take("view");
        if !after_id.is_none() && (world.is_true(&latest).await? || world.is_true(&offset).await?) {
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
        if !after_id.is_none() && world.is_true(&include_compacted).await? {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("after_id is incompatible with include_compacted (deduped display reads use offset paging)")])).await?).await);
        }
        if !after_id.is_none() && world.is_true(&include_ancestors).await? {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("after_id is incompatible with include_ancestors (merged-lineage reads use offset paging)")])).await?).await);
        }
        if !tool_preview_chars.is_none()
            && ((!is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([tool_preview_chars.clone()]),
                )
                .await?,
                &world.name("builtins:int")?,
            )) || (ordered(
                world,
                &tool_preview_chars,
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
        if before_cursor.is_none() {
            return Ok(Val::None);
        }
        if !is_same(&world.get(&before_cursor, "view").await?, &view) {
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
        if !(world
            .is_true(
                &world
                    .call(
                        &before_cursor,
                        "matches_lineage",
                        Args::new([session_ids.clone()]),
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
                        "before_cursor does not belong to this session lineage",
                    )]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.transcript_paging:_read_lineage_page`
fn read_lineage_page(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_ids = locals.take("session_ids");
        let view = locals.take("view");
        let display = locals.take("display");
        let active_clause = locals.take("active_clause");
        let limit = locals.take("limit");
        let offset = locals.take("offset");
        let latest = locals.take("latest");
        let before_cursor = locals.take("before_cursor");
        let with_pagination = locals.take("with_pagination");
        let tool_preview_chars = locals.shared("tool_preview_chars");
        let extra_whole_tool_names = locals.shared("extra_whole_tool_names");
        let tail_page = call(
            world,
            "persistence.sqlite.conversation._store.transcript_paging:read_lineage_tail_page",
            Args::new([holder.clone(), session_ids.clone()])
                .with("display", display.clone())
                .with("active_clause", active_clause.clone())
                .with("limit", limit.clone())
                .with("offset", offset.clone())
                .with("latest", latest.clone())
                .with("before_cursor", before_cursor.clone()),
        )
        .await?;
        let mut selected = Val::None;
        let mut first_ids = Val::None;
        let mut sort_positions = Val::None;
        let mut has_more = Val::None;
        if !tail_page.is_none() {
            let [part_1, part_2, part_3] = unpack(world, &tail_page).await?;
            selected = part_1;
            first_ids = part_2;
            sort_positions = part_3;
            has_more = Val::Bool(true);
        } else {
            let sql = call(
                world,
                "persistence.sqlite.conversation._store.transcript_paging:_lineage_rows_sql",
                Args::new([text("*"), session_ids.clone(), active_clause.clone()]),
            )
            .await?;
            let fetched = if world.is_true(&display).await? {
                call(
                    world,
                    "persistence.sqlite.conversation._store.transcript_paging:_display_set",
                    Args::new([holder.clone(), sql.clone(), session_ids.clone()]),
                )
                .await?
            } else {
                world
                    .call(
                        &holder,
                        "_read_all",
                        Args::new([sql.clone(), session_ids.clone()]),
                    )
                    .await?
            };
            let [part_4, part_5] = unpack(
                world,
                &Val::tuple([NewDict::default().done(), NewDict::default().done()]),
            )
            .await?;
            first_ids = part_4;
            sort_positions = part_5;
            let deduped = call(world, "persistence.sqlite.conversation._store.transcript_paging:_dedupe_display_generations", Args::new([holder.clone(), fetched.clone()]).with("drop_removed", display.clone()).with("first_ids", first_ids.clone()).with("sort_positions", sort_positions.clone())).await?;
            let [part_6, part_7] = unpack(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.transcript_paging:slice_lineage_rows",
                    Args::new([deduped.clone(), first_ids.clone(), sort_positions.clone()])
                        .with("limit", limit.clone())
                        .with("offset", offset.clone())
                        .with("latest", latest.clone())
                        .with("before_cursor", before_cursor.clone()),
                )
                .await?,
            )
            .await?;
            selected = part_6;
            has_more = part_7;
        }
        let mut next_cursor = Val::None;
        if world.is_true(&with_pagination).await?
            && world.is_true(&latest).await?
            && world.is_true(&has_more).await?
            && world.is_true(&selected).await?
        {
            let oldest_id = call(
                world,
                "builtins:int",
                Args::new([item(
                    world,
                    &item(world, &selected, &Val::Int(0)).await?,
                    &text("id"),
                )
                .await?]),
            )
            .await?;
            next_cursor = world.call(&world.look_up("persistence.sqlite.conversation._store.transcript_paging:TranscriptCursor").await?, "for_lineage", Args::default().with("position", call(world, "builtins:int", Args::new([world.call(&sort_positions, "get", Args::new([oldest_id.clone(), oldest_id.clone()])).await?])).await?).with("durable_id", call(world, "persistence.sqlite.conversation._store.transcript_paging:MessageId", Args::new([call(world, "builtins:int", Args::new([world.call(&first_ids, "get", Args::new([oldest_id.clone(), oldest_id.clone()])).await?])).await?])).await?).with("view", view.clone()).with("lineage_root", call(world, "persistence.sqlite.conversation._store.transcript_paging:SessionId", Args::new([item(world, &session_ids, &Val::Int(0)).await?])).await?)).await?;
        }
        if !tool_preview_chars.get().is_none() && world.is_true(&selected).await? {
            let with_timestamp = world
                .look_up("persistence.sqlite.conversation._store.uid_projection:with_timestamp")
                .await?;
            let stamps = {
                let new_8 = NewDict::default();
                let mut each_9 = Each::of(world, &selected).await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let r = thing_10;
                    new_8.put(
                        item(world, &r, &text("id")).await?,
                        item(world, &r, &text("timestamp")).await?,
                    );
                }
                new_8.done()
            };
            let selected_ids = Shared::of(list({
                let mut all_11 = Vec::new();
                let mut each_12 = Each::of(world, &selected).await?;
                while let Some(thing_13) = each_12.next(world).await? {
                    let r = thing_13;
                    all_11.push(
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &r, &text("id")).await?]),
                        )
                        .await?,
                    );
                }
                all_11
            }));
            selected = world.call(&holder, "_read_retrying_ioerr", Args::new([world.closure("persistence.sqlite.conversation._store.transcript_paging:_read_lineage_page.<locals>.<lambda>", &[], read_lineage_page_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("extra_whole_tool_names", &extra_whole_tool_names), ("selected_ids", &selected_ids), ("tool_preview_chars", &tool_preview_chars)])])).await?;
            selected = list({
                let mut all_14 = Vec::new();
                let mut each_15 = Each::of(world, &selected).await?;
                while let Some(thing_16) = each_15.next(world).await? {
                    let row = thing_16;
                    all_14.push(
                        world
                            .call(
                                &with_timestamp,
                                "__call__",
                                Args::new([
                                    row.clone(),
                                    item(world, &stamps, &item(world, &row, &text("id")).await?)
                                        .await?,
                                ]),
                            )
                            .await?,
                    );
                }
                all_14
            });
        }
        Ok(Val::tuple([
            selected.clone(),
            if world.is_true(&with_pagination).await? {
                has_more.clone()
            } else {
                Val::Bool(false)
            },
            next_cursor.clone(),
        ]))
    })
}

/// `persistence.sqlite.conversation._store.transcript_paging:_read_lineage_page.<locals>.<lambda>`
fn read_lineage_page_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let extra_whole_tool_names = locals.shared("extra_whole_tool_names");
        let selected_ids = locals.shared("selected_ids");
        let tool_preview_chars = locals.shared("tool_preview_chars");
        Ok(call(world, "persistence.sqlite.conversation._store.transcript_paging:fetch_rows_by_ids_with_preview", Args::new([conn.clone(), selected_ids.get()]).with("tool_preview_chars", tool_preview_chars.get()).with("extra_whole_tool_names", extra_whole_tool_names.get())).await?)
    })
}

/// `persistence.sqlite.conversation._store.transcript_paging:_read_indexed_display_page`
fn read_indexed_display_page(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.shared("session_id");
        let limit = locals.shared("limit");
        let offset = locals.shared("offset");
        let latest = locals.shared("latest");
        let before_cursor = locals.shared("before_cursor");
        let with_pagination = locals.shared("with_pagination");
        let tool_preview_chars = locals.shared("tool_preview_chars");
        let extra_whole_tool_names = locals.shared("extra_whole_tool_names");
        let want_more = Shared::of({
            let first_3 = with_pagination.get();
            if world.is_true(&first_3).await? {
                {
                    let first_2 = Val::Bool(!limit.get().is_none());
                    if world.is_true(&first_2).await? {
                        {
                            let first_1 = Val::Bool(
                                ordered(
                                    world,
                                    &limit.get(),
                                    &Val::Int(0),
                                    std::cmp::Ordering::is_ge,
                                )
                                .await?,
                            );
                            if world.is_true(&first_1).await? {
                                Val::Bool(
                                    ordered(
                                        world,
                                        &offset.get(),
                                        &Val::Int(0),
                                        std::cmp::Ordering::is_ge,
                                    )
                                    .await?,
                                )
                            } else {
                                first_1
                            }
                        }
                    } else {
                        first_2
                    }
                }
            } else {
                first_3
            }
        });
        let probe_limit = Shared::of(
            if world.is_true(&want_more.get()).await? && !limit.get().is_none() {
                op(world, Op::Add, &limit.get(), &Val::Int(1)).await?
            } else {
                limit.get()
            },
        );
        let read = world.closure("persistence.sqlite.conversation._store.transcript_paging:_read_indexed_display_page.<locals>._read", &[], read_indexed_display_page_read, vec![Param { name: "conn", kind: "", default: None }], &[("before_cursor", &before_cursor), ("extra_whole_tool_names", &extra_whole_tool_names), ("latest", &latest), ("limit", &limit), ("offset", &offset), ("probe_limit", &probe_limit), ("session_id", &session_id), ("tool_preview_chars", &tool_preview_chars), ("want_more", &want_more), ("with_pagination", &with_pagination)]);
        call(
            world,
            "persistence.sqlite.conversation._store.transcript_paging:_in_one_read",
            Args::new([holder.clone(), read.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.transcript_paging:_read_indexed_display_page.<locals>._read`
fn read_indexed_display_page_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let before_cursor = locals.shared("before_cursor");
        let extra_whole_tool_names = locals.shared("extra_whole_tool_names");
        let latest = locals.shared("latest");
        let limit = locals.shared("limit");
        let offset = locals.shared("offset");
        let probe_limit = locals.shared("probe_limit");
        let session_id = locals.shared("session_id");
        let tool_preview_chars = locals.shared("tool_preview_chars");
        let want_more = locals.shared("want_more");
        let with_pagination = locals.shared("with_pagination");
        let mut after_slot = Val::None;
        if !before_cursor.get().is_none() {
            let found = call(
                world,
                "persistence.sqlite.conversation._store.transcript_paging:_transcript_cursor_slot",
                Args::new([
                    conn.clone(),
                    session_id.get(),
                    call(
                        world,
                        "builtins:int",
                        Args::new([world.get(&before_cursor.get(), "durable_id").await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
            after_slot = if found.is_none() {
                world.get(&before_cursor.get(), "position").await?
            } else {
                found.clone()
            };
        }
        let raw = call(
            world,
            "persistence.sqlite.conversation._store.transcript_paging:_display_rows_from_conn",
            Args::new([conn.clone(), session_id.get()])
                .with("limit", probe_limit.get())
                .with("offset", offset.get())
                .with("latest", latest.get())
                .with("after", after_slot.clone())
                .with("tool_preview_chars", tool_preview_chars.get())
                .with("extra_whole_tool_names", extra_whole_tool_names.get()),
        )
        .await?;
        let has_more = {
            let first_2 = want_more.get();
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(!limit.get().is_none());
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            ordered(
                                world,
                                &call(world, "builtins:len", Args::new([raw.clone()])).await?,
                                &limit.get(),
                                std::cmp::Ordering::is_gt,
                            )
                            .await?,
                        )
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        };
        let selected = if world.is_true(&has_more).await? && !limit.get().is_none() {
            if world.is_true(&latest.get()).await? {
                item(
                    world,
                    &raw,
                    &slice(
                        world,
                        negative(world, &limit.get()).await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?
            } else {
                item(
                    world,
                    &raw,
                    &slice(world, Val::None, limit.get(), Val::None).await?,
                )
                .await?
            }
        } else {
            raw.clone()
        };
        let mut next_cursor = Val::None;
        if world.is_true(&with_pagination.get()).await?
            && world.is_true(&latest.get()).await?
            && world.is_true(&has_more).await?
            && world.is_true(&selected).await?
        {
            let oldest = item(world, &selected, &Val::Int(0)).await?;
            let durable = item(world, &call(world, "persistence.sqlite.conversation._store.transcript_paging:_transcript_durable_firsts", Args::new([conn.clone(), session_id.get(), list(vec![oldest.clone()])])).await?, &item(world, &oldest, &text("id")).await?).await?;
            next_cursor = world.call(&world.look_up("persistence.sqlite.conversation._store.transcript_paging:TranscriptCursor").await?, "for_lineage", Args::default().with("position", call(world, "builtins:int", Args::new([item(world, &oldest, &text("display_order")).await?])).await?).with("durable_id", call(world, "persistence.sqlite.conversation._store.transcript_paging:MessageId", Args::new([call(world, "builtins:int", Args::new([durable.clone()])).await?])).await?).with("view", world.get(&world.look_up("persistence.sqlite.conversation._store.transcript_paging:TranscriptView").await?, "DISPLAY").await?).with("lineage_root", call(world, "persistence.sqlite.conversation._store.transcript_paging:SessionId", Args::new([session_id.get()])).await?)).await?;
        }
        Ok(Val::tuple([
            selected.clone(),
            has_more.clone(),
            next_cursor.clone(),
        ]))
    })
}

/// `persistence.sqlite.conversation._store.transcript_paging:_read_plain_page`
fn read_plain_page(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.shared("session_id");
        let view = locals.take("view");
        let active_clause = locals.shared("active_clause");
        let limit = locals.take("limit");
        let offset = locals.shared("offset");
        let latest = locals.shared("latest");
        let after_id = locals.shared("after_id");
        let before_cursor = locals.take("before_cursor");
        let with_pagination = locals.take("with_pagination");
        let tool_preview_chars = locals.shared("tool_preview_chars");
        let extra_whole_tool_names = locals.shared("extra_whole_tool_names");
        let before_id = Shared::of(if before_cursor.is_none() {
            Val::None
        } else {
            call(
                world,
                "builtins:int",
                Args::new([world.get(&before_cursor, "durable_id").await?]),
            )
            .await?
        });
        let want_more = {
            let first_3 = with_pagination.clone();
            if world.is_true(&first_3).await? {
                {
                    let first_2 = Val::Bool(!limit.is_none());
                    if world.is_true(&first_2).await? {
                        {
                            let first_1 = Val::Bool(
                                ordered(world, &limit, &Val::Int(0), std::cmp::Ordering::is_ge)
                                    .await?,
                            );
                            if world.is_true(&first_1).await? {
                                Val::Bool(
                                    ordered(
                                        world,
                                        &offset.get(),
                                        &Val::Int(0),
                                        std::cmp::Ordering::is_ge,
                                    )
                                    .await?,
                                )
                            } else {
                                first_1
                            }
                        }
                    } else {
                        first_2
                    }
                }
            } else {
                first_3
            }
        };
        let probe_limit = Shared::of(if world.is_true(&want_more).await? && !limit.is_none() {
            op(world, Op::Add, &limit, &Val::Int(1)).await?
        } else {
            limit.clone()
        });
        let mut raw = Val::None;
        if !tool_preview_chars.get().is_none() {
            raw = world.call(&holder, "_read_retrying_ioerr", Args::new([world.closure("persistence.sqlite.conversation._store.transcript_paging:_read_plain_page.<locals>.<lambda>", &[], read_plain_page_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("active_clause", &active_clause), ("after_id", &after_id), ("before_id", &before_id), ("extra_whole_tool_names", &extra_whole_tool_names), ("latest", &latest), ("offset", &offset), ("probe_limit", &probe_limit), ("session_id", &session_id), ("tool_preview_chars", &tool_preview_chars)])])).await?;
        } else {
            let bound_clause = if !after_id.get().is_none() {
                text(" AND id > ?")
            } else {
                if !before_id.get().is_none() {
                    text(" AND id < ?")
                } else {
                    text("")
                }
            };
            let params = list(vec![session_id.get()]);
            if !after_id.get().is_none() {
                world
                    .call(&params, "append", Args::new([after_id.get()]))
                    .await?;
            } else if !before_id.get().is_none() {
                world
                    .call(&params, "append", Args::new([before_id.get()]))
                    .await?;
            }
            let mut sql = {
                let mut shown_4 = String::new();
                shown_4.push_str("SELECT * FROM messages WHERE session_id = ?");
                shown_4 += &shown(world, &active_clause.get(), ' ', "").await?;
                shown_4 += &shown(world, &bound_clause, ' ', "").await?;
                shown_4.push_str(" ORDER BY id ");
                shown_4 += &shown(
                    world,
                    &if world.is_true(&latest.get()).await? {
                        text("DESC")
                    } else {
                        text("ASC")
                    },
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_4)
            };
            if !probe_limit.get().is_none() || world.is_true(&offset.get()).await? {
                sql = change(world, Op::Add, &sql, &text(" LIMIT ? OFFSET ?")).await?;
                world
                    .call(
                        &params,
                        "extend",
                        Args::new([list(vec![
                            if probe_limit.get().is_none() {
                                Val::Int(-1)
                            } else {
                                probe_limit.get()
                            },
                            offset.get(),
                        ])]),
                    )
                    .await?;
            }
            raw = world
                .call(
                    &holder,
                    "_read_all",
                    Args::new([sql.clone(), params.clone()]),
                )
                .await?;
        }
        if world.is_true(&latest.get()).await? {
            world.call(&raw, "reverse", Args::default()).await?;
        }
        let has_more = {
            let first_6 = want_more.clone();
            if world.is_true(&first_6).await? {
                {
                    let first_5 = Val::Bool(!limit.is_none());
                    if world.is_true(&first_5).await? {
                        Val::Bool(
                            ordered(
                                world,
                                &call(world, "builtins:len", Args::new([raw.clone()])).await?,
                                &limit,
                                std::cmp::Ordering::is_gt,
                            )
                            .await?,
                        )
                    } else {
                        first_5
                    }
                }
            } else {
                first_6
            }
        };
        let selected = if world.is_true(&has_more).await? && !limit.is_none() {
            if world.is_true(&latest.get()).await? {
                item(
                    world,
                    &raw,
                    &slice(world, negative(world, &limit).await?, Val::None, Val::None).await?,
                )
                .await?
            } else {
                item(
                    world,
                    &raw,
                    &slice(world, Val::None, limit.clone(), Val::None).await?,
                )
                .await?
            }
        } else {
            raw.clone()
        };
        let mut next_cursor = Val::None;
        if world.is_true(&with_pagination).await?
            && world.is_true(&latest.get()).await?
            && world.is_true(&has_more).await?
            && world.is_true(&selected).await?
        {
            let oldest_id = call(
                world,
                "builtins:int",
                Args::new([item(
                    world,
                    &item(world, &selected, &Val::Int(0)).await?,
                    &text("id"),
                )
                .await?]),
            )
            .await?;
            next_cursor = world.call(&world.look_up("persistence.sqlite.conversation._store.transcript_paging:TranscriptCursor").await?, "for_lineage", Args::default().with("position", oldest_id.clone()).with("durable_id", call(world, "persistence.sqlite.conversation._store.transcript_paging:MessageId", Args::new([oldest_id.clone()])).await?).with("view", view.clone()).with("lineage_root", call(world, "persistence.sqlite.conversation._store.transcript_paging:SessionId", Args::new([session_id.get()])).await?)).await?;
        }
        Ok(Val::tuple([
            selected.clone(),
            has_more.clone(),
            next_cursor.clone(),
        ]))
    })
}

/// `persistence.sqlite.conversation._store.transcript_paging:_read_plain_page.<locals>.<lambda>`
fn read_plain_page_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let active_clause = locals.shared("active_clause");
        let after_id = locals.shared("after_id");
        let before_id = locals.shared("before_id");
        let extra_whole_tool_names = locals.shared("extra_whole_tool_names");
        let latest = locals.shared("latest");
        let offset = locals.shared("offset");
        let probe_limit = locals.shared("probe_limit");
        let session_id = locals.shared("session_id");
        let tool_preview_chars = locals.shared("tool_preview_chars");
        Ok(call(
            world,
            "persistence.sqlite.conversation._store.transcript_paging:read_plain_rows_with_preview",
            Args::new([conn.clone(), session_id.get()])
                .with("active_clause", active_clause.get())
                .with("limit", probe_limit.get())
                .with("offset", offset.get())
                .with("latest", latest.get())
                .with("after_id", after_id.get())
                .with("before_id", before_id.get())
                .with("tool_preview_chars", tool_preview_chars.get())
                .with("extra_whole_tool_names", extra_whole_tool_names.get()),
        )
        .await?)
    })
}

/// `persistence.sqlite.conversation._store.transcript_paging:get_messages_page`
fn get_messages_page(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let view = locals.take("view");
        let mut include_inactive = locals.take("include_inactive");
        let mut include_compacted = locals.take("include_compacted");
        let limit = locals.take("limit");
        let offset = locals.take("offset");
        let latest = locals.take("latest");
        let after_id = locals.take("after_id");
        let before_cursor = locals.take("before_cursor");
        let include_ancestors = locals.take("include_ancestors");
        let tool_preview_chars = locals.take("tool_preview_chars");
        let extra_whole_tool_names = locals.take("extra_whole_tool_names");
        let with_pagination = locals.take("with_pagination");
        let mut effective_view = Val::None;
        if !view.is_none() {
            include_inactive = Val::Bool(is_same(&view, &world.get(&world.look_up("persistence.sqlite.conversation._store.transcript_paging:TranscriptView").await?, "ALL").await?));
            include_compacted = Val::Bool(is_same(&view, &world.get(&world.look_up("persistence.sqlite.conversation._store.transcript_paging:TranscriptView").await?, "DISPLAY").await?));
            effective_view = view.clone();
        } else {
            effective_view = if world.is_true(&include_inactive).await? {
                world.get(&world.look_up("persistence.sqlite.conversation._store.transcript_paging:TranscriptView").await?, "ALL").await?
            } else {
                if world.is_true(&include_compacted).await? {
                    world.get(&world.look_up("persistence.sqlite.conversation._store.transcript_paging:TranscriptView").await?, "DISPLAY").await?
                } else {
                    world.get(&world.look_up("persistence.sqlite.conversation._store.transcript_paging:TranscriptView").await?, "ACTIVE").await?
                }
            };
        }
        let active_clause = call(
            world,
            "persistence.sqlite.conversation._store.transcript_paging:_active_clause",
            Args::new([include_inactive.clone(), include_compacted.clone()]),
        )
        .await?;
        let session_ids = if world.is_true(&include_ancestors).await? {
            call(
                world,
                "persistence.sqlite.conversation._store.transcript_paging:_resume_lineage_ids",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?
        } else {
            list(vec![session_id.clone()])
        };
        call(
            world,
            "persistence.sqlite.conversation._store.transcript_paging:_validate_page_args",
            Args::default()
                .with("after_id", after_id.clone())
                .with("latest", latest.clone())
                .with("offset", offset.clone())
                .with("include_compacted", include_compacted.clone())
                .with("include_ancestors", include_ancestors.clone())
                .with("tool_preview_chars", tool_preview_chars.clone())
                .with("before_cursor", before_cursor.clone())
                .with("session_ids", session_ids.clone())
                .with("view", effective_view.clone()),
        )
        .await?;
        if equal(world, &limit, &Val::Int(0)).await? {
            return Ok(Val::tuple([list(vec![]), Val::Bool(false), Val::None]));
        }
        let mut rows = Val::None;
        let mut has_more = Val::None;
        let mut next_cursor = Val::None;
        if ordered(world, &call(world, "builtins:len", Args::new([session_ids.clone()])).await?, &Val::Int(1), std::cmp::Ordering::is_gt).await? {
let [part_2, part_3, part_4] = unpack(world, &call(world, "persistence.sqlite.conversation._store.transcript_paging:_read_lineage_page", Args::new([holder.clone(), session_ids.clone()]).with("view", effective_view.clone()).with("display", { let first_1 = include_compacted.clone();
if world.is_true(&first_1).await? { Val::Bool(!world.is_true(&include_inactive).await?) } else { first_1 } }).with("active_clause", active_clause.clone()).with("limit", limit.clone()).with("offset", offset.clone()).with("latest", latest.clone()).with("before_cursor", before_cursor.clone()).with("with_pagination", with_pagination.clone()).with("tool_preview_chars", tool_preview_chars.clone()).with("extra_whole_tool_names", extra_whole_tool_names.clone())).await?).await?;
rows = part_2;
has_more = part_3;
next_cursor = part_4;
} else if world.is_true(&include_compacted).await? && !world.is_true(&include_inactive).await? && world.is_true(&call(world, "persistence.sqlite.conversation._store.transcript_paging:_ensure_display_order", Args::new([holder.clone(), session_id.clone()])).await?).await? {
let [part_5, part_6, part_7] = unpack(world, &call(world, "persistence.sqlite.conversation._store.transcript_paging:_read_indexed_display_page", Args::new([holder.clone(), session_id.clone()]).with("limit", limit.clone()).with("offset", offset.clone()).with("latest", latest.clone()).with("before_cursor", before_cursor.clone()).with("with_pagination", with_pagination.clone()).with("tool_preview_chars", tool_preview_chars.clone()).with("extra_whole_tool_names", extra_whole_tool_names.clone())).await?).await?;
rows = part_5;
has_more = part_6;
next_cursor = part_7;
} else if world.is_true(&include_compacted).await? {
let legacy_key = if before_cursor.is_none() { Val::None } else { Val::tuple([world.get(&before_cursor, "position").await?, call(world, "builtins:int", Args::new([world.get(&before_cursor, "durable_id").await?])).await?]) };
let [part_8, part_9, part_10] = unpack(world, &call(world, "persistence.sqlite.conversation._store.transcript_paging:legacy_display_page_with_cursor", Args::new([holder.clone(), session_id.clone()]).with("active_clause", active_clause.clone()).with("limit", limit.clone()).with("offset", offset.clone()).with("latest", latest.clone()).with("before_cursor", legacy_key.clone()).with("tool_preview_chars", tool_preview_chars.clone()).with("extra_whole_tool_names", extra_whole_tool_names.clone())).await?).await?;
rows = part_8;
has_more = part_9;
let cursor_key = part_10;
if !world.is_true(&with_pagination).await? {
let [part_11, part_12] = unpack(world, &Val::tuple([Val::Bool(false), Val::None])).await?;
has_more = part_11;
next_cursor = part_12;
}
else {
next_cursor = if cursor_key.is_none() { Val::None } else { world.call(&world.look_up("persistence.sqlite.conversation._store.transcript_paging:TranscriptCursor").await?, "for_lineage", Args::default().with("position", item(world, &cursor_key, &Val::Int(0)).await?).with("durable_id", call(world, "persistence.sqlite.conversation._store.transcript_paging:MessageId", Args::new([item(world, &cursor_key, &Val::Int(1)).await?])).await?).with("view", effective_view.clone()).with("lineage_root", call(world, "persistence.sqlite.conversation._store.transcript_paging:SessionId", Args::new([session_id.clone()])).await?)).await? };
}
}
else {
let [part_13, part_14, part_15] = unpack(world, &call(world, "persistence.sqlite.conversation._store.transcript_paging:_read_plain_page", Args::new([holder.clone(), session_id.clone()]).with("view", effective_view.clone()).with("active_clause", active_clause.clone()).with("limit", limit.clone()).with("offset", offset.clone()).with("latest", latest.clone()).with("after_id", after_id.clone()).with("before_cursor", before_cursor.clone()).with("with_pagination", with_pagination.clone()).with("tool_preview_chars", tool_preview_chars.clone()).with("extra_whole_tool_names", extra_whole_tool_names.clone())).await?).await?;
rows = part_13;
has_more = part_14;
next_cursor = part_15;
}
        Ok(Val::tuple([
            list({
                let mut all_16 = Vec::new();
                let mut each_17 = Each::of(world, &rows).await?;
                while let Some(thing_18) = each_17.next(world).await? {
                    let row = thing_18;
                    all_16.push(call(world, "persistence.sqlite.conversation._store.transcript_paging:_row_to_message_dict", Args::new([holder.clone(), row.clone()]).with("warn_context", text("get_messages")).with("summary_flag", Val::Bool(true))).await?);
                }
                all_16
            }),
            has_more.clone(),
            next_cursor.clone(),
        ]))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.transcript_paging:_validate_page_args",
        validate_page_args
    ),
    code!(
        "persistence.sqlite.conversation._store.transcript_paging:_read_lineage_page",
        read_lineage_page
    ),
    code!(
        "persistence.sqlite.conversation._store.transcript_paging:_read_lineage_page.<locals>.<lambda>",
        read_lineage_page_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.transcript_paging:_read_indexed_display_page",
        read_indexed_display_page
    ),
    code!(
        "persistence.sqlite.conversation._store.transcript_paging:_read_indexed_display_page.<locals>._read",
        read_indexed_display_page_read
    ),
    code!(
        "persistence.sqlite.conversation._store.transcript_paging:_read_plain_page",
        read_plain_page
    ),
    code!(
        "persistence.sqlite.conversation._store.transcript_paging:_read_plain_page.<locals>.<lambda>",
        read_plain_page_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.transcript_paging:get_messages_page",
        get_messages_page
    ),
];
