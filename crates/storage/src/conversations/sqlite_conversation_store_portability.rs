//! `persistence.sqlite.conversation._store.portability` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.portability:_rich_select`
fn rich_select(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let select_cols = locals.take("select_cols");
        let where_ = locals.take("where");
        let tail = locals.take("tail");
        let prompt_select = locals.take("prompt_select");
        let include_preview = locals.take("include_preview");
        let prompt_join = if prompt_select.is_none() {
            text("")
        } else {
            text("LEFT JOIN system_prompts sp ON sp.hash = s.system_prompt_hash")
        };
        let preview_expr = if world.is_true(&include_preview).await? {
            call(
                world,
                "persistence.sqlite.conversation._store.portability:_sql_preview_raw",
                Args::default(),
            )
            .await?
        } else {
            text("NULL AS _preview_raw")
        };
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("\n            SELECT ");
            shown_1 += &shown(world, &select_cols, ' ', "").await?;
            shown_1 += &shown(
                world,
                &{
                    let first_2 = prompt_select.clone();
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("")
                    }
                },
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(",\n                ");
            shown_1 += &shown(world, &preview_expr, ' ', "").await?;
            shown_1.push_str(",\n                ");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.portability:_sql_session_last_active",
                    Args::new([text("s")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" AS last_active\n            FROM sessions s\n            ");
            shown_1 += &shown(world, &prompt_join, ' ', "").await?;
            shown_1.push_str("\n            WHERE ");
            shown_1 += &shown(world, &where_, ' ', "").await?;
            shown_1 += &shown(world, &tail, ' ', "").await?;
            shown_1.push_str("\n        ");
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite.conversation._store.portability:_compact_session_cols`
fn compact_session_cols(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let session_compact_excluded = world
            .look_up("persistence.sqlite.conversation._store.sessions:_SESSION_COMPACT_EXCLUDED")
            .await?;
        if &world
            .look_up("persistence.sqlite.conversation._store.portability:_session_compact_cols_sql")
            .await?
            .is_none()
        {
            let declared = item(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.portability:_parse_schema_columns",
                    Args::new([
                        world
                            .look_up(
                                "persistence.sqlite.conversation._store.portability:SCHEMA_SQL",
                            )
                            .await?,
                        home.clone(),
                    ]),
                )
                .await?,
                &text("sessions"),
            )
            .await?;
            put_global(
                world,
                "persistence.sqlite.conversation._store.portability",
                "_session_compact_cols_sql",
                world
                    .call(
                        &text(", "),
                        "join",
                        Args::new([list({
                            let mut all_1 = Vec::new();
                            let mut each_2 = Each::of(world, &declared).await?;
                            while let Some(thing_3) = each_2.next(world).await? {
                                let name = thing_3;
                                if !(!contains(world, &session_compact_excluded, &name).await?) {
                                    continue;
                                }
                                all_1.push({
                                    let mut shown_4 = String::new();
                                    shown_4.push_str("s.");
                                    shown_4 += &shown(world, &name, ' ', "").await?;
                                    Val::from(shown_4)
                                });
                            }
                            all_1
                        })]),
                    )
                    .await?,
            )
            .await?;
        }
        world
            .look_up("persistence.sqlite.conversation._store.portability:_session_compact_cols_sql")
            .await
    })
}

/// `persistence.sqlite.conversation._store.portability:_rich_row`
fn rich_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let s = call(
            world,
            "persistence.sqlite.conversation._store.portability:_session_row_dict",
            Args::new([row.clone()]),
        )
        .await?;
        put_item(
            world,
            &s,
            &text("preview"),
            call(
                world,
                "persistence.sqlite.conversation._store.portability:_shape_preview",
                Args::new([world
                    .call(&s, "pop", Args::new([text("_preview_raw"), text("")]))
                    .await?]),
            )
            .await?,
        )
        .await?;
        Ok(s.clone())
    })
}

/// `persistence.sqlite.conversation._store.portability:hydrate_branch_first_messages`
fn hydrate_branch_first_messages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let sessions = locals.take("sessions");
        let targets = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &sessions).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let s_2 = thing_3;
                if !(world
                    .is_true(
                        &world
                            .call(&s_2, "get", Args::new([text("_branched_from")]))
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_1.push(s_2.clone());
            }
            all_1
        });
        if !world.is_true(&targets).await? {
            return Ok(Val::None);
        }
        let scope_4 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_6 = enter(world, &scope_4).await?;
        let done_5 = block(async {
let conn = entered_6;
let mut row = Val::None;
let mut started = Val::None;
let mut msg = Val::None;
let mut each_7 = Each::of(world, &targets).await?;
while let Some(thing_8) = each_7.next(world).await? {
let s = thing_8;
let target_id = { let first_9 = world.call(&s, "get", Args::new([text("_lineage_root_id")])).await?;
if world.is_true(&first_9).await? { first_9 } else { item(world, &s, &text("id")).await? } };
let fork_id = world.call(&s, "get", Args::new([text("fork_after_row_id")])).await?;
if world.is_instance(&fork_id, &world.name("builtins:int")?).await? && !(world.is_instance(&fork_id, &world.name("builtins:bool")?).await?) {
row = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_10 = String::new();
shown_10.push_str("SELECT ");
shown_10 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.portability:_PREVIEW_RAW_SELECT").await?, ' ', "").await?;
shown_10.push_str(" AS _raw FROM messages m WHERE m.session_id = ? AND m.role = 'user' AND m.content IS NOT NULL AND ");
shown_10 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.portability:_PREVIEW_ELIGIBLE_SQL").await?, ' ', "").await?;
shown_10.push_str(" AND m.id > ? ORDER BY m.id LIMIT 1");
Val::from(shown_10) }, Val::tuple([target_id.clone(), fork_id.clone()])])).await?, "fetchone", Args::default()).await?;
}
else {
started = call(world, "builtins:float", Args::new([{ let first_11 = world.call(&s, "get", Args::new([text("started_at")])).await?;
if world.is_true(&first_11).await? { first_11 } else { Val::Int(0) } }])).await?;
row = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_12 = String::new();
shown_12.push_str("SELECT ");
shown_12 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.portability:_PREVIEW_RAW_SELECT").await?, ' ', "").await?;
shown_12.push_str(" AS _raw FROM messages m WHERE m.session_id = ? AND m.role = 'user' AND m.content IS NOT NULL AND ");
shown_12 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.portability:_PREVIEW_ELIGIBLE_SQL").await?, ' ', "").await?;
shown_12.push_str(" AND m.timestamp >= ? ORDER BY m.timestamp, m.id LIMIT 1");
Val::from(shown_12) }, Val::tuple([target_id.clone(), op(world, Op::Sub, &started, &Val::Float(0.001)).await?])])).await?, "fetchone", Args::default()).await?;
}
if !row.is_none() && world.is_true(&{ msg = call(world, "persistence.sqlite.conversation._store.portability:_shape_preview", Args::new([item(world, &row, &text("_raw")).await?])).await?; msg.clone() }).await? {
put_item(world, &s, &text("first_branch_message"), msg.clone()).await?;
}
}
Ok(Flow::Next)
}).await;
        leave(world, &scope_4, done_5).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.portability:_read_rows`
fn read_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let sql = locals.take("sql");
        let params = locals.take("params");
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(&conn, "execute", Args::new([sql.clone(), params.clone()]))
                            .await?,
                        "fetchall",
                        Args::default(),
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

/// `persistence.sqlite.conversation._store.portability:distinct_session_cwds`
fn distinct_session_cwds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let include_archived = locals.take("include_archived");
        let mut where_ = text("cwd IS NOT NULL AND TRIM(cwd) != ''");
        if !world.is_true(&include_archived).await? {
            where_ = change(world, Op::Add, &where_, &text(" AND archived = 0")).await?;
        }
        let rows = call(world, "persistence.sqlite.conversation._store.portability:_read_rows", Args::new([holder.clone(), { let mut shown_1 = String::new();
shown_1.push_str("SELECT cwd AS cwd, COUNT(*) AS sessions, MAX(COALESCE(ended_at, started_at, 0)) AS last_active FROM sessions WHERE ");
shown_1 += &shown(world, &where_, ' ', "").await?;
shown_1.push_str(" GROUP BY cwd");
Val::from(shown_1) }])).await?;
        Ok(list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &rows).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let r = thing_4;
                all_2.push({
                    let new_5 = NewDict::default();
                    new_5.put(text("cwd"), item(world, &r, &text("cwd")).await?);
                    new_5.put(
                        text("sessions"),
                        call(
                            world,
                            "builtins:int",
                            Args::new([{
                                let first_6 = item(world, &r, &text("sessions")).await?;
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    Val::Int(0)
                                }
                            }]),
                        )
                        .await?,
                    );
                    new_5.put(
                        text("last_active"),
                        call(
                            world,
                            "builtins:float",
                            Args::new([{
                                let first_7 = item(world, &r, &text("last_active")).await?;
                                if world.is_true(&first_7).await? {
                                    first_7
                                } else {
                                    Val::Int(0)
                                }
                            }]),
                        )
                        .await?,
                    );
                    new_5.done()
                });
            }
            all_2
        }))
    })
}

/// `persistence.sqlite.conversation._store.portability:list_cron_job_runs`
fn list_cron_job_runs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let job_id = locals.take("job_id");
        let limit = locals.take("limit");
        let offset = locals.take("offset");
        let [part_2, part_3] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.portability:prefix_range",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("cron_");
                    shown_1 += &shown(world, &job_id, ' ', "").await?;
                    shown_1.push_str("_");
                    Val::from(shown_1)
                }]),
            )
            .await?,
        )
        .await?;
        let prefix = part_2;
        let prefix_hi = part_3;
        let [part_4, part_5] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.portability:cron_request_range",
                Args::new([job_id.clone()]),
            )
            .await?,
        )
        .await?;
        let request_lo = part_4;
        let request_hi = part_5;
        let query = call(world, "persistence.sqlite.conversation._store.portability:_rich_select", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("s.*, ");
shown_6 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.portability:_CRON_EXECUTION_SQL").await?, ' ', "").await?;
shown_6.push_str(" AS cron_execution_id");
Val::from(shown_6) }, { let mut shown_7 = String::new();
shown_7.push_str("s.source = 'cron' AND s.id IN (");
shown_7 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.portability:_CRON_RUN_IDS_SQL").await?, ' ', "").await?;
shown_7.push_str(")");
Val::from(shown_7) }, text("\n            ORDER BY s.started_at DESC, s.id DESC\n            LIMIT :limit OFFSET :offset")]).with("prompt_select", { let mut shown_8 = String::new();
shown_8.push_str(",\n                ");
shown_8 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.portability:_PROMPT_RESOLVED_SQL").await?, ' ', "").await?;
Val::from(shown_8) })).await?;
        let rows = call(
            world,
            "persistence.sqlite.conversation._store.portability:_read_rows",
            Args::new([holder.clone(), query.clone(), {
                let new_9 = NewDict::default();
                new_9.put(text("prefix"), prefix.clone());
                new_9.put(text("prefix_hi"), prefix_hi.clone());
                new_9.put(text("request_lo"), request_lo.clone());
                new_9.put(text("request_hi"), request_hi.clone());
                new_9.put(text("job_id"), job_id.clone());
                new_9.put(text("limit"), limit.clone());
                new_9.put(text("offset"), offset.clone());
                new_9.done()
            }]),
        )
        .await?;
        Ok(list({
            let mut all_10 = Vec::new();
            let mut each_11 = Each::of(world, &rows).await?;
            while let Some(thing_12) = each_11.next(world).await? {
                let row = thing_12;
                all_10.push({
                    let new_13 = NewDict::default();
                    new_13
                        .all(
                            &call(
                                world,
                                "persistence.sqlite.conversation._store.portability:_rich_row",
                                Args::new([row.clone()]),
                            )
                            .await?,
                            world,
                        )
                        .await?;
                    new_13.put(text("cron_job_id"), job_id.clone());
                    new_13.done()
                });
            }
            all_10
        }))
    })
}

/// `persistence.sqlite.conversation._store.portability:cron_run_identity`
fn cron_run_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let legacy_job = call(
            world,
            "persistence.sqlite.conversation._store.portability:legacy_cron_run_job",
            Args::new([session_id.clone()]),
        )
        .await?;
        if !legacy_job.is_none() {
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(text("cron_job_id"), legacy_job.clone());
                new_1.put(text("cron_execution_id"), Val::None);
                new_1.done()
            });
        }
        let rows = call(world, "persistence.sqlite.conversation._store.portability:_read_rows", Args::new([holder.clone(), op(world, Op::Add, &op(world, Op::Add, &text("SELECT request_id, "), &world.look_up("persistence.sqlite.conversation._store.portability:_CRON_POLICY_JOB_SQL").await?).await?, &text(" AS policy_job FROM session_admissions WHERE principal_id = ? AND target_session_id = ? ORDER BY seq LIMIT 1")).await?, Val::tuple([world.look_up("persistence.sqlite.conversation._store.portability:CRON_PRINCIPAL_ID").await?, session_id.clone()])])).await?;
        let mut run = Val::None;
        if world.is_true(&rows).await? {
            run = call(
                world,
                "persistence.sqlite.conversation._store.portability:cron_run_from_request",
                Args::new([item(
                    world,
                    &item(world, &rows, &Val::Int(0)).await?,
                    &text("request_id"),
                )
                .await?]),
            )
            .await?;
            if run.is_none()
                && world
                    .is_instance(
                        &item(
                            world,
                            &item(world, &rows, &Val::Int(0)).await?,
                            &text("policy_job"),
                        )
                        .await?,
                        &world.name("builtins:str")?,
                    )
                    .await?
            {
                run = call(
                    world,
                    "persistence.sqlite.conversation._store.portability:cron_run_from_request",
                    Args::new([
                        item(
                            world,
                            &item(world, &rows, &Val::Int(0)).await?,
                            &text("request_id"),
                        )
                        .await?,
                        item(
                            world,
                            &item(world, &rows, &Val::Int(0)).await?,
                            &text("policy_job"),
                        )
                        .await?,
                    ]),
                )
                .await?;
            }
        }
        Ok(if world.is_true(&run).await? {
            {
                let new_2 = NewDict::default();
                new_2.put(text("cron_job_id"), item(world, &run, &Val::Int(0)).await?);
                new_2.put(
                    text("cron_execution_id"),
                    item(world, &run, &Val::Int(1)).await?,
                );
                new_2.done()
            }
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation._store.portability:_get_session_rich_row`
fn get_session_rich_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let compact_rows = locals.take("compact_rows");
        world.call(&call(world, "persistence.sqlite.conversation._store.portability:_get_session_rich_rows_batch", Args::new([holder.clone(), list(vec![session_id.clone()])]).with("compact_rows", compact_rows.clone())).await?, "get", Args::new([session_id.clone()])).await
    })
}

/// `persistence.sqlite.conversation._store.portability:_get_session_rich_rows_batch`
fn get_session_rich_rows_batch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_ids = locals.take("session_ids");
        let compact_rows = locals.take("compact_rows");
        let include_preview = locals.take("include_preview");
        let ids = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &session_ids).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let sid = thing_3;
                if !world.is_true(&sid).await? {
                    continue;
                }
                all_1.push(sid.clone());
            }
            all_1
        });
        if !world.is_true(&ids).await? {
            return Ok(NewDict::default().done());
        }
        let chunk = Val::Int(900);
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([ids.clone()])).await?,
            &chunk,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            let result = NewDict::default().done();
            let mut each_4 = Each::of(
                world,
                &call(
                    world,
                    "builtins:range",
                    Args::new([
                        Val::Int(0),
                        call(world, "builtins:len", Args::new([ids.clone()])).await?,
                        chunk.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let start = thing_5;
                world.call(&result, "update", Args::new([call(world, "persistence.sqlite.conversation._store.portability:_get_session_rich_rows_batch", Args::new([holder.clone(), item(world, &ids, &slice(world, start.clone(), op(world, Op::Add, &start, &chunk).await?, Val::None).await?).await?]).with("compact_rows", compact_rows.clone()).with("include_preview", include_preview.clone())).await?])).await?;
            }
            return Ok(result.clone());
        }
        world
            .call(&holder, "flush_token_counts", Args::default())
            .await?;
        let query = call(world, "persistence.sqlite.conversation._store.portability:_rich_select", Args::new([if world.is_true(&compact_rows).await? { call(world, "persistence.sqlite.conversation._store.portability:_compact_session_cols", Args::new([world.get(&holder, "db_path.parent").await?])).await? } else { text("s.*") }, { let mut shown_6 = String::new();
shown_6.push_str("s.id IN (");
shown_6 += &shown(world, &world.call(&text(","), "join", Args::new([list({ let mut all_7 = Vec::new();
let mut each_8 = Each::of(world, &ids).await?;
while let Some(thing_9) = each_8.next(world).await? {
let _unused = thing_9;
all_7.push(text("?"));
}
all_7 })])).await?, ' ', "").await?;
shown_6.push_str(")");
Val::from(shown_6) }]).with("prompt_select", if world.is_true(&compact_rows).await? { Val::None } else { { let mut shown_10 = String::new();
shown_10.push_str(", ");
shown_10 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.portability:_PROMPT_RESOLVED_SQL").await?, ' ', "").await?;
Val::from(shown_10) } }).with("include_preview", include_preview.clone())).await?;
        let rows = call(
            world,
            "builtins:list",
            Args::new([call(
                world,
                "builtins:map",
                Args::new([
                    world
                        .look_up("persistence.sqlite.conversation._store.portability:_rich_row")
                        .await?,
                    call(
                        world,
                        "persistence.sqlite.conversation._store.portability:_read_rows",
                        Args::new([holder.clone(), query.clone(), ids.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        if world.is_true(&include_preview).await? {
            call(
                world,
                "persistence.sqlite.conversation._store.portability:hydrate_branch_first_messages",
                Args::new([holder.clone(), rows.clone()]),
            )
            .await?;
        }
        Ok({
            let new_11 = NewDict::default();
            let mut each_12 = Each::of(world, &rows).await?;
            while let Some(thing_13) = each_12.next(world).await? {
                let s = thing_13;
                new_11.put(item(world, &s, &text("id")).await?, s.clone());
            }
            new_11.done()
        })
    })
}

/// `persistence.sqlite.conversation._store.portability:list_skill_scaffolded_sessions`
fn list_skill_scaffolded_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let limit = locals.take("limit");
        let rows = call(world, "persistence.sqlite.conversation._store.portability:_read_rows", Args::new([holder.clone(), text("\n                SELECT s.id, s.title, m.content\n                FROM sessions s\n                JOIN messages m ON m.id = (\n                    SELECT m2.id FROM messages m2\n                    WHERE m2.session_id = s.id AND m2.role = 'user'\n                      AND m2.content IS NOT NULL\n                    ORDER BY m2.timestamp, m2.id LIMIT 1\n                )\n                WHERE s.title IS NOT NULL AND (m.content LIKE ? OR m.content LIKE ?)\n                ORDER BY s.started_at DESC\n                LIMIT ?\n                "), Val::tuple([world.look_up("persistence.sqlite.conversation._store.portability:SKILL_SCAFFOLD_SQL_LIKE").await?, world.look_up("persistence.sqlite.conversation._store.portability:AUTO_LOAD_SCAFFOLD_SQL_LIKE").await?, call(world, "builtins:int", Args::new([limit.clone()])).await?])])).await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &rows).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(call(world, "builtins:dict", Args::new([row.clone()])).await?);
            }
            all_1
        }))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.portability:_rich_select",
        rich_select
    ),
    code!(
        "persistence.sqlite.conversation._store.portability:_compact_session_cols",
        compact_session_cols
    ),
    code!(
        "persistence.sqlite.conversation._store.portability:_rich_row",
        rich_row
    ),
    code!(
        "persistence.sqlite.conversation._store.portability:hydrate_branch_first_messages",
        hydrate_branch_first_messages
    ),
    code!(
        "persistence.sqlite.conversation._store.portability:_read_rows",
        read_rows
    ),
    code!(
        "persistence.sqlite.conversation._store.portability:distinct_session_cwds",
        distinct_session_cwds
    ),
    code!(
        "persistence.sqlite.conversation._store.portability:list_cron_job_runs",
        list_cron_job_runs
    ),
    code!(
        "persistence.sqlite.conversation._store.portability:cron_run_identity",
        cron_run_identity
    ),
    code!(
        "persistence.sqlite.conversation._store.portability:_get_session_rich_row",
        get_session_rich_row
    ),
    code!(
        "persistence.sqlite.conversation._store.portability:_get_session_rich_rows_batch",
        get_session_rich_rows_batch
    ),
    code!(
        "persistence.sqlite.conversation._store.portability:list_skill_scaffolded_sessions",
        list_skill_scaffolded_sessions
    ),
];
