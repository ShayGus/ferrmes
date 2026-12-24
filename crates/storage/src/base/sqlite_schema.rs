//! `persistence.sqlite._schema` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite._schema:_meta_row`
fn meta_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let key = locals.take("key");
        world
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
            .await
    })
}

/// `persistence.sqlite._schema:_delete_meta`
fn delete_meta(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let keys = locals.take("keys");
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("DELETE FROM state_meta WHERE key IN (");
                        shown_1 += &shown(
                            world,
                            &world
                                .call(
                                    &text(","),
                                    "join",
                                    Args::new([list({
                                        let mut all_2 = Vec::new();
                                        let mut each_3 = Each::of(world, &keys).await?;
                                        while let Some(thing_4) = each_3.next(world).await? {
                                            let _unused = thing_4;
                                            all_2.push(text("?"));
                                        }
                                        all_2
                                    })]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(")");
                        Val::from(shown_1)
                    },
                    keys.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_positive_int`
fn positive_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let value = locals.take("value");
        if world
            .is_instance(&value, &world.name("builtins:bool")?)
            .await?
            || !(world
                .is_instance(&value, &world.name("builtins:int")?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:TypeError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &name, ' ', "").await?;
                        shown_1.push_str(" must be an integer");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if ordered(world, &value, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2 += &shown(world, &name, ' ', "").await?;
                        shown_2.push_str(" must be greater than zero");
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:next_title_in_lineage`
fn next_title_in_lineage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let base_title = locals.take("base_title");
        let match_ = world
            .call(
                &world
                    .look_up("persistence.sqlite._schema:_NUMBERED_TITLE_RE")
                    .await?,
                "match",
                Args::new([base_title.clone()]),
            )
            .await?;
        let base = if world.is_true(&match_).await? {
            world
                .call(&match_, "group", Args::new([Val::Int(1)]))
                .await?
        } else {
            base_title.clone()
        };
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT title FROM sessions WHERE title = ? OR title LIKE ? ESCAPE '\\'"), Val::tuple([base.clone(), { let mut shown_1 = String::new();
shown_1 += &shown(world, &call(world, "persistence.sqlite._schema:_escape_like", Args::new([base.clone()])).await?, ' ', "").await?;
shown_1.push_str(" #%");
Val::from(shown_1) }])])).await?, "fetchall", Args::default()).await?;
        if !world.is_true(&rows).await? {
            return Ok(base.clone());
        }
        let numbers = list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(
                world,
                &world
                    .iterator(&list({
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(world, &rows).await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let row = thing_7;
                            all_5.push(
                                world
                                    .call(
                                        &world
                                            .look_up(
                                                "persistence.sqlite._schema:_NUMBERED_TITLE_RE",
                                            )
                                            .await?,
                                        "match",
                                        Args::new([item(world, &row, &Val::Int(0)).await?]),
                                    )
                                    .await?,
                            );
                        }
                        all_5
                    }))
                    .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let m = thing_4;
                if !world.is_true(&m).await? {
                    continue;
                }
                all_2.push(
                    call(
                        world,
                        "builtins:int",
                        Args::new([world.call(&m, "group", Args::new([Val::Int(2)])).await?]),
                    )
                    .await?,
                );
            }
            all_2
        });
        Ok({
            let mut shown_8 = String::new();
            shown_8 += &shown(world, &base, ' ', "").await?;
            shown_8.push_str(" #");
            shown_8 += &shown(
                world,
                &op(
                    world,
                    Op::Add,
                    &call(
                        world,
                        "builtins:max",
                        Args::new([list({
                            let mut all_9 = Vec::new();
                            all_9.push(Val::Int(1));
                            all_9.extend(world.items(&numbers).await?);
                            all_9
                        })]),
                    )
                    .await?,
                    &Val::Int(1),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_8)
        })
    })
}

/// `persistence.sqlite._schema:_holder_cmdline`
fn holder_cmdline(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let argv = call(
            world,
            "persistence.sqlite._schema:_read_proc_argv",
            Args::new([pid.clone()]),
        )
        .await?;
        Ok(if world.is_true(&argv).await? {
            item(
                world,
                &world
                    .call(&text(" "), "join", Args::new([argv.clone()]))
                    .await?,
                &slice(world, Val::None, Val::Int(120), Val::None).await?,
            )
            .await?
        } else {
            text("<cmdline unavailable>")
        })
    })
}

/// `persistence.sqlite._schema:_legacy_inline_reinsert_sql`
fn legacy_inline_reinsert_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let table = locals.take("table");
        let indent = locals.take("indent");
        let delete_first = locals.take("delete_first");
        let pad = op(world, Op::Mul, &text(" "), &indent).await?;
        let body = if world.is_true(&delete_first).await? {
            {
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &pad, ' ', "").await?;
                shown_1.push_str("DELETE FROM ");
                shown_1 += &shown(world, &table, ' ', "").await?;
                shown_1.push_str(";\n");
                Val::from(shown_1)
            }
        } else {
            text("")
        };
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("\n");
            shown_2 += &shown(world, &body, ' ', "").await?;
            shown_2 += &shown(world, &pad, ' ', "").await?;
            shown_2.push_str("INSERT INTO ");
            shown_2 += &shown(world, &table, ' ', "").await?;
            shown_2.push_str("(rowid, content)\n");
            shown_2 += &shown(world, &pad, ' ', "").await?;
            shown_2.push_str("SELECT id,\n");
            shown_2 += &shown(world, &pad, ' ', "").await?;
            shown_2.push_str("       COALESCE(content, '') || ' ' ||\n");
            shown_2 += &shown(world, &pad, ' ', "").await?;
            shown_2.push_str("       COALESCE(tool_name, '') || ' ' ||\n");
            shown_2 += &shown(world, &pad, ' ', "").await?;
            shown_2.push_str("       COALESCE(tool_calls, '')\n");
            shown_2 += &shown(world, &pad, ' ', "").await?;
            shown_2.push_str("FROM messages;\n");
            shown_2 += &shown(
                world,
                &item(
                    world,
                    &pad,
                    &slice(world, Val::None, Val::Int(-4), Val::None).await?,
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_2)
        })
    })
}

/// `persistence.sqlite._schema:_q`
fn q(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ident = locals.take("ident");
        op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &text("\""),
                &world
                    .call(&ident, "replace", Args::new([text("\""), text("\"\"")]))
                    .await?,
            )
            .await?,
            &text("\""),
        )
        .await
    })
}

/// `persistence.sqlite._schema:schema_read_probe_statements`
fn schema_read_probe_statements(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        if world
            .look_up("persistence.sqlite._schema:_READ_PROBE_STATEMENTS")
            .await?
            .is_none()
        {
            let tables = call(
                world,
                "persistence.sqlite._schema:_parse_schema_columns",
                Args::new([
                    world
                        .look_up("persistence.sqlite._schema:SCHEMA_SQL")
                        .await?,
                    home.clone(),
                ]),
            )
            .await?;
            put_global(world, "persistence.sqlite._schema", "_READ_PROBE_STATEMENTS", call(world, "builtins:tuple", Args::new([list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &call(world, "builtins:sorted", Args::new([world.call(&tables, "items", Args::default()).await?])).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let [part_4, part_5] = unpack(world, &thing_3).await?;
let table = part_4;
let cols = part_5;
all_1.push(world.call(&text("SELECT {} FROM {} LIMIT 0"), "format", Args::new([world.call(&text(", "), "join", Args::new([list({ let mut all_6 = Vec::new();
let mut each_7 = Each::of(world, &cols).await?;
while let Some(thing_8) = each_7.next(world).await? {
let col = thing_8;
all_6.push({ let mut shown_9 = String::new();
shown_9 += &shown(world, &call(world, "persistence.sqlite._schema:_q", Args::new([table.clone()])).await?, ' ', "").await?;
shown_9.push_str(".");
shown_9 += &shown(world, &call(world, "persistence.sqlite._schema:_q", Args::new([col.clone()])).await?, ' ', "").await?;
Val::from(shown_9) });
}
all_6 })])).await?, call(world, "persistence.sqlite._schema:_q", Args::new([table.clone()])).await?])).await?);
}
all_1 })])).await?).await?;
        }
        world
            .look_up("persistence.sqlite._schema:_READ_PROBE_STATEMENTS")
            .await
    })
}

/// `persistence.sqlite._schema:declared_schema_drift`
fn declared_schema_drift(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let home = locals.take("home");
        let schema_not_built = world
            .look_up("persistence.sqlite._state.repair:_schema_not_built")
            .await?;
        let mut done_1 = block(async {
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite._schema:schema_read_probe_statements",
                    Args::new([home.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let statement = thing_3;
                world
                    .call(
                        &world
                            .call(&conn, "execute", Args::new([statement.clone()]))
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                let exc = Val::from(error_4.clone());
                done_1 = block(async {
                    if world
                        .is_true(
                            &world
                                .call(&schema_not_built, "__call__", Args::new([exc.clone()]))
                                .await?,
                        )
                        .await?
                    {
                        return Ok(Flow::Return(
                            call(world, "builtins:str", Args::new([exc.clone()])).await?,
                        ));
                    }
                    return Err(error_4.clone());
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

/// `persistence.sqlite._schema:_dedupe_legacy_system_prompts`
fn dedupe_legacy_system_prompts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let cursor = locals.take("cursor");
        let mut rows = Val::None;
        let mut done_1 = block(async {
rows = world.call(&world.call(&cursor, "execute", Args::new([text("SELECT id, system_prompt FROM sessions WHERE system_prompt IS NOT NULL")])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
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
        let mut prompt_hash = Val::None;
        let mut exc = Val::None;
        let mut each_3 = Each::of(world, &rows).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let session_id = part_5;
            let prompt = part_6;
            let mut done_7 = block(async {
prompt_hash = world.call(&holder, "_store_system_prompt", Args::new([cursor.clone(), prompt.clone()])).await?;
world.call(&cursor, "execute", Args::new([text("UPDATE sessions SET system_prompt_hash = ?, system_prompt = NULL WHERE id = ?"), Val::tuple([prompt_hash.clone(), session_id.clone()])])).await?;
Ok(Flow::Next)
}).await;
            if let Err(error_8) = &done_7 {
                let error_8 = error_8.clone();
                if takes(
                    world,
                    &error_8,
                    &world.look_up("sqlite3:OperationalError").await?,
                )
                .await?
                {
                    exc = Val::from(error_8.clone());
                    done_7 = block(async {
world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "warning", Args::new([text("v25 prompt dedupe paused after contention (%s); unmigrated rows keep the legacy inline prompt and the next schema init resumes the migration."), exc.clone()])).await?;
return Ok(Flow::Return(Val::None));
}).await;
                }
            }
            match done_7? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_sqlite_supports_fts5`
fn sqlite_supports_fts5(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let cursor = locals.take("cursor");
        let mut done_1 = block(async {
            world
                .call(
                    &cursor,
                    "execute",
                    Args::new([text(
                        "CREATE VIRTUAL TABLE temp._hermes_fts5_probe USING fts5(x)",
                    )]),
                )
                .await?;
            world
                .call(
                    &cursor,
                    "execute",
                    Args::new([text("DROP TABLE temp._hermes_fts5_probe")]),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    if !(world
                        .is_true(
                            &call(
                                world,
                                "persistence.sqlite._schema:_is_fts5_unavailable_error",
                                Args::new([exc.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        return Err(error_2.clone());
                    }
                    call(
                        world,
                        "persistence.sqlite._schema:_warn_fts5_unavailable",
                        Args::new([holder.clone(), exc.clone()]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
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

/// `persistence.sqlite._schema:_drop_all_fts_triggers`
fn drop_all_fts_triggers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        call(
            world,
            "persistence.sqlite._schema:_drop_fts_triggers",
            Args::new([cursor.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_fts_triggers_missing`
fn fts_triggers_missing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let names = locals.take("names");
        if !world.is_true(&names).await? {
            return Ok(Val::Bool(false));
        }
        let placeholders = world
            .call(
                &text(","),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &names).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let _unused = thing_3;
                        all_1.push(text("?"));
                    }
                    all_1
                })]),
            )
            .await?;
        let sql = {
            let mut shown_4 = String::new();
            shown_4.push_str(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'trigger' AND name IN (",
            );
            shown_4 += &shown(world, &placeholders, ' ', "").await?;
            shown_4.push_str(")");
            Val::from(shown_4)
        };
        Ok(Val::Bool(
            ordered(
                world,
                &call(
                    world,
                    "builtins:int",
                    Args::new([item(
                        world,
                        &world
                            .call(
                                &world
                                    .call(
                                        &cursor,
                                        "execute",
                                        Args::new([
                                            sql.clone(),
                                            call(
                                                world,
                                                "builtins:tuple",
                                                Args::new([names.clone()]),
                                            )
                                            .await?,
                                        ]),
                                    )
                                    .await?,
                                "fetchone",
                                Args::default(),
                            )
                            .await?,
                        &Val::Int(0),
                    )
                    .await?]),
                )
                .await?,
                &call(world, "builtins:len", Args::new([names.clone()])).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite._schema:_fts_update_trigger_needs_narrowing`
fn fts_update_trigger_needs_narrowing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sql = locals.take("sql");
        if !world.is_true(&sql).await? {
            return Ok(Val::Bool(false));
        }
        let compact = world
            .call(
                &world
                    .call(
                        &text(" "),
                        "join",
                        Args::new([world.call(&sql, "split", Args::default()).await?]),
                    )
                    .await?,
                "upper",
                Args::default(),
            )
            .await?;
        Ok(Val::Bool(
            (!contains(world, &compact, &text("AFTER UPDATE OF ")).await?)
                && (contains(world, &compact, &text("AFTER UPDATE ON ")).await?),
        ))
    })
}

/// `persistence.sqlite._schema:_migrate_broad_fts_update_triggers`
fn migrate_broad_fts_update_triggers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let cursor = locals.take("cursor");
        let legacy_layout = call(
            world,
            "persistence.sqlite._schema:_db_has_legacy_inline_fts",
            Args::new([cursor.clone()]),
        )
        .await?;
        let update_names = Val::tuple([
            text("messages_fts_update"),
            text("messages_fts_trigram_update"),
        ]);
        let placeholders = world
            .call(
                &text(", "),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &update_names).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let _unused = thing_3;
                        all_1.push(text("?"));
                    }
                    all_1
                })]),
            )
            .await?;
        let sql = {
            let mut shown_4 = String::new();
            shown_4.push_str(
                "SELECT name, sql FROM sqlite_master WHERE type = 'trigger' AND name IN (",
            );
            shown_4 += &shown(world, &placeholders, ' ', "").await?;
            shown_4.push_str(")");
            Val::from(shown_4)
        };
        let rows = world
            .call(
                &world
                    .call(
                        &cursor,
                        "execute",
                        Args::new([sql.clone(), update_names.clone()]),
                    )
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await?;
        let to_drop = list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &rows).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9] = unpack(world, &thing_7).await?;
                let name_2 = part_8;
                let sql_2 = part_9;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite._schema:_fts_update_trigger_needs_narrowing",
                            Args::new([sql_2.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_5.push(name_2.clone());
            }
            all_5
        });
        if !world.is_true(&to_drop).await? {
            return Ok(Val::Int(0));
        }
        let mut each_10 = Each::of(world, &to_drop).await?;
        while let Some(thing_11) = each_10.next(world).await? {
            let name = thing_11;
            world
                .call(
                    &cursor,
                    "execute",
                    Args::new([{
                        let mut shown_12 = String::new();
                        shown_12.push_str("DROP TRIGGER IF EXISTS ");
                        shown_12 += &shown(world, &name, ' ', "").await?;
                        Val::from(shown_12)
                    }]),
                )
                .await?;
        }
        let [part_13, part_14] = unpack(
            world,
            &item(
                world,
                &world.look_up("persistence.sqlite._schema:_FTS_DDL").await?,
                &legacy_layout,
            )
            .await?,
        )
        .await?;
        let base_sql = part_13;
        let trigram_sql = part_14;
        call(
            world,
            "persistence.sqlite._schema:_ensure_fts_schema",
            Args::new([
                holder.clone(),
                cursor.clone(),
                text("messages_fts"),
                base_sql.clone(),
            ]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite._schema:_ensure_fts_schema",
            Args::new([
                holder.clone(),
                cursor.clone(),
                text("messages_fts_trigram"),
                trigram_sql.clone(),
            ]),
        )
        .await?;
        world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "info", Args::new([text("Migrated %d broad FTS UPDATE trigger(s) to AFTER UPDATE OF (no rebuild required)"), call(world, "builtins:len", Args::new([to_drop.clone()])).await?])).await?;
        call(world, "builtins:len", Args::new([to_drop.clone()])).await
    })
}

/// `persistence.sqlite._schema:_fts_index_is_misaligned_source`
fn fts_index_is_misaligned_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let row = world.call(&world.call(&cursor, "execute", Args::new([text("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'messages_fts'")])).await?, "fetchone", Args::default()).await?;
        Ok(Val::Bool(
            !row.is_none()
                && (!contains(
                    world,
                    &{
                        let first_1 = item(world, &row, &Val::Int(0)).await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    },
                    &text("messages_fts_src"),
                )
                .await?),
        ))
    })
}

/// `persistence.sqlite._schema:_mark_fts_detached`
fn mark_fts_detached(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        world.set(&holder, "_fts_stale", Val::Bool(true)).await?;
        let value_1 = Val::Bool(false);
        world.set(&holder, "_fts_enabled", value_1.clone()).await?;
        world
            .set(&holder, "_trigram_available", value_1.clone())
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_execute_ddl_skipping_settled_triggers`
fn execute_ddl_skipping_settled_triggers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let ddl = locals.take("ddl");
        let stored = call(
            world,
            "builtins:dict",
            Args::new([world
                .call(
                    &world
                        .call(
                            &cursor,
                            "execute",
                            Args::new([text(
                                "SELECT name, sql FROM sqlite_master WHERE type = 'trigger'",
                            )]),
                        )
                        .await?,
                    "fetchall",
                    Args::default(),
                )
                .await?]),
        )
        .await?;
        let mut pending_drop = Val::None;
        let mut statement = text("");
        let mut desired = Val::None;
        let mut each_1 = Each::of(
            world,
            &world.call(&ddl, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            statement = change(
                world,
                Op::Add,
                &statement,
                &op(world, Op::Add, &line, &text("\n")).await?,
            )
            .await?;
            if !(world
                .is_true(
                    &call(
                        world,
                        "sqlite3:complete_statement",
                        Args::new([statement.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                continue;
            }
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    text(""),
                    world.call(&statement, "strip", Args::default()).await?,
                ]),
            )
            .await?;
            statement = part_3;
            let current = part_4;
            let upper = world.call(&current, "upper", Args::default()).await?;
            if world
                .is_true(
                    &world
                        .call(
                            &upper,
                            "startswith",
                            Args::new([text("DROP TRIGGER IF EXISTS ")]),
                        )
                        .await?,
                )
                .await?
            {
                pending_drop = current.clone();
                continue;
            }
            if world
                .is_true(
                    &world
                        .call(
                            &upper,
                            "startswith",
                            Args::new([text("CREATE TRIGGER IF NOT EXISTS ")]),
                        )
                        .await?,
                )
                .await?
            {
                desired = world
                    .call(
                        &world
                            .call(
                                &current,
                                "replace",
                                Args::new([text("IF NOT EXISTS "), text(""), Val::Int(1)]),
                            )
                            .await?,
                        "rstrip",
                        Args::new([text(";")]),
                    )
                    .await?;
                if equal(
                    world,
                    &world
                        .call(
                            &stored,
                            "get",
                            Args::new([item(
                                world,
                                &world
                                    .call(&desired, "split", Args::new([Val::None, Val::Int(3)]))
                                    .await?,
                                &Val::Int(2),
                            )
                            .await?]),
                        )
                        .await?,
                    &desired,
                )
                .await?
                {
                    pending_drop = Val::None;
                    continue;
                }
            }
            if !pending_drop.is_none() {
                world
                    .call(&cursor, "execute", Args::new([pending_drop.clone()]))
                    .await?;
                pending_drop = Val::None;
            }
            world
                .call(&cursor, "execute", Args::new([current.clone()]))
                .await?;
        }
        if world
            .is_true(&world.call(&statement, "strip", Args::default()).await?)
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "sqlite3:OperationalError",
                    Args::new([text("incomplete DDL statement")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_execute_ddl_script_transactional`
fn execute_ddl_script_transactional(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let ddl = locals.take("ddl");
        let mut statement = text("");
        let mut each_1 = Each::of(
            world,
            &world.call(&ddl, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            statement = change(
                world,
                Op::Add,
                &statement,
                &op(world, Op::Add, &line, &text("\n")).await?,
            )
            .await?;
            if world
                .is_true(
                    &call(
                        world,
                        "sqlite3:complete_statement",
                        Args::new([statement.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(&cursor, "execute", Args::new([statement.clone()]))
                    .await?;
                statement = text("");
            }
        }
        if world
            .is_true(&world.call(&statement, "strip", Args::default()).await?)
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "sqlite3:OperationalError",
                    Args::new([text("incomplete FTS DDL statement")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_migrate_misaligned_fts_source`
fn migrate_misaligned_fts_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let cursor = locals.shared("cursor");
        let legacy = locals.take("legacy");
        if world.is_true(&legacy).await?
            || !(world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite._schema:base_index_recognised",
                        Args::new([cursor.get()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let needs_align = Shared::of(world.closure(
            "persistence.sqlite._schema:_migrate_misaligned_fts_source.<locals>.needs_align",
            &[],
            migrate_misaligned_fts_source_needs_align,
            vec![],
            &[("cursor", &cursor)],
        ));
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(&needs_align.get(), "__call__", Args::default())
                .await?,
        )
        .await?;
        let needed = part_1;
        let _unused = part_2;
        if !world.is_true(&needed).await? {
            return Ok(Val::None);
        }
        let populated = Shared::of(world.closure(
            "persistence.sqlite._schema:_migrate_misaligned_fts_source.<locals>.populated",
            &[],
            migrate_misaligned_fts_source_populated,
            vec![],
            &[("cursor", &cursor)],
        ));
        let align = Shared::of(Val::None);
        let align_locked = Shared::of(world.closure(
            "persistence.sqlite._schema:_migrate_misaligned_fts_source.<locals>.align_locked",
            &[],
            migrate_misaligned_fts_source_align_locked,
            vec![Param {
                name: "admitted",
                kind: "=",
                default: None,
            }],
            &[
                ("_align", &align),
                ("cursor", &cursor),
                ("needs_align", &needs_align),
                ("populated", &populated),
            ],
        ));
        align.set(world.closure(
            "persistence.sqlite._schema:_migrate_misaligned_fts_source.<locals>._align",
            &[],
            migrate_misaligned_fts_source_align,
            vec![
                Param {
                    name: "has_messages",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "marker_only",
                    kind: "=",
                    default: None,
                },
                Param {
                    name: "stale_view",
                    kind: "=",
                    default: None,
                },
            ],
            &[("cursor", &cursor), ("holder", &holder)],
        ));
        let align_admitted = world.closure(
            "persistence.sqlite._schema:_migrate_misaligned_fts_source.<locals>.align_admitted",
            &[],
            migrate_misaligned_fts_source_align_admitted,
            vec![],
            &[("align_locked", &align_locked)],
        );
        if world
            .is_true(
                &world
                    .call(&populated.get(), "__call__", Args::default())
                    .await?,
            )
            .await?
            || !(world
                .is_true(
                    &world
                        .call(
                            &align_locked.get(),
                            "__call__",
                            Args::default().with("admitted", Val::Bool(false)),
                        )
                        .await?,
                )
                .await?)
        {
            call(
                world,
                "persistence.sqlite._schema:_run_admitted_startup_rebuild",
                Args::new([holder.get(), cursor.get(), align_admitted.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_migrate_misaligned_fts_source.<locals>.needs_align`
fn migrate_misaligned_fts_source_needs_align(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.shared("cursor");
        let layout_off = {
            let first_1 = call(
                world,
                "persistence.sqlite._schema:base_source_view_is_stale",
                Args::new([cursor.get()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "persistence.sqlite._schema:_fts_index_is_misaligned_source",
                    Args::new([cursor.get()]),
                )
                .await?
            }
        };
        if world.is_true(&layout_off).await? {
            return Ok(Val::tuple([Val::Bool(true), Val::Bool(false)]));
        }
        Ok(Val::tuple([
            Val::Bool(
                !call(
                    world,
                    "persistence.sqlite._schema:_meta_row",
                    Args::new([cursor.get(), text("fts_tool_full_content_high_water")]),
                )
                .await?
                .is_none(),
            ),
            Val::Bool(true),
        ]))
    })
}

/// `persistence.sqlite._schema:_migrate_misaligned_fts_source.<locals>.populated`
fn migrate_misaligned_fts_source_populated(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.shared("cursor");
        Ok(Val::Bool(
            !world
                .call(
                    &world
                        .call(
                            &cursor.get(),
                            "execute",
                            Args::new([text("SELECT 1 FROM messages LIMIT 1")]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?
                .is_none(),
        ))
    })
}

/// `persistence.sqlite._schema:_migrate_misaligned_fts_source.<locals>.align_locked`
fn migrate_misaligned_fts_source_align_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let admitted = locals.take("admitted");
        let align = locals.shared("_align");
        let cursor = locals.shared("cursor");
        let needs_align = locals.shared("needs_align");
        let populated = locals.shared("populated");
        let scope_1 = world.get(&cursor.get(), "connection").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &cursor.get(),
                    "execute",
                    Args::new([text("BEGIN IMMEDIATE")]),
                )
                .await?;
            let [part_3, part_4] = unpack(
                world,
                &world
                    .call(&needs_align.get(), "__call__", Args::default())
                    .await?,
            )
            .await?;
            let needed = part_3;
            let marker_only = part_4;
            if !world.is_true(&needed).await? {
                return Ok(Flow::Return(Val::Bool(true)));
            }
            let has_messages = world
                .call(&populated.get(), "__call__", Args::default())
                .await?;
            if world.is_true(&has_messages).await? && !world.is_true(&admitted).await? {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            world
                .call(
                    &align.get(),
                    "__call__",
                    Args::new([has_messages.clone()])
                        .with("marker_only", marker_only.clone())
                        .with(
                            "stale_view",
                            call(
                                world,
                                "persistence.sqlite._schema:base_source_view_is_stale",
                                Args::new([cursor.get()]),
                            )
                            .await?,
                        ),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_migrate_misaligned_fts_source.<locals>._align`
fn migrate_misaligned_fts_source_align(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let has_messages = locals.take("has_messages");
        let marker_only = locals.take("marker_only");
        let stale_view = locals.take("stale_view");
        let cursor = locals.shared("cursor");
        let holder = locals.shared("holder");
        let started = call(world, "time:monotonic", Args::default()).await?;
        let mut name = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("persistence.sqlite._schema:_FTS_BASE_TRIGGERS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            name = thing_2;
            world
                .call(
                    &cursor.get(),
                    "execute",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("DROP TRIGGER IF EXISTS ");
                        shown_3 += &shown(world, &name, ' ', "").await?;
                        Val::from(shown_3)
                    }]),
                )
                .await?;
        }
        world
            .call(
                &cursor.get(),
                "execute",
                Args::new([text("DROP TABLE IF EXISTS messages_fts")]),
            )
            .await?;
        if world.is_true(&stale_view).await? {
            world
                .call(
                    &cursor.get(),
                    "execute",
                    Args::new([text("DROP VIEW messages_fts_src")]),
                )
                .await?;
        }
        call(
            world,
            "persistence.sqlite._schema:_execute_ddl_script_transactional",
            Args::new([
                cursor.get(),
                world.look_up("persistence.sqlite._schema:FTS_SQL").await?,
            ]),
        )
        .await?;
        if world.is_true(&has_messages).await? {
            world
                .call(
                    &cursor.get(),
                    "execute",
                    Args::new([text(
                        "INSERT INTO messages_fts(messages_fts) VALUES('rebuild')",
                    )]),
                )
                .await?;
            if !call(
                world,
                "persistence.sqlite._schema:_meta_row",
                Args::new([cursor.get(), text("fts_rebuild_high_water")]),
            )
            .await?
            .is_none()
            {
                let trigram = call(
                    world,
                    "persistence.sqlite._schema:_fts_table_probe",
                    Args::new([holder.get(), cursor.get(), text("messages_fts_trigram")]),
                )
                .await?;
                if world.is_true(&trigram).await? {
                    world.call(&cursor.get(), "execute", Args::new([text("INSERT INTO messages_fts_trigram(messages_fts_trigram) VALUES('rebuild')")])).await?;
                } else if trigram.is_none() {
                    let mut each_4 = Each::of(
                        world,
                        &world
                            .look_up("persistence.sqlite._schema:_FTS_TRIGRAM_TRIGGERS")
                            .await?,
                    )
                    .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        name = thing_5;
                        world
                            .call(
                                &cursor.get(),
                                "execute",
                                Args::new([{
                                    let mut shown_6 = String::new();
                                    shown_6.push_str("DROP TRIGGER IF EXISTS ");
                                    shown_6 += &shown(world, &name, ' ', "").await?;
                                    Val::from(shown_6)
                                }]),
                            )
                            .await?;
                    }
                }
            }
        }
        world
            .call(
                &cursor.get(),
                "execute",
                Args::new([world
                    .look_up("persistence.sqlite._schema:_CLEAR_REBUILD_MARKERS_SQL")
                    .await?]),
            )
            .await?;
        world
            .call(
                &cursor.get(),
                "execute",
                Args::new([world
                    .look_up("persistence.sqlite._schema:_DROP_RETIRED_TOOL_HIGH_WATER_SQL")
                    .await?]),
            )
            .await?;
        if world.is_true(&marker_only).await? && world.is_true(&has_messages).await? {
            world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "warning", Args::new([text("%s carried the tool-row high-water marker that only Hermes releases older than FTS storage v%d write; rebuilt messages_fts from the aligned projection in %.1fs. Downgrading is unsupported."), world.get(&holder.get(), "db_path").await?, world.look_up("persistence.sqlite._schema:FTS_STORAGE_VERSION").await?, op(world, Op::Sub, &call(world, "time:monotonic", Args::default()).await?, &started).await?])).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_migrate_misaligned_fts_source.<locals>.align_admitted`
fn migrate_misaligned_fts_source_align_admitted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let align_locked = locals.shared("align_locked");
        world
            .call(
                &align_locked.get(),
                "__call__",
                Args::default().with("admitted", Val::Bool(true)),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_sqlite_table_exists`
fn sqlite_table_exists(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let name = locals.take("name");
        Ok(Val::Bool(
            !world
                .call(
                    &world
                        .call(
                            &cursor,
                            "execute",
                            Args::new([
                                text(
                                    "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?",
                                ),
                                Val::tuple([name.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?
                .is_none(),
        ))
    })
}

/// `persistence.sqlite._schema:_migrate_trigram_cron_exclusion`
fn migrate_trigram_cron_exclusion(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let cursor = locals.shared("cursor");
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite._schema:_db_has_legacy_inline_fts",
                    Args::new([cursor.get()]),
                )
                .await?,
            )
            .await?
            || world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite._schema:_db_has_trigram_tool_calls_projection",
                        Args::new([cursor.get()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        let trigram_exists = call(
            world,
            "persistence.sqlite._schema:_fts_table_probe",
            Args::new([holder.clone(), cursor.get(), text("messages_fts_trigram")]),
        )
        .await?;
        if !matches!(trigram_exists.clone(), Val::Bool(true)) {
            return Ok(Val::Bool(matches!(
                trigram_exists.clone(),
                Val::Bool(false)
            )));
        }
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("persistence.sqlite._schema:_FTS_TRIGRAM_TRIGGERS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            world
                .call(
                    &cursor.get(),
                    "execute",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("DROP TRIGGER IF EXISTS ");
                        shown_3 += &shown(world, &name, ' ', "").await?;
                        Val::from(shown_3)
                    }]),
                )
                .await?;
        }
        world
            .call(
                &cursor.get(),
                "execute",
                Args::new([text("DROP VIEW IF EXISTS messages_fts_trigram_src")]),
            )
            .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite._schema:_ensure_fts_schema",
                    Args::new([
                        holder.clone(),
                        cursor.get(),
                        text("messages_fts_trigram"),
                        world
                            .look_up("persistence.sqlite._schema:FTS_TRIGRAM_SQL")
                            .await?,
                    ]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "persistence.sqlite._schema:_run_admitted_startup_rebuild",
            Args::new([
                holder.clone(),
                cursor.get(),
                world.closure(
                    "persistence.sqlite._schema:_migrate_trigram_cron_exclusion.<locals>.<lambda>",
                    &[],
                    migrate_trigram_cron_exclusion_lambda,
                    vec![],
                    &[("cursor", &cursor)],
                ),
            ]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite._schema:_migrate_trigram_cron_exclusion.<locals>.<lambda>`
fn migrate_trigram_cron_exclusion_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.shared("cursor");
        Ok(world
            .call(
                &cursor.get(),
                "execute",
                Args::new([text(
                    "INSERT INTO messages_fts_trigram(messages_fts_trigram) VALUES('rebuild')",
                )]),
            )
            .await?)
    })
}

/// `persistence.sqlite._schema:_rebuild_fts_indexes`
fn rebuild_fts_indexes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let legacy = locals.take("legacy");
        let include_trigram = locals.take("include_trigram");
        let tables = if world.is_true(&include_trigram).await? {
            Val::tuple([text("messages_fts"), text("messages_fts_trigram")])
        } else {
            Val::tuple([text("messages_fts")])
        };
        let mut each_1 = Each::of(world, &tables).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let tbl = thing_2;
            if world.is_true(&legacy).await? {
                world
                    .call(
                        &cursor,
                        "execute",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("DELETE FROM ");
                            shown_3 += &shown(world, &tbl, ' ', "").await?;
                            Val::from(shown_3)
                        }]),
                    )
                    .await?;
                world
                    .call(
                        &cursor,
                        "execute",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("INSERT INTO ");
                            shown_4 += &shown(world, &tbl, ' ', "").await?;
                            shown_4.push_str("(rowid, content) SELECT id, ");
                            shown_4 += &shown(
                                world,
                                &world
                                    .look_up("persistence.sqlite._schema:_LEGACY_INLINE_CONCAT_SQL")
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_4.push_str("FROM messages");
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &cursor,
                        "execute",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("INSERT INTO ");
                            shown_5 += &shown(world, &tbl, ' ', "").await?;
                            shown_5.push_str("(");
                            shown_5 += &shown(world, &tbl, ' ', "").await?;
                            shown_5.push_str(") VALUES('rebuild')");
                            Val::from(shown_5)
                        }]),
                    )
                    .await?;
            }
        }
        if !world.is_true(&legacy).await? {
            world
                .call(
                    &cursor,
                    "execute",
                    Args::new([world
                        .look_up("persistence.sqlite._schema:_CLEAR_REBUILD_MARKERS_SQL")
                        .await?]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_fts_table_probe`
fn fts_table_probe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let cursor = locals.take("cursor");
        let table_name = locals.take("table_name");
        let mut decode_exc = Val::None;
        let mut done_1 = block(async {
            world
                .call(
                    &cursor,
                    "execute",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("SELECT * FROM ");
                        shown_2 += &shown(world, &table_name, ' ', "").await?;
                        shown_2.push_str(" LIMIT 0");
                        Val::from(shown_2)
                    }]),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:UnicodeDecodeError")?).await? {
                let exc = Val::from(error_3.clone());
                done_1 = block(async {
                    decode_exc = exc.clone();
                    Ok(Flow::Next)
                })
                .await;
            } else if takes(
                world,
                &error_3,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                let exc = Val::from(error_3.clone());
                done_1 = block(async {
                    if world
                        .is_true(
                            &call(
                                world,
                                "persistence.sqlite._schema:_is_fts5_unavailable_error",
                                Args::new([exc.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        if world
                            .is_true(
                                &call(
                                    world,
                                    "persistence.sqlite._schema:_is_trigram_unavailable_error",
                                    Args::new([exc.clone()]),
                                )
                                .await?,
                            )
                            .await?
                        {
                            call(
                                world,
                                "persistence.sqlite._schema:_warn_trigram_unavailable",
                                Args::new([holder.clone(), exc.clone()]),
                            )
                            .await?;
                        } else {
                            call(
                                world,
                                "persistence.sqlite._schema:_warn_fts5_unavailable",
                                Args::new([holder.clone(), exc.clone()]),
                            )
                            .await?;
                        }
                        return Ok(Flow::Return(Val::None));
                    }
                    if contains(
                        world,
                        &world
                            .call(
                                &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                        &text("no such table"),
                    )
                    .await?
                    {
                        return Ok(Flow::Return(Val::Bool(false)));
                    }
                    if !contains(
                        world,
                        &world
                            .call(
                                &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                        &text("decode to utf-8"),
                    )
                    .await?
                    {
                        return Err(error_3.clone());
                    }
                    decode_exc = exc.clone();
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "warning", Args::new([text("%s probe encountered invalid UTF-8 in FTS content; search may return incomplete results until FTS is rebuilt: %s"), table_name.clone(), decode_exc.clone()])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_defer_stale_fts_for_holders`
fn defer_stale_fts_for_holders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let cursor = locals.take("cursor");
        let mut foreign_holders = locals.take("foreign_holders");
        let now = call(world, "time:time", Args::default()).await?;
        let mut row = Val::None;
        let mut done_1 = block(async {
            row = world
                .call(
                    &world
                        .call(
                            &cursor,
                            "execute",
                            Args::new([
                                text("SELECT value FROM state_meta WHERE key = ? LIMIT 1"),
                                Val::tuple([world
                                    .look_up("persistence.sqlite._schema:FTS_REBUILD_DEFERRAL_KEY")
                                    .await?]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.look_up("sqlite3:Error").await?).await? {
                done_1 = block(async {
                    row = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let parsed = if world.is_true(&row).await? {
            call(
                world,
                "persistence.sqlite._schema:safe_json_loads",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::None
        };
        let record = if world
            .is_instance(&parsed, &world.name("builtins:dict")?)
            .await?
        {
            parsed.clone()
        } else {
            NewDict::default().done()
        };
        let mut first_seen = Val::None;
        let mut attempts = Val::None;
        let mut holders_since = Val::None;
        let mut holders_attempts = Val::None;
        let mut done_3 = block(async {
            first_seen = call(
                world,
                "builtins:float",
                Args::new([world
                    .call(&record, "get", Args::new([text("first_seen"), now.clone()]))
                    .await?]),
            )
            .await?;
            attempts = op(
                world,
                Op::Add,
                &call(
                    world,
                    "builtins:int",
                    Args::new([world
                        .call(&record, "get", Args::new([text("attempts"), Val::Int(0)]))
                        .await?]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?;
            holders_since = call(
                world,
                "builtins:float",
                Args::new([world
                    .call(
                        &record,
                        "get",
                        Args::new([text("holders_since"), now.clone()]),
                    )
                    .await?]),
            )
            .await?;
            holders_attempts = op(
                world,
                Op::Add,
                &call(
                    world,
                    "builtins:int",
                    Args::new([world
                        .call(
                            &record,
                            "get",
                            Args::new([text("holders_attempts"), Val::Int(0)]),
                        )
                        .await?]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_3 = block(async {
                    let [part_5, part_6, part_7, part_8] = unpack(
                        world,
                        &Val::tuple([now.clone(), Val::Int(1), now.clone(), Val::Int(1)]),
                    )
                    .await?;
                    first_seen = part_5;
                    attempts = part_6;
                    holders_since = part_7;
                    holders_attempts = part_8;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_3?;
        if (ordered(world, &first_seen, &now, std::cmp::Ordering::is_gt).await?)
            || (ordered(world, &first_seen, &Val::Int(0), std::cmp::Ordering::is_lt).await?)
        {
            first_seen = now.clone();
        }
        let mut holder_pids = call(
            world,
            "builtins:sorted",
            Args::new([set(world, {
                let mut all_9 = Vec::new();
                let mut each_10 = Each::of(world, &foreign_holders).await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let [part_12, part_13] = unpack(world, &thing_11).await?;
                    let pid = part_12;
                    let _path = part_13;
                    if !(ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_gt).await?) {
                        continue;
                    }
                    all_9.push(pid.clone());
                }
                all_9
            })
            .await?]),
        )
        .await?;
        if !equal(
            world,
            &holder_pids,
            &world
                .call(&record, "get", Args::new([text("holder_pids")]))
                .await?,
        )
        .await?
        {
            let [part_14, part_15] = unpack(world, &Val::tuple([now.clone(), Val::Int(1)])).await?;
            holders_since = part_14;
            holders_attempts = part_15;
        }
        if (ordered(
            world,
            &attempts,
            &world
                .look_up("persistence.sqlite._schema:_FTS_HOLDER_ESCALATE_ATTEMPTS")
                .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?)
            && (ordered(
                world,
                &op(world, Op::Sub, &now, &first_seen).await?,
                &world
                    .look_up("persistence.sqlite._schema:_FTS_HOLDER_ESCALATE_SECONDS")
                    .await?,
                std::cmp::Ordering::is_ge,
            )
            .await?)
        {
            let reaped = call(
                world,
                "persistence.sqlite._schema:_reap_inactive_orphan_desktop_holders",
                Args::new([holder.clone(), foreign_holders.clone()]).with(
                    "min_age_seconds",
                    world
                        .look_up("persistence.sqlite._schema:_FTS_HOLDER_ESCALATE_SECONDS")
                        .await?,
                ),
            )
            .await?;
            if world.is_true(&reaped).await? {
                world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "error", Args::new([text("Reaped inactive orphan Desktop backend(s) %s after %d state.db FTS rebuild deferrals; checking holders again."), reaped.clone(), attempts.clone()])).await?;
                foreign_holders = world
                    .call(&holder, "_foreign_state_db_holders", Args::default())
                    .await?;
                holder_pids = call(
                    world,
                    "builtins:sorted",
                    Args::new([set(world, {
                        let mut all_16 = Vec::new();
                        let mut each_17 = Each::of(world, &foreign_holders).await?;
                        while let Some(thing_18) = each_17.next(world).await? {
                            let [part_19, part_20] = unpack(world, &thing_18).await?;
                            let pid = part_19;
                            let _path = part_20;
                            if !(ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_gt)
                                .await?)
                            {
                                continue;
                            }
                            all_16.push(pid.clone());
                        }
                        all_16
                    })
                    .await?]),
                )
                .await?;
            }
        }
        let futile = {
            let first_21 = call(world, "builtins:bool", Args::new([holder_pids.clone()])).await?;
            if world.is_true(&first_21).await? {
                Val::Bool(
                    (ordered(
                        world,
                        &holders_attempts,
                        &world
                            .look_up("persistence.sqlite._schema:_FTS_HOLDER_FUTILE_ATTEMPTS")
                            .await?,
                        std::cmp::Ordering::is_ge,
                    )
                    .await?)
                        && (ordered(
                            world,
                            &op(world, Op::Sub, &now, &holders_since).await?,
                            &world
                                .look_up("persistence.sqlite._schema:_FTS_HOLDER_FUTILE_SECONDS")
                                .await?,
                            std::cmp::Ordering::is_ge,
                        )
                        .await?),
                )
            } else {
                first_21
            }
        };
        let diagnostic = {
            let new_22 = NewDict::default();
            new_22.put(text("first_seen"), first_seen.clone());
            new_22.put(text("last_seen"), now.clone());
            new_22.put(text("attempts"), attempts.clone());
            new_22.put(text("holder_pids"), holder_pids.clone());
            new_22.put(text("holders_since"), holders_since.clone());
            new_22.put(text("holders_attempts"), holders_attempts.clone());
            new_22.put(text("futile"), futile.clone());
            new_22.done()
        };
        world.call(&cursor, "execute", Args::new([text("INSERT INTO state_meta (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value"), Val::tuple([world.look_up("persistence.sqlite._schema:FTS_REBUILD_DEFERRAL_KEY").await?, call(world, "json:dumps", Args::new([diagnostic.clone()]).with("sort_keys", Val::Bool(true))).await?])])).await?;
        if !world.is_true(&foreign_holders).await? {
            world
                .set(&holder, "_fts_deferred_holder_pids", Val::None)
                .await?;
            return Ok(Val::Bool(false));
        }
        world
            .set(&holder, "_fts_deferred_holder_pids", holder_pids.clone())
            .await?;
        if world.is_true(&futile).await? {
            world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "error", Args::new([text("state.db FTS repair has been blocked by the same holder(s) for %d deferrals over %.0f min (%s); waiting is futile. Stop ONLY the other holder(s) — this process keeps running and its own retry admits the rebuild within %.0fs of the holder leaving. `hermes doctor` shows this."), holders_attempts.clone(), op(world, Op::Div, &op(world, Op::Sub, &now, &holders_since).await?, &Val::Float(60.0)).await?, world.call(&text(", "), "join", Args::new([list({ let mut all_23 = Vec::new();
let mut each_24 = Each::of(world, &holder_pids).await?;
while let Some(thing_25) = each_24.next(world).await? {
let pid = thing_25;
all_23.push({ let mut shown_26 = String::new();
shown_26.push_str("pid ");
shown_26 += &shown(world, &pid, ' ', "").await?;
shown_26.push_str(": ");
shown_26 += &shown(world, &call(world, "persistence.sqlite._schema:_holder_cmdline", Args::new([pid.clone()])).await?, ' ', "").await?;
Val::from(shown_26) });
}
all_23 })])).await?, world.look_up("persistence.sqlite._schema:_FTS_STALE_RETRY_SECONDS").await?])).await?;
        } else if (ordered(
            world,
            &attempts,
            &world
                .look_up("persistence.sqlite._schema:_FTS_HOLDER_ESCALATE_ATTEMPTS")
                .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?)
            && (ordered(
                world,
                &op(world, Op::Sub, &now, &first_seen).await?,
                &world
                    .look_up("persistence.sqlite._schema:_FTS_HOLDER_ESCALATE_SECONDS")
                    .await?,
                std::cmp::Ordering::is_ge,
            )
            .await?)
        {
            world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "error", Args::new([text("state.db FTS repair remains blocked after %d deferrals by holder(s) %s. Stop the listed processes (this process's own retry then rebuilds), or run `hermes sessions optimize-storage` with every holder stopped. `hermes doctor` reports this degraded state."), attempts.clone(), foreign_holders.clone()])).await?;
        }
        world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "warning", Args::new([text("Deferred stale state.db FTS rebuild while foreign processes hold the database or WAL sidecars (%s); canonical writes and LIKE search remain available (deferral %d)."), foreign_holders.clone(), attempts.clone()])).await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite._schema:_recover_stale_fts`
fn recover_stale_fts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let cursor = locals.take("cursor");
        let legacy = locals.take("legacy");
        let timeout_seconds = locals.take("timeout_seconds");
        let foreign_holders = world
            .call(&holder, "_foreign_state_db_holders", Args::default())
            .await?;
        if world.is_true(&foreign_holders).await?
            && world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite._schema:_defer_stale_fts_for_holders",
                        Args::new([holder.clone(), cursor.clone(), foreign_holders.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        let scope_1 = call(
            world,
            "persistence.sqlite._schema:fts_rebuild_admission",
            Args::new([world.get(&holder, "db_path").await?])
                .with("timeout_seconds", timeout_seconds.clone()),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let admitted = entered_3;
if !world.is_true(&admitted).await? {
world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "warning", Args::new([text("Deferred stale state.db FTS rebuild: another process holds the rebuild authority; canonical writes and LIKE search remain available.")])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
return Ok(Flow::Return(call(world, "persistence.sqlite._schema:_recover_stale_fts_locked", Args::new([holder.clone(), cursor.clone()]).with("legacy", legacy.clone())).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:retry_deferred_fts_recovery`
fn retry_deferred_fts_recovery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        if !(world
            .is_true(&world.get(&holder, "_fts_stale").await?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if !world
            .call(&holder, "_quarantine_reason", Args::default())
            .await?
            .is_none()
        {
            world
                .set(&holder, "_fts_stale_retry_after", Val::Float(0.0))
                .await?;
            world
                .set(&holder, "_fts_stale_retry_interval", Val::Float(0.0))
                .await?;
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(&world.get(&holder, "read_only").await?)
            .await?
            || (world.get(&holder, "_conn").await?.is_none())
        {
            return Ok(Val::Bool(false));
        }
        let now = call(world, "time:monotonic", Args::default()).await?;
        let deferred_pids = call(
            world,
            "builtins:getattr",
            Args::new([holder.clone(), text("_fts_deferred_holder_pids"), Val::None]),
        )
        .await?;
        if ordered(
            world,
            &now,
            &call(
                world,
                "builtins:getattr",
                Args::new([
                    holder.clone(),
                    text("_fts_stale_retry_after"),
                    Val::Float(0.0),
                ]),
            )
            .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            if deferred_pids.is_none()
                || (equal(
                    world,
                    &call(
                        world,
                        "builtins:sorted",
                        Args::new([set(world, {
                            let mut all_1 = Vec::new();
                            let mut each_2 = Each::of(
                                world,
                                &world
                                    .call(&holder, "_foreign_state_db_holders", Args::default())
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_3) = each_2.next(world).await? {
                                let [part_4, part_5] = unpack(world, &thing_3).await?;
                                let pid = part_4;
                                let _path = part_5;
                                if !(ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_gt)
                                    .await?)
                                {
                                    continue;
                                }
                                all_1.push(pid.clone());
                            }
                            all_1
                        })
                        .await?]),
                    )
                    .await?,
                    &deferred_pids,
                )
                .await?)
            {
                return Ok(Val::Bool(false));
            }
            world
                .set(&holder, "_fts_stale_retry_interval", Val::Float(0.0))
                .await?;
        }
        let mut interval = call(
            world,
            "builtins:float",
            Args::new([call(
                world,
                "builtins:getattr",
                Args::new([
                    holder.clone(),
                    text("_fts_stale_retry_interval"),
                    Val::Float(0.0),
                ]),
            )
            .await?]),
        )
        .await?;
        if ordered(
            world,
            &interval,
            &Val::Float(0.0),
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            interval = world
                .look_up("persistence.sqlite._schema:_FTS_STALE_RETRY_SECONDS")
                .await?;
        }
        world
            .set(
                &holder,
                "_fts_stale_retry_after",
                op(world, Op::Add, &now, &interval).await?,
            )
            .await?;
        world
            .set(
                &holder,
                "_fts_stale_retry_interval",
                call(
                    world,
                    "builtins:min",
                    Args::new([
                        op(
                            world,
                            Op::Mul,
                            &call(
                                world,
                                "builtins:max",
                                Args::new([
                                    interval.clone(),
                                    world
                                        .look_up(
                                            "persistence.sqlite._schema:_FTS_STALE_RETRY_SECONDS",
                                        )
                                        .await?,
                                    Val::Float(1.0),
                                ]),
                            )
                            .await?,
                            &Val::Float(2.0),
                        )
                        .await?,
                        world
                            .look_up("persistence.sqlite._schema:_FTS_STALE_RETRY_MAX_SECONDS")
                            .await?,
                    ]),
                )
                .await?,
            )
            .await?;
        let mut done_6 = block(async {
            let scope_7 = world.get(&holder, "_lock").await?;
            enter(world, &scope_7).await?;
            let done_8 = block(async {
                if (world.get(&holder, "_conn").await?.is_none())
                    || !(world
                        .is_true(&world.get(&holder, "_fts_stale").await?)
                        .await?)
                {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
                let cursor = world
                    .call(
                        &world.get(&holder, "_conn").await?,
                        "cursor",
                        Args::default(),
                    )
                    .await?;
                let legacy = call(
                    world,
                    "persistence.sqlite._schema:_db_has_legacy_inline_fts",
                    Args::new([cursor.clone()]),
                )
                .await?;
                let recovered = call(
                    world,
                    "persistence.sqlite._schema:_recover_stale_fts",
                    Args::new([holder.clone(), cursor.clone()])
                        .with("legacy", legacy.clone())
                        .with("timeout_seconds", Val::Float(0.0)),
                )
                .await?;
                if world.is_true(&recovered).await? {
                    world
                        .set(&holder, "_fts_stale_retry_interval", Val::Float(0.0))
                        .await?;
                }
                let scope_9 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.look_up("sqlite3:Error").await?]),
                )
                .await?;
                enter(world, &scope_9).await?;
                let done_10 = block(async {
                    world
                        .call(
                            &world.get(&holder, "_conn").await?,
                            "commit",
                            Args::default(),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_9, done_10).await?;
                return Ok(Flow::Return(recovered.clone()));
            })
            .await;
            match leave(world, &scope_7, done_8).await? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_11) = &done_6 {
            let error_11 = error_11.clone();
            if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                done_6 = block(async {
world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "warning", Args::new([text("In-process retry of the deferred stale state.db FTS rebuild failed; will retry later.")]).with("exc_info", error_11.clone())).await?;
return Ok(Flow::Return(Val::Bool(false)));
}).await;
            }
        }
        match done_6? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_recover_stale_fts_locked`
fn recover_stale_fts_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let cursor = locals.take("cursor");
        let legacy = locals.take("legacy");
        let mut trigram_present = Val::None;
        let mut include_trigram = Val::None;
        let mut done_1 = block(async {
            trigram_present = Val::Bool(matches!(
                call(
                    world,
                    "persistence.sqlite._schema:_fts_table_probe",
                    Args::new([holder.clone(), cursor.clone(), text("messages_fts_trigram")])
                )
                .await?,
                Val::Bool(true)
            ));
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.look_up("sqlite3:DatabaseError").await?,
                    world.name("builtins:UnicodeDecodeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    include_trigram = Val::Bool(true);
                    Ok(Flow::Next)
                })
                .await;
            }
        } else if matches!(done_1, Ok(Flow::Next)) {
            done_1 = block(async {
                include_trigram = {
                    let first_4 = trigram_present.clone();
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        {
                            let first_3 = Val::Bool(!world.is_true(&legacy).await?);
                            if world.is_true(&first_3).await? {
                                call(
                                    world,
                                    "persistence.sqlite._schema:_trigram_tokenizer_available",
                                    Args::new([holder.clone(), cursor.clone()]),
                                )
                                .await?
                            } else {
                                first_3
                            }
                        }
                    }
                };
                Ok(Flow::Next)
            })
            .await;
        }
        done_1?;
        let mut drop_sql = world
            .call(
                &text(""),
                "join",
                Args::new([list({
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(
                        world,
                        &world
                            .look_up("persistence.sqlite._schema:_FTS_TRIGGERS")
                            .await?,
                    )
                    .await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let trigger = thing_7;
                        all_5.push({
                            let mut shown_8 = String::new();
                            shown_8.push_str("DROP TRIGGER IF EXISTS ");
                            shown_8 += &shown(world, &trigger, ' ', "").await?;
                            shown_8.push_str(";");
                            Val::from(shown_8)
                        });
                    }
                    all_5
                })]),
            )
            .await?;
        if world.is_true(&include_trigram).await? {
            drop_sql = change(
                world,
                Op::Add,
                &drop_sql,
                &text("DROP TABLE IF EXISTS messages_fts_trigram;"),
            )
            .await?;
        }
        drop_sql = change(
            world,
            Op::Add,
            &drop_sql,
            &text(
                "DROP VIEW IF EXISTS messages_fts_trigram_src;DROP TABLE IF EXISTS messages_fts;",
            ),
        )
        .await?;
        let mut rebuild_sql = Val::None;
        if world.is_true(&legacy).await? {
            rebuild_sql = op(
                world,
                Op::Add,
                &world
                    .look_up("persistence.sqlite._schema:LEGACY_FTS_SQL")
                    .await?,
                &if world.is_true(&include_trigram).await? {
                    world
                        .look_up("persistence.sqlite._schema:LEGACY_FTS_TRIGRAM_SQL")
                        .await?
                } else {
                    text("")
                },
            )
            .await?;
            rebuild_sql = change(
                world,
                Op::Add,
                &rebuild_sql,
                &call(
                    world,
                    "persistence.sqlite._schema:_legacy_inline_reinsert_sql",
                    Args::new([text("messages_fts"), Val::Int(16)]),
                )
                .await?,
            )
            .await?;
            if world.is_true(&include_trigram).await? {
                rebuild_sql = change(
                    world,
                    Op::Add,
                    &rebuild_sql,
                    &call(
                        world,
                        "persistence.sqlite._schema:_legacy_inline_reinsert_sql",
                        Args::new([text("messages_fts_trigram"), Val::Int(20)])
                            .with("delete_first", Val::Bool(true)),
                    )
                    .await?,
                )
                .await?;
            }
        } else {
            rebuild_sql = op(
                world,
                Op::Add,
                &world.look_up("persistence.sqlite._schema:FTS_SQL").await?,
                &if world.is_true(&include_trigram).await? {
                    world
                        .look_up("persistence.sqlite._schema:FTS_TRIGRAM_SQL")
                        .await?
                } else {
                    text("")
                },
            )
            .await?;
            rebuild_sql = change(
                world,
                Op::Add,
                &rebuild_sql,
                &text("INSERT INTO messages_fts(messages_fts) VALUES('rebuild');"),
            )
            .await?;
            if world.is_true(&include_trigram).await? {
                rebuild_sql = change(
                    world,
                    Op::Add,
                    &rebuild_sql,
                    &text(
                        "INSERT INTO messages_fts_trigram(messages_fts_trigram) VALUES('rebuild');",
                    ),
                )
                .await?;
            }
            rebuild_sql = change(
                world,
                Op::Add,
                &rebuild_sql,
                &op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &world
                                .look_up("persistence.sqlite._schema:_CLEAR_REBUILD_MARKERS_SQL")
                                .await?,
                            &text(";"),
                        )
                        .await?,
                        &world
                            .look_up("persistence.sqlite._schema:_DROP_RETIRED_TOOL_HIGH_WATER_SQL")
                            .await?,
                    )
                    .await?,
                    &text(";"),
                )
                .await?,
            )
            .await?;
        }
        let recovery_sql = op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &op(world, Op::Add, &text("BEGIN IMMEDIATE;"), &drop_sql).await?,
                &rebuild_sql,
            )
            .await?,
            &{
                let mut shown_9 = String::new();
                shown_9.push_str("DELETE FROM state_meta WHERE key IN ('");
                shown_9 += &shown(
                    world,
                    &world
                        .look_up("persistence.sqlite._schema:FTS_STALE_KEY")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_9.push_str("', '");
                shown_9 += &shown(
                    world,
                    &world
                        .look_up("persistence.sqlite._schema:FTS_REBUILD_DEFERRAL_KEY")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_9.push_str("');COMMIT;");
                Val::from(shown_9)
            },
        )
        .await?;
        let mut done_10 = block(async {
            world
                .call(&cursor, "executescript", Args::new([recovery_sql.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_11) = &done_10 {
            let error_11 = error_11.clone();
            if takes(
                world,
                &error_11,
                &world.look_up("sqlite3:DatabaseError").await?,
            )
            .await?
            {
                let exc = Val::from(error_11.clone());
                done_10 = block(async {
let scope_12 = call(world, "contextlib:suppress", Args::new([world.look_up("sqlite3:Error").await?])).await?;
enter(world, &scope_12).await?;
let done_13 = block(async {
world.call(&world.get(&cursor, "connection").await?, "rollback", Args::default()).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_12, done_13).await?;
call(world, "persistence.sqlite._schema:_drop_all_fts_triggers", Args::new([holder.clone(), cursor.clone()])).await?;
world.call(&world.get(&cursor, "connection").await?, "commit", Args::default()).await?;
world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "error", Args::new([text("Automatic rebuild of stale FTS indexes failed (%s); canonical writes remain enabled with FTS detached."), exc.clone()])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}).await;
            }
        }
        match done_10? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        world.set(&holder, "_fts_stale", Val::Bool(false)).await?;
        world.set(&holder, "_fts_enabled", Val::Bool(true)).await?;
        world
            .set(&holder, "_trigram_available", include_trigram.clone())
            .await?;
        world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "warning", Args::new([text("Rebuilt stale state.db FTS indexes from canonical messages and restored sync triggers.")])).await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite._schema:_trigram_tokenizer_available`
fn trigram_tokenizer_available(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let cursor = locals.take("cursor");
        let probe = text("temp.hermes_fts5_trigram_probe");
        world
            .call(
                &cursor,
                "execute",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("DROP TABLE IF EXISTS ");
                    shown_1 += &shown(world, &probe, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
        let mut done_2 = block(async {
            world
                .call(
                    &cursor,
                    "execute",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("CREATE VIRTUAL TABLE ");
                        shown_3 += &shown(world, &probe, ' ', "").await?;
                        shown_3.push_str(" USING fts5(content, tokenize='trigram')");
                        Val::from(shown_3)
                    }]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_2 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                let exc = Val::from(error_4.clone());
                done_2 = block(async {
                    if !(world
                        .is_true(
                            &call(
                                world,
                                "persistence.sqlite._schema:_is_trigram_unavailable_error",
                                Args::new([exc.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        return Err(error_4.clone());
                    }
                    call(
                        world,
                        "persistence.sqlite._schema:_warn_trigram_unavailable",
                        Args::new([holder.clone(), exc.clone()]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        block(async {
            world
                .call(
                    &cursor,
                    "execute",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("DROP TABLE IF EXISTS ");
                        shown_6 += &shown(world, &probe, ' ', "").await?;
                        Val::from(shown_6)
                    }]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match done_2? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite._schema:_parse_schema_columns`
fn parse_schema_columns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let schema_sql = locals.take("schema_sql");
        let home = locals.take("home");
        let mut cache_path = Val::None;
        let schema_hash = world
            .call(
                &call(
                    world,
                    "hashlib:sha256",
                    Args::new([world
                        .call(&schema_sql, "encode", Args::new([text("utf-8")]))
                        .await?]),
                )
                .await?,
                "hexdigest",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            cache_path = op(
                world,
                Op::Div,
                &op(world, Op::Div, &home, &text("cache")).await?,
                &text("schema_columns.json"),
            )
            .await?;
            let blob = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &cache_path,
                        "read_text",
                        Args::default().with("encoding", text("utf-8")),
                    )
                    .await?]),
            )
            .await?;
            let tables = if world
                .is_instance(&blob, &world.name("builtins:dict")?)
                .await?
                && (equal(
                    world,
                    &world
                        .call(&blob, "get", Args::new([text("schema_hash")]))
                        .await?,
                    &schema_hash,
                )
                .await?)
            {
                world
                    .call(&blob, "get", Args::new([text("tables")]))
                    .await?
            } else {
                Val::None
            };
            if world
                .is_instance(&tables, &world.name("builtins:dict")?)
                .await?
                && {
                    let mut found_3 = true;
                    let mut each_5 = Each::of(
                        world,
                        &world.call(&tables, "values", Args::default()).await?,
                    )
                    .await?;
                    'search_4: while let Some(thing_6) = each_5.next(world).await? {
                        let cols_2 = thing_6;
                        if !(world
                            .is_instance(&cols_2, &world.name("builtins:dict")?)
                            .await?
                            && {
                                let mut found_7 = true;
                                let mut each_9 = Each::of(
                                    world,
                                    &world.call(&cols_2, "values", Args::default()).await?,
                                )
                                .await?;
                                'search_8: while let Some(thing_10) = each_9.next(world).await? {
                                    let v = thing_10;
                                    if !(world
                                        .is_instance(&v, &world.name("builtins:str")?)
                                        .await?)
                                    {
                                        found_7 = false;
                                        break 'search_8;
                                    }
                                }
                                found_7
                            })
                        {
                            found_3 = false;
                            break 'search_4;
                        }
                    }
                    found_3
                }
            {
                return Ok(Flow::Return(tables.clone()));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let ref_ = call(world, "sqlite3:connect", Args::new([text(":memory:")])).await?;
        let mut table_columns = Val::None;
        let done_11 = block(async {
world.call(&ref_, "executescript", Args::new([schema_sql.clone()])).await?;
table_columns = NewDict::default().done();
let mut _cid = Val::None;
let mut col_name = Val::None;
let mut col_type = Val::None;
let mut notnull = Val::None;
let mut default = Val::None;
let mut pk = Val::None;
let mut parts = Val::None;
let mut each_12 = Each::of(world, &world.call(&world.call(&ref_, "execute", Args::new([text("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'")])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_13) = each_12.next(world).await? {
let [part_14] = unpack(world, &thing_13).await?;
let tbl = part_14;
let cols = NewDict::default().done();
let info = world.call(&world.call(&ref_, "execute", Args::new([{ let mut shown_15 = String::new();
shown_15.push_str("PRAGMA table_info(\"");
shown_15 += &shown(world, &tbl, ' ', "").await?;
shown_15.push_str("\")");
Val::from(shown_15) }])).await?, "fetchall", Args::default()).await?;
let mut each_16 = Each::of(world, &info).await?;
while let Some(thing_17) = each_16.next(world).await? {
let [part_18, part_19, part_20, part_21, part_22, part_23] = unpack(world, &thing_17).await?;
_cid = part_18;
col_name = part_19;
col_type = part_20;
notnull = part_21;
default = part_22;
pk = part_23;
parts = if world.is_true(&col_type).await? { list(vec![col_type.clone()]) } else { list(vec![]) };
if world.is_true(&notnull).await? && !world.is_true(&pk).await? {
world.call(&parts, "append", Args::new([text("NOT NULL")])).await?;
}
if !default.is_none() {
world.call(&parts, "append", Args::new([{ let mut shown_24 = String::new();
shown_24.push_str("DEFAULT ");
shown_24 += &shown(world, &default, ' ', "").await?;
Val::from(shown_24) }])).await?;
}
put_item(world, &cols, &col_name, world.call(&text(" "), "join", Args::new([parts.clone()])).await?).await?;
}
put_item(world, &table_columns, &tbl, cols.clone()).await?;
}
Ok(Flow::Next)
}).await;
        block(async {
            world.call(&ref_, "close", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        done_11?;
        if !cache_path.is_none() {
            let scope_26 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_26).await?;
            let done_27 = block(async {
                world
                    .call(
                        &world.get(&cache_path, "parent").await?,
                        "mkdir",
                        Args::default()
                            .with("parents", Val::Bool(true))
                            .with("exist_ok", Val::Bool(true)),
                    )
                    .await?;
                let [part_28, part_29] = unpack(
                    world,
                    &call(
                        world,
                        "tempfile:mkstemp",
                        Args::default()
                            .with(
                                "dir",
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([world.get(&cache_path, "parent").await?]),
                                )
                                .await?,
                            )
                            .with("prefix", text(".schema_columns.")),
                    )
                    .await?,
                )
                .await?;
                let fd = part_28;
                let tmp = part_29;
                let scope_30 = call(
                    world,
                    "os:fdopen",
                    Args::new([fd.clone(), text("w")]).with("encoding", text("utf-8")),
                )
                .await?;
                let entered_32 = enter(world, &scope_30).await?;
                let done_31 = block(async {
                    let fh = entered_32;
                    call(
                        world,
                        "json:dump",
                        Args::new([
                            {
                                let new_33 = NewDict::default();
                                new_33.put(text("schema_hash"), schema_hash.clone());
                                new_33.put(text("tables"), table_columns.clone());
                                new_33.done()
                            },
                            fh.clone(),
                        ]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_30, done_31).await?;
                call(
                    world,
                    "os:replace",
                    Args::new([tmp.clone(), cache_path.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_26, done_27).await?;
        }
        Ok(table_columns.clone())
    })
}

/// `persistence.sqlite._schema:_reconcile_columns`
fn reconcile_columns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let home = locals.take("home");
        let expected = call(
            world,
            "persistence.sqlite._schema:_parse_schema_columns",
            Args::new([
                world
                    .look_up("persistence.sqlite._schema:SCHEMA_SQL")
                    .await?,
                home.clone(),
            ]),
        )
        .await?;
        let mut rows = Val::None;
        let mut col_name = Val::None;
        let mut col_type = Val::None;
        let mut exc = Val::None;
        let mut message = Val::None;
        let mut each_1 = Each::of(
            world,
            &world.call(&expected, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let table_name = part_3;
            let declared_cols = part_4;
            let mut done_5 = block(async {
                rows = world
                    .call(
                        &world
                            .call(
                                &cursor,
                                "execute",
                                Args::new([{
                                    let mut shown_6 = String::new();
                                    shown_6.push_str("PRAGMA table_info(\"");
                                    shown_6 += &shown(world, &table_name, ' ', "").await?;
                                    shown_6.push_str("\")");
                                    Val::from(shown_6)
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
            if let Err(error_7) = &done_5 {
                let error_7 = error_7.clone();
                if takes(
                    world,
                    &error_7,
                    &world.look_up("sqlite3:OperationalError").await?,
                )
                .await?
                {
                    done_5 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            if !world.is_true(&rows).await? {
                continue;
            }
            let live_cols = set(world, {
                let mut all_8 = Vec::new();
                let mut each_9 = Each::of(world, &rows).await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let row = thing_10;
                    all_8.push(item(world, &row, &Val::Int(1)).await?);
                }
                all_8
            })
            .await?;
            let mut each_11 = Each::of(
                world,
                &world.call(&declared_cols, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_12) = each_11.next(world).await? {
                let [part_13, part_14] = unpack(world, &thing_12).await?;
                col_name = part_13;
                col_type = part_14;
                if contains(world, &live_cols, &col_name).await? {
                    continue;
                }
                let mut done_15 = block(async {
                    world
                        .call(
                            &cursor,
                            "execute",
                            Args::new([{
                                let mut shown_16 = String::new();
                                shown_16.push_str("ALTER TABLE \"");
                                shown_16 += &shown(world, &table_name, ' ', "").await?;
                                shown_16.push_str("\" ADD COLUMN ");
                                shown_16 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "persistence.sqlite._schema:_q",
                                        Args::new([col_name.clone()]),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_16.push_str(" ");
                                shown_16 += &shown(world, &col_type, ' ', "").await?;
                                Val::from(shown_16)
                            }]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_17) = &done_15 {
                    let error_17 = error_17.clone();
                    if takes(
                        world,
                        &error_17,
                        &world.look_up("sqlite3:OperationalError").await?,
                    )
                    .await?
                    {
                        exc = Val::from(error_17.clone());
                        done_15 = block(async {
message = world.call(&call(world, "builtins:str", Args::new([exc.clone()])).await?, "lower", Args::default()).await?;
if contains(world, &message, &text("duplicate column")).await? {
world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "debug", Args::new([text("reconcile %s.%s: %s"), table_name.clone(), col_name.clone(), exc.clone()])).await?;
return Ok(Flow::Continue);
}
if world.is_true(&call(world, "persistence.sqlite._schema:is_sqlite_lock_error", Args::new([exc.clone()])).await?).await? {
return Err(error_17.clone());
}
world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "warning", Args::new([text("reconcile %s.%s failed; store remains behind SCHEMA_SQL: %s"), table_name.clone(), col_name.clone(), exc.clone()])).await?;
Ok(Flow::Next)
}).await;
                    }
                }
                match done_15? {
                    Flow::Continue => continue,
                    Flow::Next | Flow::Return(_) | Flow::Break => {}
                }
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_live_pk_columns`
fn live_pk_columns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let table = locals.take("table");
        let mut rows = Val::None;
        let mut done_1 = block(async {
            rows = world
                .call(
                    &world
                        .call(
                            &cursor,
                            "execute",
                            Args::new([{
                                let mut shown_2 = String::new();
                                shown_2.push_str("PRAGMA table_info(\"");
                                shown_2 += &shown(world, &table, ' ', "").await?;
                                shown_2.push_str("\")");
                                Val::from(shown_2)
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
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                done_1 = block(async {
                    rows = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        if !world.is_true(&rows).await? {
            return Ok(Val::None);
        }
        Ok(list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([list({
                        let mut all_7 = Vec::new();
                        let mut each_8 = Each::of(world, &rows).await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let r = thing_9;
                            if !(world.is_true(&item(world, &r, &Val::Int(5)).await?).await?) {
                                continue;
                            }
                            all_7.push(r.clone());
                        }
                        all_7
                    })])
                    .with(
                        "key",
                        world.closure(
                            "persistence.sqlite._schema:_live_pk_columns.<locals>.<lambda>",
                            &[],
                            live_pk_columns_lambda,
                            vec![Param {
                                name: "r",
                                kind: "",
                                default: None,
                            }],
                            &[],
                        ),
                    ),
                )
                .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let r = thing_6;
                all_4.push(item(world, &r, &Val::Int(1)).await?);
            }
            all_4
        }))
    })
}

/// `persistence.sqlite._schema:_live_pk_columns.<locals>.<lambda>`
fn live_pk_columns_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let r = locals.take("r");
        Ok(item(world, &r, &Val::Int(5)).await?)
    })
}

/// `persistence.sqlite._schema:_rebuild_table`
fn rebuild_table(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let table = locals.take("table");
        let legacy_name = locals.take("legacy_name");
        let ddl = locals.take("ddl");
        let copy_sql = locals.take("copy_sql");
        let indexes = locals.take("indexes");
        let conn = world.get(&cursor, "connection").await?;
        if world
            .is_true(&world.get(&conn, "in_transaction").await?)
            .await?
        {
            call(
                world,
                "persistence.sqlite._schema:_rebuild_table_statements",
                Args::new([
                    cursor.clone(),
                    table.clone(),
                    legacy_name.clone(),
                    ddl.clone(),
                    copy_sql.clone(),
                    indexes.clone(),
                ]),
            )
            .await?;
            return Ok(Val::None);
        }
        world
            .call(&cursor, "execute", Args::new([text("BEGIN IMMEDIATE")]))
            .await?;
        let mut done_1 = block(async {
            call(
                world,
                "persistence.sqlite._schema:_rebuild_table_statements",
                Args::new([
                    cursor.clone(),
                    table.clone(),
                    legacy_name.clone(),
                    ddl.clone(),
                    copy_sql.clone(),
                    indexes.clone(),
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:BaseException")?).await? {
                done_1 = block(async {
                    world
                        .call(&cursor, "execute", Args::new([text("ROLLBACK")]))
                        .await?;
                    return Err(error_2.clone());
                })
                .await;
            }
        }
        done_1?;
        world
            .call(&cursor, "execute", Args::new([text("COMMIT")]))
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_rebuild_table_statements`
fn rebuild_table_statements(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let table = locals.take("table");
        let legacy_name = locals.take("legacy_name");
        let ddl = locals.take("ddl");
        let copy_sql = locals.take("copy_sql");
        let indexes = locals.take("indexes");
        world
            .call(
                &cursor,
                "execute",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("ALTER TABLE ");
                    shown_1 += &shown(world, &table, ' ', "").await?;
                    shown_1.push_str(" RENAME TO ");
                    shown_1 += &shown(world, &legacy_name, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
        world
            .call(&cursor, "execute", Args::new([ddl.clone()]))
            .await?;
        world
            .call(&cursor, "execute", Args::new([copy_sql.clone()]))
            .await?;
        world
            .call(
                &cursor,
                "execute",
                Args::new([{
                    let mut shown_2 = String::new();
                    shown_2.push_str("DROP TABLE ");
                    shown_2 += &shown(world, &legacy_name, ' ', "").await?;
                    Val::from(shown_2)
                }]),
            )
            .await?;
        let mut each_3 = Each::of(world, &indexes).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let sql = thing_4;
            world
                .call(&cursor, "execute", Args::new([sql.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_heal_gateway_routing_pk`
fn heal_gateway_routing_pk(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let pk_cols = call(
            world,
            "persistence.sqlite._schema:_live_pk_columns",
            Args::new([cursor.clone(), text("gateway_routing")]),
        )
        .await?;
        if pk_cols.is_none()
            || (equal(
                world,
                &pk_cols,
                &list(vec![text("scope"), text("session_key")]),
            )
            .await?)
        {
            return Ok(Val::None);
        }
        world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "info", Args::new([text("gateway_routing has legacy primary key %r; rebuilding with composite (scope, session_key) key"), pk_cols.clone()])).await?;
        call(world, "persistence.sqlite._schema:_rebuild_table", Args::new([cursor.clone(), text("gateway_routing"), text("gateway_routing_legacy_pk"), text("CREATE TABLE gateway_routing (\n    scope TEXT NOT NULL DEFAULT '',\n    session_key TEXT NOT NULL,\n    entry_json TEXT NOT NULL,\n    updated_at REAL NOT NULL,\n    PRIMARY KEY (scope, session_key)\n)"), text("INSERT OR REPLACE INTO gateway_routing (scope, session_key, entry_json, updated_at) SELECT COALESCE(scope, ''), session_key, entry_json, updated_at FROM gateway_routing_legacy_pk ORDER BY updated_at ASC")])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_heal_session_model_usage_pk`
fn heal_session_model_usage_pk(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let pk_cols = call(
            world,
            "persistence.sqlite._schema:_live_pk_columns",
            Args::new([cursor.clone(), text("session_model_usage")]),
        )
        .await?;
        if pk_cols.is_none() || (contains(world, &pk_cols, &text("task")).await?) {
            return Ok(Val::None);
        }
        world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "info", Args::new([text("session_model_usage has legacy primary key %r (missing task); rebuilding with composite 6-column key"), call(world, "builtins:sorted", Args::new([pk_cols.clone()])).await?])).await?;
        world
            .call(
                &cursor,
                "execute",
                Args::new([text("PRAGMA foreign_keys=OFF")]),
            )
            .await?;
        let mut done_1 = block(async {
call(world, "persistence.sqlite._schema:_rebuild_table", Args::new([cursor.clone(), text("session_model_usage"), text("session_model_usage_legacy_pk"), world.look_up("persistence.sqlite._schema:_SESSION_MODEL_USAGE_HEAL_DDL").await?, text("INSERT OR IGNORE INTO session_model_usage (\n                       session_id, model, billing_provider, billing_base_url,\n                       billing_mode, task, api_call_count, input_tokens,\n                       output_tokens, cache_read_tokens, cache_write_tokens,\n                       reasoning_tokens, estimated_cost_usd, actual_cost_usd,\n                       cost_status, cost_source, first_seen, last_seen\n                   )\n                   SELECT session_id, model,\n                          COALESCE(billing_provider, ''),\n                          COALESCE(billing_base_url, ''),\n                          COALESCE(billing_mode, ''),\n                          COALESCE(task, ''),\n                          api_call_count, input_tokens,\n                          output_tokens, cache_read_tokens, cache_write_tokens,\n                          reasoning_tokens, estimated_cost_usd, actual_cost_usd,\n                          cost_status, cost_source, first_seen, last_seen\n                   FROM session_model_usage_legacy_pk"), world.look_up("persistence.sqlite._schema:_SESSION_MODEL_USAGE_INDEX_SQL").await?])).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("persistence.sqlite._schema:logger").await?,
                            "debug",
                            Args::new([
                                text("session_model_usage PK heal skipped: %s"),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        block(async {
            world
                .call(
                    &cursor,
                    "execute",
                    Args::new([text("PRAGMA foreign_keys=ON")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_heal_reset_rows_carrying_a_delegate_marker`
fn heal_reset_rows_carrying_a_delegate_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let cursor = locals.take("cursor");
        let polluted = {
            let mut shown_1 = String::new();
            shown_1.push_str(
                "session_key IS NOT NULL AND session_key != '' AND json_valid(model_config) AND ",
            );
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite._schema:_sql_json_extract",
                    Args::new([text("model_config"), text("$._delegate_from")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" IS NOT NULL AND ");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite._schema:_sql_json_extract",
                    Args::new([text("model_config"), text("$._reset_from")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" IS NOT NULL");
            Val::from(shown_1)
        };
        let mut ids = Val::None;
        let mut healed = Val::None;
        let mut done_2 = block(async {
ids = list({ let mut all_3 = Vec::new();
let mut each_4 = Each::of(world, &world.call(&world.call(&cursor, "execute", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("SELECT id FROM sessions WHERE ");
shown_6 += &shown(world, &polluted, ' ', "").await?;
Val::from(shown_6) }])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
let row = thing_5;
all_3.push(item(world, &row, &Val::Int(0)).await?);
}
all_3 });
if !world.is_true(&ids).await? {
return Ok(Flow::Return(Val::None));
}
healed = world.get(&world.call(&cursor, "execute", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("UPDATE sessions SET model_config = json_remove(model_config, '$._delegate_from') WHERE ");
shown_7 += &shown(world, &polluted, ' ', "").await?;
Val::from(shown_7) }])).await?, "rowcount").await?;
Ok(Flow::Next)
}).await;
        if let Err(error_8) = &done_2 {
            let error_8 = error_8.clone();
            if takes(
                world,
                &error_8,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                let exc = Val::from(error_8.clone());
                done_2 = block(async {
                    world
                        .call(
                            &world.look_up("persistence.sqlite._schema:logger").await?,
                            "debug",
                            Args::new([
                                text("reset-row delegate-marker heal skipped: %s"),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "persistence.sqlite._schema:_index_healed_rows_for_trigram",
            Args::new([holder.clone(), cursor.clone(), ids.clone()]),
        )
        .await?;
        world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "warning", Args::new([text("Healed %d chat session(s) hidden by a stray _delegate_from marker (#109073)"), healed.clone()])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_index_healed_rows_for_trigram`
fn index_healed_rows_for_trigram(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let cursor = locals.take("cursor");
        let session_ids = locals.take("session_ids");
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite._schema:_db_has_legacy_inline_fts",
                    Args::new([cursor.clone()]),
                )
                .await?,
            )
            .await?
            || !(world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite._schema:_fts_table_probe",
                        Args::new([holder.clone(), cursor.clone(), text("messages_fts_trigram")]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let marks = world
            .call(
                &text(", "),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &session_ids).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let _unused = thing_3;
                        all_1.push(text("?"));
                    }
                    all_1
                })]),
            )
            .await?;
        world.call(&cursor, "execute", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("INSERT INTO messages_fts_trigram(rowid, content, tool_name) SELECT m.id, m.content, m.tool_name FROM messages m JOIN sessions s ON s.id = m.session_id WHERE m.session_id IN (");
shown_4 += &shown(world, &marks, ' ', "").await?;
shown_4.push_str(") AND m.role <> 'tool' AND ");
shown_4 += &shown(world, &call(world, "persistence.sqlite._schema:fts_trigram_session_sql", Args::new([text("s")])).await?, ' ', "").await?;
shown_4.push_str(" AND (m.id > COALESCE((SELECT CAST(value AS INTEGER) FROM state_meta WHERE key = 'fts_rebuild_high_water'), -1) OR m.id <= COALESCE((SELECT CAST(value AS INTEGER) FROM state_meta WHERE key = 'fts_rebuild_progress'), -1)) AND NOT EXISTS (SELECT 1 FROM messages_fts_trigram_docsize d WHERE d.id = m.id)");
Val::from(shown_4) }, session_ids.clone()])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_init_schema`
fn init_schema(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        call(
            world,
            "persistence.sqlite._schema:report_startup_progress",
            Args::new([Val::Float(600.0)]).with("phase", text("state_db_init_schema")),
        )
        .await?;
        let legacy_refusal_repair_done = world
            .look_up(
                "persistence.sqlite.conversation._store.legacy_refusal:LEGACY_REFUSAL_REPAIR_DONE",
            )
            .await?;
        let advance_legacy_refusal_repair = world.look_up("persistence.sqlite.conversation._store.legacy_refusal:advance_legacy_refusal_repair").await?;
        let conn = world.get(&holder, "_conn").await?;
        if conn.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "sqlite3:ProgrammingError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("SessionDB for ");
                        shown_1 +=
                            &shown(world, &world.get(&holder, "db_path").await?, ' ', "").await?;
                        shown_1.push_str(" is closed");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let cursor = world.call(&conn, "cursor", Args::default()).await?;
        world
            .call(
                &cursor,
                "executescript",
                Args::new([world
                    .look_up("persistence.sqlite._schema:SCHEMA_SQL")
                    .await?]),
            )
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite._schema:drop_retired_cjk_index",
                    Args::new([cursor.clone()]),
                )
                .await?,
            )
            .await?
        {
            world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "warning", Args::new([text("Removed the retired messages_fts_cjk index; CJK search now uses the trigram index. `hermes sessions optimize-storage` reclaims its disk space. %s is no longer loaded and can be deleted."), op(world, Op::Div, &op(world, Op::Div, &world.get(&holder, "db_path.parent").await?, &text("lib")).await?, &text("libfts5_cjk.so")).await?])).await?;
        }
        call(
            world,
            "persistence.sqlite._schema:_reconcile_columns",
            Args::new([cursor.clone(), world.get(&holder, "db_path.parent").await?]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite._schema:_heal_gateway_routing_pk",
            Args::new([holder.clone(), cursor.clone()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite._schema:_heal_session_model_usage_pk",
            Args::new([holder.clone(), cursor.clone()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite._schema:_heal_reset_rows_carrying_a_delegate_marker",
            Args::new([holder.clone(), cursor.clone()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite._schema:create_state_meta_value_indexes",
            Args::new([cursor.clone()]),
        )
        .await?;
        let mut done_2 = block(async {
world.call(&cursor, "execute", Args::new([text("CREATE INDEX IF NOT EXISTS idx_messages_platform_msg_id ON messages(session_id, platform_message_id) WHERE platform_message_id IS NOT NULL")])).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                let exc = Val::from(error_3.clone());
                done_2 = block(async {
                    world
                        .call(
                            &world.look_up("persistence.sqlite._schema:logger").await?,
                            "debug",
                            Args::new([
                                text("idx_messages_platform_msg_id create skipped: %s"),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_2?;
        call(
            world,
            "persistence.sqlite._schema:_execute_ddl_skipping_settled_triggers",
            Args::new([
                cursor.clone(),
                world
                    .look_up("persistence.sqlite._schema:DEFERRED_INDEX_SQL")
                    .await?,
            ]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite._schema:_execute_ddl_skipping_settled_triggers",
            Args::new([
                cursor.clone(),
                world
                    .look_up("persistence.sqlite._schema:SESSIONS_LIST_REVISION_SQL")
                    .await?,
            ]),
        )
        .await?;
        let scope_4 = call(
            world,
            "contextlib:suppress",
            Args::new([world.look_up("sqlite3:OperationalError").await?]),
        )
        .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            if !world
                .call(
                    &world
                        .call(
                            &cursor,
                            "execute",
                            Args::new([text(
                                "SELECT 1 FROM messages WHERE active IS NULL LIMIT 1",
                            )]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?
                .is_none()
            {
                world
                    .call(
                        &cursor,
                        "execute",
                        Args::new([text("UPDATE messages SET active = 1 WHERE active IS NULL")]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_4, done_5).await?;
        let fts5_available = call(
            world,
            "persistence.sqlite._schema:_sqlite_supports_fts5",
            Args::new([holder.clone(), cursor.clone()]),
        )
        .await?;
        let stale_row = world
            .call(
                &world
                    .call(
                        &cursor,
                        "execute",
                        Args::new([
                            text("SELECT 1 FROM state_meta WHERE key = ? LIMIT 1"),
                            Val::tuple([world
                                .look_up("persistence.sqlite._schema:FTS_STALE_KEY")
                                .await?]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        world
            .set(&holder, "_fts_stale", Val::Bool(!stale_row.is_none()))
            .await?;
        if world
            .is_true(&world.get(&holder, "_fts_stale").await?)
            .await?
        {
            call(
                world,
                "persistence.sqlite._schema:_drop_all_fts_triggers",
                Args::new([holder.clone(), cursor.clone()]),
            )
            .await?;
        }
        if !world.is_true(&fts5_available).await? {
            call(
                world,
                "persistence.sqlite._schema:_drop_fts_triggers",
                Args::new([cursor.clone()]),
            )
            .await?;
        }
        let row = world
            .call(
                &world
                    .call(
                        &cursor,
                        "execute",
                        Args::new([text("SELECT version FROM schema_version LIMIT 1")]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none() {
            world
                .call(
                    &cursor,
                    "execute",
                    Args::new([
                        text("INSERT INTO schema_version (version) VALUES (?)"),
                        Val::tuple([world
                            .look_up("persistence.sqlite._schema:SCHEMA_VERSION")
                            .await?]),
                    ]),
                )
                .await?;
            let now_iso = world
                .call(
                    &call(
                        world,
                        "datetime:datetime.now",
                        Args::new([world.look_up("datetime:UTC").await?]),
                    )
                    .await?,
                    "isoformat",
                    Args::default(),
                )
                .await?;
            world
                .call(
                    &cursor,
                    "executemany",
                    Args::new([
                        text("INSERT OR IGNORE INTO state_meta (key, value) VALUES (?, ?)"),
                        list(vec![
                            Val::tuple([
                                text("store_instance_id"),
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([call(world, "uuid:uuid4", Args::default()).await?]),
                                )
                                .await?,
                            ]),
                            Val::tuple([text("store_created_at_utc"), now_iso.clone()]),
                            Val::tuple([
                                world
                                    .look_up(
                                        "persistence.sqlite._schema:_MESSAGE_UID_BACKFILL_DONE",
                                    )
                                    .await?,
                                text("1"),
                            ]),
                            Val::tuple([legacy_refusal_repair_done.clone(), text("1")]),
                        ]),
                    ]),
                )
                .await?;
        } else {
            call(
                world,
                "persistence.sqlite._schema:_run_data_migrations",
                Args::new([
                    holder.clone(),
                    cursor.clone(),
                    item(world, &row, &Val::Int(0)).await?,
                    fts5_available.clone(),
                ]),
            )
            .await?;
        }
        call(
            world,
            "persistence.sqlite._schema:_ensure_unique_title_index",
            Args::new([holder.clone(), cursor.clone()]),
        )
        .await?;
        if world.is_true(&fts5_available).await? {
            call(
                world,
                "persistence.sqlite._schema:_init_fts",
                Args::new([holder.clone(), cursor.clone()]),
            )
            .await?;
            call(
                world,
                "persistence.sqlite._schema:_stamp_settled_fts_layout",
                Args::new([holder.clone(), cursor.clone()]),
            )
            .await?;
        }
        world.call(&conn, "commit", Args::default()).await?;
        world
            .call(
                &advance_legacy_refusal_repair,
                "__call__",
                Args::new([holder.clone(), conn.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_stamp_settled_fts_layout`
fn stamp_settled_fts_layout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let cursor = locals.take("cursor");
        if world
            .is_true(&world.get(&holder, "_fts_stale").await?)
            .await?
            || !(world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite._schema:fts_layout_current",
                        Args::new([cursor.clone()]),
                    )
                    .await?,
                )
                .await?)
            || (!call(
                world,
                "persistence.sqlite._schema:_meta_row",
                Args::new([cursor.clone(), text("fts_rebuild_high_water")]),
            )
            .await?
            .is_none())
            || world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite._schema:_has_fts_trash",
                        Args::new([holder.clone(), cursor.clone()]),
                    )
                    .await?,
                )
                .await?
            || world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite._schema:_fts_external_index_empty_with_messages",
                        Args::new([holder.clone(), cursor.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        if world.call(&world.call(&cursor, "execute", Args::new([text("SELECT 1 FROM state_meta WHERE key = 'fts_storage_version' AND value = ? LIMIT 1"), Val::tuple([call(world, "builtins:str", Args::new([world.look_up("persistence.sqlite._schema:FTS_STORAGE_VERSION").await?])).await?])])).await?, "fetchone", Args::default()).await?.is_none() {
world.call(&cursor, "execute", Args::new([world.look_up("persistence.sqlite._schema:_STATE_META_UPSERT_SQL").await?, Val::tuple([text("fts_storage_version"), call(world, "builtins:str", Args::new([world.look_up("persistence.sqlite._schema:FTS_STORAGE_VERSION").await?])).await?])])).await?;
}
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_best_effort_backfill`
fn best_effort_backfill(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let version = locals.take("version");
        let stamps = locals.take("stamps");
        let swallow = locals.take("swallow");
        let mut done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &swallow).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    if world.is_true(&stamps).await?
                        && world
                            .is_instance(&exc, &world.look_up("sqlite3:OperationalError").await?)
                            .await?
                        && world
                            .is_true(
                                &call(
                                    world,
                                    "persistence.sqlite._schema:is_sqlite_lock_error",
                                    Args::new([exc.clone()]),
                                )
                                .await?,
                            )
                            .await?
                    {
                        return Err(error_2.clone());
                    }
                    world
                        .call(
                            &world.look_up("persistence.sqlite._schema:logger").await?,
                            "debug",
                            Args::new([
                                text("v%d data migration skipped: %s"),
                                version.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_run_data_migrations`
fn run_data_migrations(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let cursor = locals.take("cursor");
        let current_version = locals.take("current_version");
        let fts5_available = locals.take("fts5_available");
        call(
            world,
            "persistence.sqlite._schema:report_startup_progress",
            Args::new([Val::Float(600.0)]).with("phase", text("state_db_data_migrations")),
        )
        .await?;
        if ordered(
            world,
            &current_version,
            &Val::Int(16),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let scope_1 = call(
                world,
                "persistence.sqlite._schema:_best_effort_backfill",
                Args::new([Val::Int(16)]).with("stamps", fts5_available.clone()),
            )
            .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
world.call(&cursor, "execute", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("UPDATE sessions SET model_config = json_set(COALESCE(model_config, '{}'), '$._delegate_from', parent_session_id) WHERE parent_session_id IS NOT NULL AND ");
shown_3 += &shown(world, &call(world, "persistence.sqlite._schema:_sql_json_extract", Args::new([text("model_config"), text("$._delegate_from")])).await?, ' ', "").await?;
shown_3.push_str(" IS NULL AND ");
shown_3 += &shown(world, &call(world, "persistence.sqlite._schema:_ephemeral_child_sql", Args::new([text("sessions")])).await?, ' ', "").await?;
Val::from(shown_3) }])).await?;
world.call(&cursor, "execute", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("UPDATE sessions SET model_config = json_set(COALESCE(model_config, '{}'), '$._delegate_from', '__orphaned__') WHERE parent_session_id IS NULL AND ");
shown_4 += &shown(world, &call(world, "persistence.sqlite._schema:_sql_json_extract", Args::new([text("model_config"), text("$._delegate_from")])).await?, ' ', "").await?;
shown_4.push_str(" IS NULL AND ");
shown_4 += &shown(world, &call(world, "persistence.sqlite._schema:_sql_json_extract", Args::new([text("model_config"), text("$._branched_from")])).await?, ' ', "").await?;
shown_4.push_str(" IS NULL AND title IS NULL AND message_count <= 25 AND EXISTS (SELECT 1 FROM messages m             WHERE m.session_id = sessions.id AND m.role = 'tool') AND NOT EXISTS (SELECT 1 FROM sessions ch                 WHERE ch.parent_session_id = sessions.id)");
Val::from(shown_4) }])).await?;
Ok(Flow::Next)
}).await;
            leave(world, &scope_1, done_2).await?;
        }
        if ordered(
            world,
            &current_version,
            &Val::Int(18),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let scope_5 = call(
                world,
                "persistence.sqlite._schema:_best_effort_backfill",
                Args::new([Val::Int(18)])
                    .with("stamps", fts5_available.clone())
                    .with("swallow", world.name("builtins:Exception")?),
            )
            .await?;
            enter(world, &scope_5).await?;
            let done_6 = block(async {
                call(
                    world,
                    "persistence.sqlite._schema:_backfill_gateway_metadata_from_sessions_json",
                    Args::new([holder.clone(), cursor.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_5, done_6).await?;
        }
        if ordered(
            world,
            &current_version,
            &Val::Int(20),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let scope_7 = call(
                world,
                "persistence.sqlite._schema:_best_effort_backfill",
                Args::new([Val::Int(20)]).with("stamps", fts5_available.clone()),
            )
            .await?;
            enter(world, &scope_7).await?;
            let done_8 = block(async {
                world
                    .call(
                        &cursor,
                        "execute",
                        Args::new([world
                            .look_up("persistence.sqlite._schema:_SESSION_MODEL_USAGE_V20_SEED_SQL")
                            .await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_7, done_8).await?;
        }
        if ordered(
            world,
            &current_version,
            &Val::Int(22),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            call(
                world,
                "persistence.sqlite._schema:_migrate_v22_session_model_usage",
                Args::new([holder.clone(), cursor.clone()]),
            )
            .await?;
        }
        if (ordered(
            world,
            &current_version,
            &Val::Int(23),
            std::cmp::Ordering::is_lt,
        )
        .await?)
            && world.is_true(&fts5_available).await?
            && world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite._schema:_db_needs_fts_storage_upgrade",
                        Args::new([cursor.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            world
                .call(
                    &holder,
                    "set_meta",
                    Args::new([text("fts_optimize_available"), text("1")])
                        .with("cursor", cursor.clone()),
                )
                .await?;
        }
        if ordered(
            world,
            &current_version,
            &Val::Int(25),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            call(
                world,
                "persistence.sqlite._schema:_dedupe_legacy_system_prompts",
                Args::new([holder.clone(), cursor.clone()]),
            )
            .await?;
        }
        if ordered(
            world,
            &current_version,
            &Val::Int(33),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let scope_9 = call(
                world,
                "persistence.sqlite._schema:_best_effort_backfill",
                Args::new([Val::Int(33)]).with("stamps", fts5_available.clone()),
            )
            .await?;
            enter(world, &scope_9).await?;
            let done_10 = block(async {
world.call(&cursor, "execute", Args::new([{ let mut shown_11 = String::new();
shown_11.push_str("UPDATE sessions SET model_config = json_set(COALESCE(model_config, '{}'), '$._delegate_from', parent_session_id) WHERE source = 'subagent' AND parent_session_id IS NOT NULL AND json_valid(COALESCE(model_config, '{}')) AND ");
shown_11 += &shown(world, &call(world, "persistence.sqlite._schema:_sql_json_extract", Args::new([text("model_config"), text("$._delegate_from")])).await?, ' ', "").await?;
shown_11.push_str(" IS NULL AND NOT EXISTS (SELECT 1 FROM sessions p WHERE p.id = sessions.parent_session_id AND p.source = 'subagent' AND p.end_reason = 'compression')");
Val::from(shown_11) }])).await?;
Ok(Flow::Next)
}).await;
            leave(world, &scope_9, done_10).await?;
        }
        if ordered(
            world,
            &current_version,
            &Val::Int(34),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let scope_12 = call(
                world,
                "persistence.sqlite._schema:_best_effort_backfill",
                Args::new([Val::Int(34)]).with("stamps", fts5_available.clone()),
            )
            .await?;
            enter(world, &scope_12).await?;
            let done_13 = block(async {
world.call(&cursor, "execute", Args::new([{ let mut shown_14 = String::new();
shown_14.push_str("UPDATE sessions SET model_config = json_set(COALESCE(model_config, '{}'), '$._chat_adopted', json('true')) WHERE handoff_state IN ('pending', 'running', 'completed', 'failed') AND created_source = 'subagent' AND NOT (COALESCE(end_reason, '') = 'compression' AND EXISTS (SELECT 1 FROM sessions c WHERE c.parent_session_id = sessions.id ");
shown_14 += &shown(world, &call(world, "persistence.sqlite._schema:_non_continuation_child_sql", Args::new([text("c."), text("sessions.id")])).await?, ' ', "").await?;
shown_14.push_str(")) AND json_valid(COALESCE(model_config, '{}')) AND COALESCE(");
shown_14 += &shown(world, &call(world, "persistence.sqlite._schema:_sql_json_extract", Args::new([text("model_config"), text("$._delegate_from")])).await?, ' ', "").await?;
shown_14.push_str(", '') = '' AND ");
shown_14 += &shown(world, &call(world, "persistence.sqlite._schema:_sql_json_extract", Args::new([text("model_config"), text("$._chat_adopted")])).await?, ' ', "").await?;
shown_14.push_str(" IS NULL");
Val::from(shown_14) }])).await?;
Ok(Flow::Next)
}).await;
            leave(world, &scope_12, done_13).await?;
        }
        if ordered(
            world,
            &current_version,
            &Val::Int(35),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let scope_15 = call(
                world,
                "persistence.sqlite._schema:_best_effort_backfill",
                Args::new([Val::Int(35)]).with("stamps", fts5_available.clone()),
            )
            .await?;
            enter(world, &scope_15).await?;
            let done_16 = block(async {
let mut each_17 = Each::of(world, &call(world, "persistence.sqlite._schema:_first_segments_not_marked_with_their_parent", Args::new([cursor.clone()])).await?).await?;
while let Some(thing_18) = each_17.next(world).await? {
let [part_19, part_20] = unpack(world, &thing_18).await?;
let session_id = part_19;
let parent_id = part_20;
world.call(&cursor, "execute", Args::new([text("UPDATE sessions SET model_config = json_set(model_config, '$._delegate_from', ?) WHERE id = ?"), Val::tuple([parent_id.clone(), session_id.clone()])])).await?;
}
Ok(Flow::Next)
}).await;
            leave(world, &scope_15, done_16).await?;
        }
        call(
            world,
            "persistence.sqlite._schema:_advance_message_uid_backfill",
            Args::new([holder.clone(), cursor.clone()]),
        )
        .await?;
        let mut fts_migrations_complete = Val::Bool(true);
        if (ordered(
            world,
            &current_version,
            &Val::Int(30),
            std::cmp::Ordering::is_lt,
        )
        .await?)
            && world.is_true(&fts5_available).await?
        {
            fts_migrations_complete = call(
                world,
                "persistence.sqlite._schema:_migrate_trigram_cron_exclusion",
                Args::new([holder.clone(), cursor.clone()]),
            )
            .await?;
        }
        if (ordered(
            world,
            &current_version,
            &world
                .look_up("persistence.sqlite._schema:SCHEMA_VERSION")
                .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?)
            && world.is_true(&fts_migrations_complete).await?
            && world.is_true(&fts5_available).await?
        {
            world
                .call(
                    &cursor,
                    "execute",
                    Args::new([
                        text("UPDATE schema_version SET version = ?"),
                        Val::tuple([world
                            .look_up("persistence.sqlite._schema:SCHEMA_VERSION")
                            .await?]),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_advance_message_uid_backfill`
fn advance_message_uid_backfill(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let cursor = locals.take("cursor");
        if !call(
            world,
            "persistence.sqlite._schema:_meta_row",
            Args::new([
                cursor.clone(),
                world
                    .look_up("persistence.sqlite._schema:_MESSAGE_UID_BACKFILL_DONE")
                    .await?,
            ]),
        )
        .await?
        .is_none()
        {
            return Ok(Val::None);
        }
        let row = call(
            world,
            "persistence.sqlite._schema:_meta_row",
            Args::new([
                cursor.clone(),
                world
                    .look_up("persistence.sqlite._schema:_MESSAGE_UID_BACKFILL_CURSOR")
                    .await?,
            ]),
        )
        .await?;
        let mut done_through = if world.is_true(&row).await? {
            call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::Int(0)
        };
        let high = {
            let first_1 = item(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &cursor,
                                "execute",
                                Args::new([text("SELECT MAX(rowid) FROM messages")]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Int(0)
            }
        };
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &world
                .look_up("persistence.sqlite._schema:_MESSAGE_UID_BACKFILL_BUDGET_S")
                .await?,
        )
        .await?;
        while ordered(world, &done_through, &high, std::cmp::Ordering::is_lt).await? {
            let upper = op(
                world,
                Op::Add,
                &done_through,
                &world
                    .look_up("persistence.sqlite._schema:_MESSAGE_UID_BACKFILL_CHUNK")
                    .await?,
            )
            .await?;
            world.call(&cursor, "execute", Args::new([text("UPDATE messages SET message_uid = lower(hex(randomblob(16))) WHERE rowid > ? AND rowid <= ? AND message_uid IS NULL"), Val::tuple([done_through.clone(), upper.clone()])])).await?;
            done_through = upper.clone();
            if (ordered(world, &done_through, &high, std::cmp::Ordering::is_lt).await?)
                && (ordered(
                    world,
                    &call(world, "time:monotonic", Args::default()).await?,
                    &deadline,
                    std::cmp::Ordering::is_ge,
                )
                .await?)
            {
                world
                    .call(
                        &holder,
                        "set_meta",
                        Args::new([
                            world
                                .look_up("persistence.sqlite._schema:_MESSAGE_UID_BACKFILL_CURSOR")
                                .await?,
                            call(world, "builtins:str", Args::new([done_through.clone()])).await?,
                        ])
                        .with("cursor", cursor.clone()),
                    )
                    .await?;
                return Ok(Val::None);
            }
        }
        world
            .call(
                &holder,
                "set_meta",
                Args::new([
                    world
                        .look_up("persistence.sqlite._schema:_MESSAGE_UID_BACKFILL_DONE")
                        .await?,
                    text("1"),
                ])
                .with("cursor", cursor.clone()),
            )
            .await?;
        call(
            world,
            "persistence.sqlite._schema:_delete_meta",
            Args::new([
                cursor.clone(),
                world
                    .look_up("persistence.sqlite._schema:_MESSAGE_UID_BACKFILL_CURSOR")
                    .await?,
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_migrate_v22_session_model_usage`
fn migrate_v22_session_model_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let mut done_1 = block(async {
let legacy_pk = item(world, &world.call(&world.call(&cursor, "execute", Args::new([text("SELECT COUNT(*) FROM pragma_table_info('session_model_usage') WHERE name = 'task' AND pk > 0")])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?;
if world.is_true(&legacy_pk).await? {
return Ok(Flow::Return(Val::None));
}
call(world, "persistence.sqlite._schema:_rebuild_table", Args::new([cursor.clone(), text("session_model_usage"), text("session_model_usage_v21"), world.look_up("persistence.sqlite._schema:_SESSION_MODEL_USAGE_V22_DDL").await?, text("INSERT INTO session_model_usage (\n                                   session_id, model, billing_provider, billing_base_url,\n                                   billing_mode, task, api_call_count, input_tokens,\n                                   output_tokens, cache_read_tokens, cache_write_tokens,\n                                   reasoning_tokens, estimated_cost_usd, actual_cost_usd,\n                                   cost_status, cost_source, first_seen, last_seen\n                               )\n                               SELECT session_id, model, billing_provider, billing_base_url,\n                                      billing_mode, '', api_call_count, input_tokens,\n                                      output_tokens, cache_read_tokens, cache_write_tokens,\n                                      reasoning_tokens, estimated_cost_usd, actual_cost_usd,\n                                      cost_status, cost_source, first_seen, last_seen\n                               FROM session_model_usage_v21"), world.look_up("persistence.sqlite._schema:_SESSION_MODEL_USAGE_INDEX_SQL").await?])).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("persistence.sqlite._schema:logger").await?,
                            "debug",
                            Args::new([
                                text("v22 session_model_usage rebuild skipped: %s"),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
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

/// `persistence.sqlite._schema:_ensure_unique_title_index`
fn ensure_unique_title_index(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let mut done_1 = block(async {
            world
                .call(
                    &cursor,
                    "execute",
                    Args::new([world
                        .look_up("persistence.sqlite._schema:_TITLE_UNIQUE_INDEX_SQL")
                        .await?]),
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
                &world.look_up("sqlite3:IntegrityError").await?,
            )
            .await?
            {
                done_1 = block(async {
world.call(&cursor, "execute", Args::new([text("SAVEPOINT title_repair")])).await?;
let mut done_3 = block(async {
let rows = world.call(&world.call(&cursor, "execute", Args::new([text("SELECT rowid, title, title_source, started_at FROM sessions WHERE title IN (SELECT title FROM sessions WHERE title IS NOT NULL GROUP BY title HAVING COUNT(*) > 1)")])).await?, "fetchall", Args::default()).await?;
let groups = NewDict::default().done();
let mut each_4 = Each::of(world, &call(world, "builtins:sorted", Args::new([rows.clone()]).with("key", world.closure("persistence.sqlite._schema:_ensure_unique_title_index.<locals>.<lambda>", &[], ensure_unique_title_index_lambda, vec![Param { name: "r", kind: "", default: None }], &[])).with("reverse", Val::Bool(true))).await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
let row = thing_5;
world.call(&world.call(&groups, "setdefault", Args::new([item(world, &row, &Val::Int(1)).await?, list(vec![])])).await?, "append", Args::new([row.clone()])).await?;
}
let user_rank = item(world, &world.look_up("persistence.sqlite._schema:_TITLE_SOURCE_RANK").await?, &world.look_up("persistence.sqlite._schema:TITLE_SOURCE_USER").await?).await?;
let mut rowid = Val::None;
let mut _unused = Val::None;
let mut renamed = Val::None;
let mut _title_2 = Val::None;
let mut source = Val::None;
let mut _started = Val::None;
let mut each_6 = Each::of(world, &world.call(&groups, "items", Args::default()).await?).await?;
while let Some(thing_7) = each_6.next(world).await? {
let [part_8, part_9] = unpack(world, &thing_7).await?;
let title = part_8;
let group = part_9;
let users = list({ let mut all_10 = Vec::new();
let mut each_11 = Each::of(world, &call(world, "builtins:reversed", Args::new([group.clone()])).await?).await?;
while let Some(thing_12) = each_11.next(world).await? {
let r = thing_12;
if !(equal(world, &call(world, "persistence.sqlite._schema:_title_rank", Args::new([item(world, &r, &Val::Int(2)).await?])).await?, &user_rank).await?) { continue; }
all_10.push(r.clone());
}
all_10 });
let keep = if world.is_true(&users).await? { item(world, &users, &Val::Int(0)).await? } else { item(world, &group, &Val::Int(0)).await? };
let mut each_13 = Each::of(world, &item(world, &users, &slice(world, Val::Int(1), Val::None, Val::None).await?).await?).await?;
while let Some(thing_14) = each_13.next(world).await? {
let [part_15, part_16] = unpack_rest(world, &thing_14, 1).await?;
rowid = part_15;
_unused = part_16;
renamed = call(world, "persistence.sqlite._schema:next_title_in_lineage", Args::new([world.get(&cursor, "connection").await?, title.clone()])).await?;
world.call(&cursor, "execute", Args::new([text("UPDATE sessions SET title = ? WHERE rowid = ?"), Val::tuple([renamed.clone(), rowid.clone()])])).await?;
world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "warning", Args::new([text("Renamed duplicate user session title %r to %r"), title.clone(), renamed.clone()])).await?;
}
let mut each_17 = Each::of(world, &group).await?;
while let Some(thing_18) = each_17.next(world).await? {
let [part_19, part_20, part_21, part_22] = unpack(world, &thing_18).await?;
rowid = part_19;
_title_2 = part_20;
source = part_21;
_started = part_22;
if (!equal(world, &rowid, &item(world, &keep, &Val::Int(0)).await?).await?) && (!equal(world, &call(world, "persistence.sqlite._schema:_title_rank", Args::new([source.clone()])).await?, &user_rank).await?) {
world.call(&cursor, "execute", Args::new([text("UPDATE sessions SET title = NULL WHERE rowid = ?"), Val::tuple([rowid.clone()])])).await?;
world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "warning", Args::new([text("Cleared duplicate %s session title %r"), source.clone(), title.clone()])).await?;
}
}
}
world.call(&cursor, "execute", Args::new([world.look_up("persistence.sqlite._schema:_TITLE_UNIQUE_INDEX_SQL").await?])).await?;
world.call(&cursor, "execute", Args::new([text("RELEASE title_repair")])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_23) = &done_3 {
let error_23 = error_23.clone();
if takes(world, &error_23, &world.look_up("sqlite3:Error").await?).await? {
done_3 = block(async {
world.call(&cursor, "execute", Args::new([text("ROLLBACK TO title_repair")])).await?;
world.call(&cursor, "execute", Args::new([text("RELEASE title_repair")])).await?;
world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "exception", Args::new([text("Could not repair duplicate session titles; unique title index not created")]).with("exc_info", error_23.clone())).await?;
Ok(Flow::Next)
}).await;
}
}
done_3?;
Ok(Flow::Next)
}).await;
            } else if takes(
                world,
                &error_2,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_ensure_unique_title_index.<locals>.<lambda>`
fn ensure_unique_title_index_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let r = locals.take("r");
        Ok(Val::tuple([
            call(
                world,
                "persistence.sqlite._schema:_title_rank",
                Args::new([item(world, &r, &Val::Int(2)).await?]),
            )
            .await?,
            item(world, &r, &Val::Int(3)).await?,
            item(world, &r, &Val::Int(0)).await?,
        ]))
    })
}

/// `persistence.sqlite._schema:_init_fts`
fn init_fts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let cursor = locals.shared("cursor");
        let legacy_fts = Shared::of(
            call(
                world,
                "persistence.sqlite._schema:_db_has_legacy_inline_fts",
                Args::new([cursor.get()]),
            )
            .await?,
        );
        let orphan_repaired = call(
            world,
            "persistence.sqlite._schema:_drop_orphan_fts_shadow_tables",
            Args::new([
                cursor.get(),
                Val::tuple([text("messages_fts"), text("messages_fts_trigram")]),
            ]),
        )
        .await?;
        if !(world
            .is_true(&world.get(&holder.get(), "_fts_stale").await?)
            .await?)
        {
            call(
                world,
                "persistence.sqlite._schema:_migrate_misaligned_fts_source",
                Args::new([holder.get(), cursor.get()]).with("legacy", legacy_fts.get()),
            )
            .await?;
        }
        if world
            .is_true(&world.get(&holder.get(), "_fts_stale").await?)
            .await?
        {
            if !(world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite._schema:_recover_stale_fts",
                        Args::new([holder.get(), cursor.get()]).with("legacy", legacy_fts.get()),
                    )
                    .await?,
                )
                .await?)
            {
                let value_1 = Val::Bool(false);
                let new_2 = value_1.clone();
                world.set(&holder.get(), "_fts_enabled", new_2).await?;
                let new_3 = value_1.clone();
                world
                    .set(&holder.get(), "_trigram_available", new_3)
                    .await?;
            }
        } else {
            let [part_4, part_5] = unpack(
                world,
                &item(
                    world,
                    &world.look_up("persistence.sqlite._schema:_FTS_DDL").await?,
                    &legacy_fts.get(),
                )
                .await?,
            )
            .await?;
            let base_sql = Shared::of(part_4);
            let trigram_sql = Shared::of(part_5);
            let base_triggers_missing = {
                let first_6 = call(
                    world,
                    "persistence.sqlite._schema:_fts_triggers_missing",
                    Args::new([
                        cursor.get(),
                        world
                            .look_up("persistence.sqlite._schema:_FTS_BASE_TRIGGERS")
                            .await?,
                    ]),
                )
                .await?;
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    Val::Bool(contains(world, &orphan_repaired, &text("messages_fts")).await?)
                }
            };
            let trigram_triggers_missing = {
                let first_7 = call(
                    world,
                    "persistence.sqlite._schema:_fts_triggers_missing",
                    Args::new([
                        cursor.get(),
                        world
                            .look_up("persistence.sqlite._schema:_FTS_TRIGRAM_TRIGGERS")
                            .await?,
                    ]),
                )
                .await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    Val::Bool(
                        contains(world, &orphan_repaired, &text("messages_fts_trigram")).await?,
                    )
                }
            };
            let ensure_and_rebuild = world.closure(
                "persistence.sqlite._schema:_init_fts.<locals>.ensure_and_rebuild",
                &[],
                init_fts_ensure_and_rebuild,
                vec![],
                &[
                    ("base_sql", &base_sql),
                    ("cursor", &cursor),
                    ("holder", &holder),
                    ("legacy_fts", &legacy_fts),
                    ("trigram_sql", &trigram_sql),
                ],
            );
            if world.is_true(&base_triggers_missing).await? {
                call(
                    world,
                    "persistence.sqlite._schema:_run_admitted_startup_rebuild",
                    Args::new([holder.get(), cursor.get(), ensure_and_rebuild.clone()]),
                )
                .await?;
            } else {
                let new_8 = call(
                    world,
                    "persistence.sqlite._schema:_ensure_fts_schema",
                    Args::new([
                        holder.get(),
                        cursor.get(),
                        text("messages_fts"),
                        base_sql.get(),
                    ]),
                )
                .await?;
                world.set(&holder.get(), "_fts_enabled", new_8).await?;
                if world
                    .is_true(&world.get(&holder.get(), "_fts_enabled").await?)
                    .await?
                {
                    let trigram_enabled = Shared::of(
                        call(
                            world,
                            "persistence.sqlite._schema:_ensure_fts_schema",
                            Args::new([
                                holder.get(),
                                cursor.get(),
                                text("messages_fts_trigram"),
                                trigram_sql.get(),
                            ]),
                        )
                        .await?,
                    );
                    let new_9 = trigram_enabled.get();
                    world
                        .set(&holder.get(), "_trigram_available", new_9)
                        .await?;
                    if world.is_true(&trigram_enabled.get()).await?
                        && world.is_true(&trigram_triggers_missing).await?
                    {
                        call(
                            world,
                            "persistence.sqlite._schema:_run_admitted_startup_rebuild",
                            Args::new([
                                holder.get(),
                                cursor.get(),
                                world.closure(
                                    "persistence.sqlite._schema:_init_fts.<locals>.<lambda>",
                                    &[],
                                    init_fts_lambda,
                                    vec![],
                                    &[
                                        ("cursor", &cursor),
                                        ("legacy_fts", &legacy_fts),
                                        ("trigram_enabled", &trigram_enabled),
                                    ],
                                ),
                            ]),
                        )
                        .await?;
                    }
                }
            }
        }
        if world
            .is_true(&world.get(&holder.get(), "_fts_enabled").await?)
            .await?
        {
            call(
                world,
                "persistence.sqlite._schema:_migrate_broad_fts_update_triggers",
                Args::new([holder.get(), cursor.get()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_init_fts.<locals>.ensure_and_rebuild`
fn init_fts_ensure_and_rebuild(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_sql = locals.shared("base_sql");
        let cursor = locals.shared("cursor");
        let holder = locals.shared("holder");
        let legacy_fts = locals.shared("legacy_fts");
        let trigram_sql = locals.shared("trigram_sql");
        let new_1 = call(
            world,
            "persistence.sqlite._schema:_ensure_fts_schema",
            Args::new([
                holder.get(),
                cursor.get(),
                text("messages_fts"),
                base_sql.get(),
            ]),
        )
        .await?;
        world.set(&holder.get(), "_fts_enabled", new_1).await?;
        if !(world
            .is_true(&world.get(&holder.get(), "_fts_enabled").await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let new_2 = call(
            world,
            "persistence.sqlite._schema:_ensure_fts_schema",
            Args::new([
                holder.get(),
                cursor.get(),
                text("messages_fts_trigram"),
                trigram_sql.get(),
            ]),
        )
        .await?;
        world
            .set(&holder.get(), "_trigram_available", new_2)
            .await?;
        call(
            world,
            "persistence.sqlite._schema:_rebuild_fts_indexes",
            Args::new([cursor.get()])
                .with("legacy", legacy_fts.get())
                .with(
                    "include_trigram",
                    world.get(&holder.get(), "_trigram_available").await?,
                ),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_init_fts.<locals>.<lambda>`
fn init_fts_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.shared("cursor");
        let legacy_fts = locals.shared("legacy_fts");
        let trigram_enabled = locals.shared("trigram_enabled");
        Ok(call(
            world,
            "persistence.sqlite._schema:_rebuild_fts_indexes",
            Args::new([cursor.get()])
                .with("legacy", legacy_fts.get())
                .with("include_trigram", trigram_enabled.get()),
        )
        .await?)
    })
}

/// `persistence.sqlite._schema:_run_admitted_startup_rebuild`
fn run_admitted_startup_rebuild(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let cursor = locals.take("cursor");
        let rebuild_fn = locals.take("rebuild_fn");
        let scope_1 = call(
            world,
            "persistence.sqlite._schema:fts_rebuild_admission",
            Args::new([world.get(&holder, "db_path").await?]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let admitted = entered_3;
            if world.is_true(&admitted).await? {
                world.call(&rebuild_fn, "__call__", Args::default()).await?;
                return Ok(Flow::Return(Val::None));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "warning", Args::new([text("Deferred startup FTS rebuild: another process holds the rebuild authority for this state.db; detaching FTS sync until the stale-index recovery path rebuilds it.")])).await?;
        world
            .call(
                &cursor,
                "execute",
                Args::new([
                    world
                        .look_up("persistence.sqlite._schema:_STALE_KEY_UPSERT_SQL")
                        .await?,
                    Val::tuple([world
                        .look_up("persistence.sqlite._schema:FTS_STALE_KEY")
                        .await?]),
                ]),
            )
            .await?;
        call(
            world,
            "persistence.sqlite._schema:_drop_all_fts_triggers",
            Args::new([holder.clone(), cursor.clone()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite._schema:_mark_fts_detached",
            Args::new([holder.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_backfill_gateway_metadata_from_sessions_json`
fn backfill_gateway_metadata_from_sessions_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let cursor = locals.take("cursor");
        let sessions_file = op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &world.get(&holder, "db_path.parent").await?,
                &text("sessions"),
            )
            .await?,
            &text("sessions.json"),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(&sessions_file, "exists", Args::default())
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let mut data = Val::None;
        let scope_1 = call(
            world,
            "builtins:open",
            Args::new([sessions_file.clone(), text("r")]).with("encoding", text("utf-8")),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let f = entered_3;
            data = call(world, "json:load", Args::new([f.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if !(world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let mut each_4 =
            Each::of(world, &world.call(&data, "items", Args::default()).await?).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7] = unpack(world, &thing_5).await?;
            let key = part_6;
            let entry = part_7;
            if world
                .is_true(
                    &world
                        .call(
                            &call(world, "builtins:str", Args::new([key.clone()])).await?,
                            "startswith",
                            Args::new([text("_")]),
                        )
                        .await?,
                )
                .await?
                || !(world
                    .is_instance(&entry, &world.name("builtins:dict")?)
                    .await?)
            {
                continue;
            }
            let session_id = world
                .call(&entry, "get", Args::new([text("session_id")]))
                .await?;
            if !world.is_true(&session_id).await? {
                continue;
            }
            let origin = world
                .call(&entry, "get", Args::new([text("origin")]))
                .await?;
            let origin_dict = if world
                .is_instance(&origin, &world.name("builtins:dict")?)
                .await?
            {
                origin.clone()
            } else {
                Val::None
            };
            world.call(&cursor, "execute", Args::new([text("UPDATE sessions\n                   SET session_key = COALESCE(session_key, ?),\n                       chat_id = COALESCE(chat_id, ?),\n                       chat_type = COALESCE(chat_type, ?),\n                       thread_id = COALESCE(thread_id, ?),\n                       display_name = COALESCE(display_name, ?),\n                       origin_json = COALESCE(origin_json, ?),\n                       expiry_finalized = CASE\n                           WHEN COALESCE(expiry_finalized, 0) = 0 AND ? = 1 THEN 1\n                           ELSE expiry_finalized\n                       END\n                   WHERE id = ?"), Val::tuple([{ let first_8 = world.call(&entry, "get", Args::new([text("session_key")])).await?;
if world.is_true(&first_8).await? { first_8 } else { key.clone() } }, if !origin_dict.is_none() { world.call(&origin_dict, "get", Args::new([text("chat_id")])).await? } else { Val::None }, world.call(&entry, "get", Args::new([text("chat_type")])).await?, if !origin_dict.is_none() { world.call(&origin_dict, "get", Args::new([text("thread_id")])).await? } else { Val::None }, world.call(&entry, "get", Args::new([text("display_name")])).await?, if !origin_dict.is_none() { call(world, "json:dumps", Args::new([origin.clone()])).await? } else { Val::None }, if world.is_true(&world.call(&entry, "get", Args::new([text("expiry_finalized")])).await?).await? || world.is_true(&world.call(&entry, "get", Args::new([text("memory_flushed")])).await?).await? { Val::Int(1) } else { Val::Int(0) }, call(world, "builtins:str", Args::new([session_id.clone()])).await?])])).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_is_fts5_unavailable_error`
fn is_fts5_unavailable_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let err = world
            .call(
                &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                "lower",
                Args::default(),
            )
            .await?;
        Ok({
            let first_1 = Val::Bool(
                (contains(world, &err, &text("no such module")).await?)
                    && (contains(world, &err, &text("fts5")).await?),
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "persistence.sqlite._schema:_is_trigram_unavailable_error",
                    Args::new([exc.clone()]),
                )
                .await?
            }
        })
    })
}

/// `persistence.sqlite._schema:_is_trigram_unavailable_error`
fn is_trigram_unavailable_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        Ok(Val::Bool(
            contains(
                world,
                &world
                    .call(
                        &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &text("no such tokenizer: trigram"),
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite._schema:_db_has_legacy_inline_fts`
fn db_has_legacy_inline_fts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let row = world.call(&world.call(&cursor, "execute", Args::new([text("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'messages_fts'")])).await?, "fetchone", Args::default()).await?;
        Ok(Val::Bool(
            !row.is_none()
                && (!contains(
                    world,
                    &{
                        let first_1 = item(world, &row, &Val::Int(0)).await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    },
                    &text("tool_name"),
                )
                .await?),
        ))
    })
}

/// `persistence.sqlite._schema:_db_has_trigram_tool_calls_projection`
fn db_has_trigram_tool_calls_projection(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let row = world.call(&world.call(&cursor, "execute", Args::new([text("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'messages_fts_trigram'")])).await?, "fetchone", Args::default()).await?;
        Ok(Val::Bool(
            !row.is_none()
                && (contains(
                    world,
                    &world
                        .call(
                            &{
                                let first_1 = item(world, &row, &Val::Int(0)).await?;
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            },
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    &text("tool_calls"),
                )
                .await?),
        ))
    })
}

/// `persistence.sqlite._schema:_db_needs_fts_storage_upgrade`
fn db_needs_fts_storage_upgrade(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        call(
            world,
            "builtins:bool",
            Args::new([call(
                world,
                "persistence.sqlite._schema:fts_layout_drift",
                Args::new([cursor.clone()]),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite._schema:_warn_trigram_unavailable`
fn warn_trigram_unavailable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let exc = locals.take("exc");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        holder.clone(),
                        text("_trigram_unavailable_warned"),
                        Val::Bool(false),
                    ]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        world
            .set(&holder, "_trigram_unavailable_warned", Val::Bool(true))
            .await?;
        world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "info", Args::new([text("SQLite trigram tokenizer unavailable for %s (requires SQLite >= 3.34, this build is %s); CJK/substring search will fall back to LIKE: %s"), world.get(&holder, "db_path").await?, world.look_up("sqlite3:sqlite_version").await?, exc.clone()])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_warn_fts5_unavailable`
fn warn_fts5_unavailable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let exc = locals.take("exc");
        world.set(&holder, "_fts_enabled", Val::Bool(false)).await?;
        if world
            .is_true(&world.get(&holder, "_fts_unavailable_warned").await?)
            .await?
        {
            return Ok(Val::None);
        }
        world
            .set(&holder, "_fts_unavailable_warned", Val::Bool(true))
            .await?;
        world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "warning", Args::new([text("SQLite FTS5 unavailable for %s; full-text session search disabled. Run `hermes update` to rebuild the venv with a current Python (managed uv guarantees FTS5). (underlying error: %s)"), world.get(&holder, "db_path").await?, exc.clone()])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_drop_fts_triggers`
fn drop_fts_triggers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("persistence.sqlite._schema:_FTS_TRIGGERS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let trigger = thing_2;
            let mut done_3 = block(async {
                world
                    .call(
                        &cursor,
                        "execute",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("DROP TRIGGER IF EXISTS ");
                            shown_4 += &shown(world, &trigger, ' ', "").await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_3 {
                let error_5 = error_5.clone();
                if takes(
                    world,
                    &error_5,
                    &world.look_up("sqlite3:OperationalError").await?,
                )
                .await?
                {
                    done_3 = block(async { Ok(Flow::Next) }).await;
                }
            }
            done_3?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_ensure_fts_schema`
fn ensure_fts_schema(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let cursor = locals.take("cursor");
        let table_name = locals.take("table_name");
        let ddl = locals.take("ddl");
        let status = call(
            world,
            "persistence.sqlite._schema:_fts_table_probe",
            Args::new([holder.clone(), cursor.clone(), table_name.clone()]),
        )
        .await?;
        if status.is_none() {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            world
                .call(&cursor, "executescript", Args::new([ddl.clone()]))
                .await?;
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    if !(world
                        .is_true(
                            &call(
                                world,
                                "persistence.sqlite._schema:_is_fts5_unavailable_error",
                                Args::new([exc.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        return Err(error_2.clone());
                    }
                    if world
                        .is_true(
                            &call(
                                world,
                                "persistence.sqlite._schema:_is_trigram_unavailable_error",
                                Args::new([exc.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        call(
                            world,
                            "persistence.sqlite._schema:_warn_trigram_unavailable",
                            Args::new([holder.clone(), exc.clone()]),
                        )
                        .await?;
                    } else {
                        call(
                            world,
                            "persistence.sqlite._schema:_warn_fts5_unavailable",
                            Args::new([holder.clone(), exc.clone()]),
                        )
                        .await?;
                    }
                    return Ok(Flow::Return(Val::Bool(false)));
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

/// `persistence.sqlite._schema:_is_fts_write_corruption_error`
fn is_fts_write_corruption_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        call(
            world,
            "persistence.sqlite._schema:is_fts_scoped_corruption_error",
            Args::new([exc.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite._schema:_enter_fts_fail_open`
fn enter_fts_fail_open(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let exc = locals.take("exc");
        let mut deadline = locals.take("deadline");
        let mut patience_s = locals.take("patience_s");
        if !(world
            .is_true(&world.get(&holder, "_fts_enabled").await?)
            .await?)
            || !(world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite._schema:_is_fts_write_corruption_error",
                        Args::new([exc.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        if patience_s.is_none() {
            patience_s = world.get(&holder, "_WRITE_PATIENCE_S").await?;
        }
        if deadline.is_none() {
            deadline = op(
                world,
                Op::Add,
                &call(world, "time:monotonic", Args::default()).await?,
                &patience_s,
            )
            .await?;
        }
        let mut conn = Val::None;
        let mut detach_exc = Val::None;
        loop {
            world
                .call(
                    &holder,
                    "_raise_if_db_corrupt",
                    Args::default().with("storage", Val::Bool(true)),
                )
                .await?;
            let mut done_1 = block(async {
let scope_2 = world.get(&holder, "_lock").await?;
enter(world, &scope_2).await?;
let done_3 = block(async {
world.call(&holder, "_raise_if_db_replaced", Args::default()).await?;
conn = if !world.get(&holder, "_conn").await?.is_none() { world.get(&holder, "_conn").await? } else { world.call(&holder, "_reopen_after_close_locked", Args::default().with("context", text("write"))).await? };
world.call(&conn, "execute", Args::new([text("BEGIN IMMEDIATE")])).await?;
let mut done_4 = block(async {
world.call(&conn, "execute", Args::new([text("INSERT INTO state_meta (key, value) VALUES (?, '1') ON CONFLICT(key) DO UPDATE SET value = excluded.value"), Val::tuple([world.look_up("persistence.sqlite._schema:FTS_STALE_KEY").await?])])).await?;
call(world, "persistence.sqlite._schema:_drop_all_fts_triggers", Args::new([holder.clone(), world.call(&conn, "cursor", Args::default()).await?])).await?;
world.call(&conn, "commit", Args::default()).await?;
Ok(Flow::Next)
}).await;
if let Err(error_5) = &done_4 {
let error_5 = error_5.clone();
if takes(world, &error_5, &world.name("builtins:BaseException")?).await? {
done_4 = block(async {
world.call(&conn, "rollback", Args::default()).await?;
return Err(error_5.clone());
}).await;
}
}
done_4?;
Ok(Flow::Next)
}).await;
leave(world, &scope_2, done_3).await?;
return Ok(Flow::Break);
}).await;
            if let Err(error_6) = &done_1 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.look_up("sqlite3:Error").await?).await? {
                    detach_exc = Val::from(error_6.clone());
                    done_1 = block(async {
if world.is_instance(&detach_exc, &world.look_up("sqlite3:OperationalError").await?).await? && world.is_true(&call(world, "persistence.sqlite._schema:is_sqlite_lock_error", Args::new([detach_exc.clone()])).await?).await? && world.is_true(&world.call(&holder, "_sleep_before_write_retry", Args::new([deadline.clone(), patience_s.clone()])).await?).await? {
return Ok(Flow::Continue);
}
world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "error", Args::new([text("Could not detach corrupt FTS indexes; canonical write still cannot proceed: %s"), detach_exc.clone()])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}).await;
                }
            }
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
                Flow::Next => {}
            }
        }
        call(
            world,
            "persistence.sqlite._schema:_mark_fts_detached",
            Args::new([holder.clone()]),
        )
        .await?;
        world.call(&world.look_up("persistence.sqlite._schema:logger").await?, "error", Args::new([text("state.db FTS indexes remain corrupt (%s); disabled FTS sync and retrying the canonical write. Search temporarily uses LIKE until a later SessionDB open rebuilds the indexes."), exc.clone()])).await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite._schema:_has_fts_trash`
fn has_fts_trash(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        call(world, "builtins:bool", Args::new([world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name LIKE ? ESCAPE '\\' LIMIT 1"), Val::tuple([op(world, Op::Add, &world.call(&world.look_up("persistence.sqlite._schema:_FTS_TRASH_PREFIX").await?, "replace", Args::new([text("_"), text("\\_")])).await?, &text("%")).await?])])).await?, "fetchone", Args::default()).await?])).await
    })
}

/// `persistence.sqlite._schema:retired_cjk_index_present`
fn retired_cjk_index_present(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        Ok(Val::Bool(!world.call(&world.call(&cursor, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT 1 FROM sqlite_master WHERE name IN (");
shown_1 += &shown(world, &world.call(&text(","), "join", Args::new([list({ let mut all_2 = Vec::new();
let mut each_3 = Each::of(world, &world.look_up("persistence.sqlite._schema:_RETIRED_CJK_OBJECTS").await?).await?;
while let Some(thing_4) = each_3.next(world).await? {
let _unused = thing_4;
all_2.push(text("?"));
}
all_2 })])).await?, ' ', "").await?;
shown_1.push_str(") LIMIT 1");
Val::from(shown_1) }, world.look_up("persistence.sqlite._schema:_RETIRED_CJK_OBJECTS").await?])).await?, "fetchone", Args::default()).await?.is_none()))
    })
}

/// `persistence.sqlite._schema:drop_retired_cjk_index`
fn drop_retired_cjk_index(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite._schema:retired_cjk_index_present",
                    Args::new([cursor.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let owns_transaction = Val::Bool(
            !(world
                .is_true(&world.get(&cursor, "connection.in_transaction").await?)
                .await?),
        );
        if world.is_true(&owns_transaction).await? {
            world
                .call(&cursor, "execute", Args::new([text("BEGIN IMMEDIATE")]))
                .await?;
        }
        let mut done_1 = block(async {
            let removed = call(
                world,
                "persistence.sqlite._schema:_stage_retired_cjk_index",
                Args::new([cursor.clone()]),
            )
            .await?;
            if world.is_true(&owns_transaction).await? {
                world
                    .call(
                        &world.get(&cursor, "connection").await?,
                        "commit",
                        Args::default(),
                    )
                    .await?;
            }
            return Ok(Flow::Return(removed.clone()));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:BaseException")?).await? {
                done_1 = block(async {
                    if world.is_true(&owns_transaction).await? {
                        world
                            .call(
                                &world.get(&cursor, "connection").await?,
                                "rollback",
                                Args::default(),
                            )
                            .await?;
                    }
                    return Err(error_2.clone());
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

/// `persistence.sqlite._schema:_stage_retired_cjk_index`
fn stage_retired_cjk_index(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite._schema:retired_cjk_index_present",
                    Args::new([cursor.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("persistence.sqlite._schema:_RETIRED_CJK_TRIGGERS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let trigger = thing_2;
            world
                .call(
                    &cursor,
                    "execute",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("DROP TRIGGER IF EXISTS ");
                        shown_3 += &shown(world, &trigger, ' ', "").await?;
                        Val::from(shown_3)
                    }]),
                )
                .await?;
        }
        world
            .call(
                &cursor,
                "execute",
                Args::new([text("DROP VIEW IF EXISTS messages_fts_cjk_src")]),
            )
            .await?;
        world.call(&cursor, "execute", Args::new([text("DELETE FROM state_meta WHERE key IN ('fts_cjk_stale', 'fts_cjk_rebuild_high_water', 'fts_cjk_rebuild_progress')")])).await?;
        world
            .call(
                &cursor,
                "execute",
                Args::new([text("PRAGMA writable_schema=ON")]),
            )
            .await?;
        world
            .call(
                &cursor,
                "execute",
                Args::new([text(
                    "DELETE FROM sqlite_master WHERE type = 'table' AND name = 'messages_fts_cjk'",
                )]),
            )
            .await?;
        world
            .call(
                &cursor,
                "execute",
                Args::new([text("PRAGMA writable_schema=RESET")]),
            )
            .await?;
        world
            .call(
                &cursor,
                "execute",
                Args::new([text("PRAGMA legacy_alter_table=ON")]),
            )
            .await?;
        let done_4 = block(async {
let mut each_5 = Each::of(world, &world.look_up("persistence.sqlite._schema:_FTS5_SHADOW_SUFFIXES").await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let suffix = thing_6;
let shadow = { let mut shown_7 = String::new();
shown_7.push_str("messages_fts_cjk_");
shown_7 += &shown(world, &suffix, ' ', "").await?;
Val::from(shown_7) };
if world.is_true(&world.call(&world.call(&cursor, "execute", Args::new([text("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?"), Val::tuple([shadow.clone()])])).await?, "fetchone", Args::default()).await?).await? {
world.call(&cursor, "execute", Args::new([{ let mut shown_8 = String::new();
shown_8.push_str("ALTER TABLE ");
shown_8 += &shown(world, &shadow, ' ', "").await?;
shown_8.push_str(" RENAME TO ");
shown_8 += &shown(world, &world.look_up("persistence.sqlite._schema:_FTS_TRASH_PREFIX").await?, ' ', "").await?;
shown_8 += &shown(world, &shadow, ' ', "").await?;
Val::from(shown_8) }])).await?;
}
}
Ok(Flow::Next)
}).await;
        block(async {
            world
                .call(
                    &cursor,
                    "execute",
                    Args::new([text("PRAGMA legacy_alter_table=OFF")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        done_4?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite._schema:_try_incremental_merge_fts`
fn try_incremental_merge_fts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        if !(world
            .is_true(&world.get(&holder, "_fts_enabled").await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            call(
                world,
                "persistence.sqlite._schema:_merge_fts_incrementally",
                Args::new([holder.clone()]).with(
                    "max_pages",
                    world.get(&holder, "_FTS_MERGE_MAX_PAGES_PER_INDEX").await?,
                ),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("persistence.sqlite._schema:logger").await?,
                            "warning",
                            Args::new([
                                text("FTS incremental merge failed after commit: %s"),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:_fts_external_index_empty_with_messages`
fn fts_external_index_empty_with_messages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut done_1 = block(async {
            if !(world
                .is_true(
                    &item(
                        world,
                        &world
                            .call(
                                &world
                                    .call(
                                        &conn,
                                        "execute",
                                        Args::new([text("SELECT EXISTS(SELECT 1 FROM messages)")]),
                                    )
                                    .await?,
                                "fetchone",
                                Args::default(),
                            )
                            .await?,
                        &Val::Int(0),
                    )
                    .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            return Ok(Flow::Return(Val::Bool(
                !(world
                    .is_true(
                        &item(
                            world,
                            &world
                                .call(
                                    &world
                                        .call(
                                            &conn,
                                            "execute",
                                            Args::new([text(
                                                "SELECT EXISTS(SELECT 1 FROM messages_fts_docsize)",
                                            )]),
                                        )
                                        .await?,
                                    "fetchone",
                                    Args::default(),
                                )
                                .await?,
                            &Val::Int(0),
                        )
                        .await?,
                    )
                    .await?),
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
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

/// `persistence.sqlite._schema:_fts_table_exists`
fn fts_table_exists(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let name = locals.take("name");
        let conn = world.get(&holder, "_conn").await?;
        if conn.is_none() {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("SELECT 1 FROM ");
                        shown_2 += &shown(world, &name, ' ', "").await?;
                        shown_2.push_str(" LIMIT 0");
                        Val::from(shown_2)
                    }]),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &world.look_up("sqlite3:DatabaseError").await?,
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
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

/// `persistence.sqlite._schema:_present_fts_tables`
fn present_fts_tables(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .look_up("persistence.sqlite._schema:_FTS_TABLES")
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let tbl = thing_3;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite._schema:_fts_table_exists",
                            Args::new([holder.clone(), tbl.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_1.push(tbl.clone());
            }
            all_1
        }))
    })
}

/// `persistence.sqlite._schema:_merge_fts_incrementally`
fn merge_fts_incrementally(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let max_pages = locals.take("max_pages");
        let mut max_commands = locals.take("max_commands");
        call(
            world,
            "persistence.sqlite._schema:_positive_int",
            Args::new([text("max_pages"), max_pages.clone()]),
        )
        .await?;
        if max_commands.is_none() {
            max_commands = world.get(&holder, "_FTS_MERGE_COMMANDS_PER_PASS").await?;
        }
        call(
            world,
            "persistence.sqlite._schema:_positive_int",
            Args::new([text("max_commands"), max_commands.clone()]),
        )
        .await?;
        let mut executed = Val::Int(0);
        let scope_1 = world.get(&holder, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = world.get(&holder, "_conn").await?;
            if conn.is_none() {
                return Ok(Flow::Return(Val::Int(0)));
            }
            let mut _unused = Val::None;
            let mut before = Val::None;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite._schema:_present_fts_tables",
                    Args::new([holder.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let tbl = thing_4;
                if !(world
                    .is_true(&world.get(&holder, "_fts_usermerge_floor_applied").await?)
                    .await?)
                {
                    world
                        .call(
                            &conn,
                            "execute",
                            Args::new([{
                                let mut shown_5 = String::new();
                                shown_5.push_str("INSERT INTO ");
                                shown_5 += &shown(world, &tbl, ' ', "").await?;
                                shown_5.push_str("(");
                                shown_5 += &shown(world, &tbl, ' ', "").await?;
                                shown_5.push_str(", rank) VALUES('usermerge', 2)");
                                Val::from(shown_5)
                            }]),
                        )
                        .await?;
                }
                let mut each_6 = Each::of(
                    world,
                    &call(world, "builtins:range", Args::new([max_commands.clone()])).await?,
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    _unused = thing_7;
                    before = world.get(&conn, "total_changes").await?;
                    world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                {
                                    let mut shown_8 = String::new();
                                    shown_8.push_str("INSERT INTO ");
                                    shown_8 += &shown(world, &tbl, ' ', "").await?;
                                    shown_8.push_str("(");
                                    shown_8 += &shown(world, &tbl, ' ', "").await?;
                                    shown_8.push_str(", rank) VALUES('merge', ?)");
                                    Val::from(shown_8)
                                },
                                Val::tuple([max_pages.clone()]),
                            ]),
                        )
                        .await?;
                    executed = change(world, Op::Add, &executed, &Val::Int(1)).await?;
                    if ordered(
                        world,
                        &op(
                            world,
                            Op::Sub,
                            &world.get(&conn, "total_changes").await?,
                            &before,
                        )
                        .await?,
                        &Val::Int(2),
                        std::cmp::Ordering::is_lt,
                    )
                    .await?
                    {
                        break;
                    }
                }
            }
            world
                .set(&holder, "_fts_usermerge_floor_applied", Val::Bool(true))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(executed.clone())
    })
}

/// `persistence.sqlite._schema:_title_rank`
fn title_rank(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let rank = world
            .look_up("persistence.sqlite._schema:_TITLE_SOURCE_RANK")
            .await?;
        Ok(if source.is_none() {
            item(
                world,
                &rank,
                &world
                    .look_up("persistence.sqlite._schema:TITLE_SOURCE_USER")
                    .await?,
            )
            .await?
        } else {
            world
                .call(
                    &rank,
                    "get",
                    Args::new([
                        call(world, "builtins:str", Args::new([source.clone()])).await?,
                        Val::Int(0),
                    ]),
                )
                .await?
        })
    })
}

/// `persistence.sqlite._schema:_reap_inactive_orphan_desktop_holders`
fn reap_inactive_orphan_desktop_holders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let holders = locals.take("holders");
        let min_age_seconds = locals.take("min_age_seconds");
        let concrete_state_db_holder_pids = world
            .look_up("persistence.sqlite._state.dbfile:_concrete_state_db_holder_pids")
            .await?;
        let is_inactive_orphan_desktop_holder = world
            .look_up("persistence.sqlite._state.dbfile:_is_inactive_orphan_desktop_holder")
            .await?;
        if !(world
            .is_true(&call(world, "sys:platform.startswith", Args::new([text("linux")])).await?)
            .await?)
            || (world
                .look_up("persistence.sqlite._schema:psutil")
                .await?
                .is_none())
        {
            return Ok(list(vec![]));
        }
        let mut is_ephemeral_port_zero_backend = Val::None;
        let mut done_1 = block(async {
            is_ephemeral_port_zero_backend = world
                .look_up("persistence.sqlite._dashboard_procs:_is_ephemeral_port_zero_backend")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let now = call(world, "time:time", Args::default()).await?;
        let candidates = list(vec![]);
        let mut process = Val::None;
        let mut statuses = Val::None;
        let mut each_3 = Each::of(
            world,
            &world
                .call(
                    &concrete_state_db_holder_pids,
                    "__call__",
                    Args::new([world.get(&holder, "db_path").await?, holders.clone()]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let pid = thing_4;
            let mut done_5 = block(async {
                process = world
                    .call(
                        &world.look_up("persistence.sqlite._schema:psutil").await?,
                        "Process",
                        Args::new([pid.clone()]),
                    )
                    .await?;
                statuses = list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(
                        world,
                        &world
                            .call(
                                &process,
                                "net_connections",
                                Args::default().with("kind", text("inet")),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let conn = thing_8;
                        all_6.push(world.get(&conn, "status").await?);
                    }
                    all_6
                });
                if !(world
                    .is_true(
                        &world
                            .call(
                                &is_inactive_orphan_desktop_holder,
                                "__call__",
                                Args::default()
                                    .with(
                                        "ppid",
                                        world.call(&process, "ppid", Args::default()).await?,
                                    )
                                    .with(
                                        "age_seconds",
                                        op(
                                            world,
                                            Op::Sub,
                                            &now,
                                            &world
                                                .call(&process, "create_time", Args::default())
                                                .await?,
                                        )
                                        .await?,
                                    )
                                    .with("min_age_seconds", min_age_seconds.clone())
                                    .with(
                                        "ephemeral_backend",
                                        world
                                            .call(
                                                &is_ephemeral_port_zero_backend,
                                                "__call__",
                                                Args::new([world
                                                    .call(&process, "cmdline", Args::default())
                                                    .await?]),
                                            )
                                            .await?,
                                    )
                                    .with("connection_statuses", statuses.clone()),
                            )
                            .await?,
                    )
                    .await?)
                {
                    return Ok(Flow::Continue);
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_5 {
                let error_9 = error_9.clone();
                if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                    done_5 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            world
                .call(&candidates, "append", Args::new([process.clone()]))
                .await?;
        }
        let signalled = list(vec![]);
        let mut each_10 = Each::of(world, &candidates).await?;
        while let Some(thing_11) = each_10.next(world).await? {
            process = thing_11;
            let mut done_12 = block(async {
                world.call(&process, "terminate", Args::default()).await?;
                world
                    .call(
                        &signalled,
                        "append",
                        Args::new([world.get(&process, "pid").await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_13) = &done_12 {
                let error_13 = error_13.clone();
                if takes(
                    world,
                    &error_13,
                    &Val::tuple([
                        world
                            .get(
                                &world.look_up("persistence.sqlite._schema:psutil").await?,
                                "Error",
                            )
                            .await?,
                        world.name("builtins:OSError")?,
                    ]),
                )
                .await?
                {
                    done_12 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_12? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
        }
        if !world.is_true(&signalled).await? {
            return Ok(list(vec![]));
        }
        let mut alive = Val::None;
        let mut done_14 = block(async {
            let [part_15, part_16] = unpack(
                world,
                &world
                    .call(
                        &world.look_up("persistence.sqlite._schema:psutil").await?,
                        "wait_procs",
                        Args::new([candidates.clone()]).with("timeout", Val::Float(1.5)),
                    )
                    .await?,
            )
            .await?;
            let _gone = part_15;
            alive = part_16;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_17) = &done_14 {
            let error_17 = error_17.clone();
            if takes(world, &error_17, &world.name("builtins:Exception")?).await? {
                done_14 = block(async {
                    alive = list(vec![]);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_14?;
        let mut each_18 = Each::of(world, &alive).await?;
        while let Some(thing_19) = each_18.next(world).await? {
            process = thing_19;
            let mut done_20 = block(async {
                world.call(&process, "kill", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_21) = &done_20 {
                let error_21 = error_21.clone();
                if takes(
                    world,
                    &error_21,
                    &Val::tuple([
                        world
                            .get(
                                &world.look_up("persistence.sqlite._schema:psutil").await?,
                                "Error",
                            )
                            .await?,
                        world.name("builtins:OSError")?,
                    ]),
                )
                .await?
                {
                    done_20 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_20? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
        }
        if world.is_true(&alive).await? {
            let mut done_22 = block(async {
                world
                    .call(
                        &world.look_up("persistence.sqlite._schema:psutil").await?,
                        "wait_procs",
                        Args::new([alive.clone()]).with("timeout", Val::Float(1.5)),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_23) = &done_22 {
                let error_23 = error_23.clone();
                if takes(world, &error_23, &world.name("builtins:Exception")?).await? {
                    done_22 = block(async { Ok(Flow::Next) }).await;
                }
            }
            done_22?;
        }
        Ok(signalled.clone())
    })
}

/// `persistence.sqlite._schema:apply_declared_schema`
fn apply_declared_schema(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let home = locals.take("home");
        call(
            world,
            "persistence.sqlite._schema:_reconcile_columns",
            Args::new([cursor.clone(), home.clone()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite._schema:_execute_ddl_script_transactional",
            Args::new([
                cursor.clone(),
                world
                    .look_up("persistence.sqlite._schema:SCHEMA_SQL")
                    .await?,
            ]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite._schema:_reconcile_columns",
            Args::new([cursor.clone(), home.clone()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite._schema:create_state_meta_value_indexes",
            Args::new([cursor.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema:reconcile_state_schema`
fn reconcile_state_schema(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let home = locals.take("home");
        call(
            world,
            "persistence.sqlite._schema:apply_declared_schema",
            Args::new([
                world.call(&conn, "cursor", Args::default()).await?,
                home.clone(),
            ]),
        )
        .await?;
        if world
            .is_true(&world.get(&conn, "in_transaction").await?)
            .await?
        {
            world.call(&conn, "commit", Args::default()).await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("persistence.sqlite._schema:_meta_row", meta_row),
    code!("persistence.sqlite._schema:_delete_meta", delete_meta),
    code!("persistence.sqlite._schema:_positive_int", positive_int),
    code!(
        "persistence.sqlite._schema:next_title_in_lineage",
        next_title_in_lineage
    ),
    code!("persistence.sqlite._schema:_holder_cmdline", holder_cmdline),
    code!(
        "persistence.sqlite._schema:_legacy_inline_reinsert_sql",
        legacy_inline_reinsert_sql
    ),
    code!("persistence.sqlite._schema:_q", q),
    code!(
        "persistence.sqlite._schema:schema_read_probe_statements",
        schema_read_probe_statements
    ),
    code!(
        "persistence.sqlite._schema:declared_schema_drift",
        declared_schema_drift
    ),
    code!(
        "persistence.sqlite._schema:_dedupe_legacy_system_prompts",
        dedupe_legacy_system_prompts
    ),
    code!(
        "persistence.sqlite._schema:_sqlite_supports_fts5",
        sqlite_supports_fts5
    ),
    code!(
        "persistence.sqlite._schema:_drop_all_fts_triggers",
        drop_all_fts_triggers
    ),
    code!(
        "persistence.sqlite._schema:_fts_triggers_missing",
        fts_triggers_missing
    ),
    code!(
        "persistence.sqlite._schema:_fts_update_trigger_needs_narrowing",
        fts_update_trigger_needs_narrowing
    ),
    code!(
        "persistence.sqlite._schema:_migrate_broad_fts_update_triggers",
        migrate_broad_fts_update_triggers
    ),
    code!(
        "persistence.sqlite._schema:_fts_index_is_misaligned_source",
        fts_index_is_misaligned_source
    ),
    code!(
        "persistence.sqlite._schema:_mark_fts_detached",
        mark_fts_detached
    ),
    code!(
        "persistence.sqlite._schema:_execute_ddl_skipping_settled_triggers",
        execute_ddl_skipping_settled_triggers
    ),
    code!(
        "persistence.sqlite._schema:_execute_ddl_script_transactional",
        execute_ddl_script_transactional
    ),
    code!(
        "persistence.sqlite._schema:_migrate_misaligned_fts_source",
        migrate_misaligned_fts_source
    ),
    code!(
        "persistence.sqlite._schema:_migrate_misaligned_fts_source.<locals>.needs_align",
        migrate_misaligned_fts_source_needs_align
    ),
    code!(
        "persistence.sqlite._schema:_migrate_misaligned_fts_source.<locals>.populated",
        migrate_misaligned_fts_source_populated
    ),
    code!(
        "persistence.sqlite._schema:_migrate_misaligned_fts_source.<locals>.align_locked",
        migrate_misaligned_fts_source_align_locked
    ),
    code!(
        "persistence.sqlite._schema:_migrate_misaligned_fts_source.<locals>._align",
        migrate_misaligned_fts_source_align
    ),
    code!(
        "persistence.sqlite._schema:_migrate_misaligned_fts_source.<locals>.align_admitted",
        migrate_misaligned_fts_source_align_admitted
    ),
    code!(
        "persistence.sqlite._schema:_sqlite_table_exists",
        sqlite_table_exists
    ),
    code!(
        "persistence.sqlite._schema:_migrate_trigram_cron_exclusion",
        migrate_trigram_cron_exclusion
    ),
    code!(
        "persistence.sqlite._schema:_migrate_trigram_cron_exclusion.<locals>.<lambda>",
        migrate_trigram_cron_exclusion_lambda
    ),
    code!(
        "persistence.sqlite._schema:_rebuild_fts_indexes",
        rebuild_fts_indexes
    ),
    code!(
        "persistence.sqlite._schema:_fts_table_probe",
        fts_table_probe
    ),
    code!(
        "persistence.sqlite._schema:_defer_stale_fts_for_holders",
        defer_stale_fts_for_holders
    ),
    code!(
        "persistence.sqlite._schema:_recover_stale_fts",
        recover_stale_fts
    ),
    code!(
        "persistence.sqlite._schema:retry_deferred_fts_recovery",
        retry_deferred_fts_recovery
    ),
    code!(
        "persistence.sqlite._schema:_recover_stale_fts_locked",
        recover_stale_fts_locked
    ),
    code!(
        "persistence.sqlite._schema:_trigram_tokenizer_available",
        trigram_tokenizer_available
    ),
    code!(
        "persistence.sqlite._schema:_parse_schema_columns",
        parse_schema_columns
    ),
    code!(
        "persistence.sqlite._schema:_reconcile_columns",
        reconcile_columns
    ),
    code!(
        "persistence.sqlite._schema:_live_pk_columns",
        live_pk_columns
    ),
    code!(
        "persistence.sqlite._schema:_live_pk_columns.<locals>.<lambda>",
        live_pk_columns_lambda
    ),
    code!("persistence.sqlite._schema:_rebuild_table", rebuild_table),
    code!(
        "persistence.sqlite._schema:_rebuild_table_statements",
        rebuild_table_statements
    ),
    code!(
        "persistence.sqlite._schema:_heal_gateway_routing_pk",
        heal_gateway_routing_pk
    ),
    code!(
        "persistence.sqlite._schema:_heal_session_model_usage_pk",
        heal_session_model_usage_pk
    ),
    code!(
        "persistence.sqlite._schema:_heal_reset_rows_carrying_a_delegate_marker",
        heal_reset_rows_carrying_a_delegate_marker
    ),
    code!(
        "persistence.sqlite._schema:_index_healed_rows_for_trigram",
        index_healed_rows_for_trigram
    ),
    code!("persistence.sqlite._schema:_init_schema", init_schema),
    code!(
        "persistence.sqlite._schema:_stamp_settled_fts_layout",
        stamp_settled_fts_layout
    ),
    code!(
        "persistence.sqlite._schema:_best_effort_backfill",
        best_effort_backfill
    ),
    code!(
        "persistence.sqlite._schema:_run_data_migrations",
        run_data_migrations
    ),
    code!(
        "persistence.sqlite._schema:_advance_message_uid_backfill",
        advance_message_uid_backfill
    ),
    code!(
        "persistence.sqlite._schema:_migrate_v22_session_model_usage",
        migrate_v22_session_model_usage
    ),
    code!(
        "persistence.sqlite._schema:_ensure_unique_title_index",
        ensure_unique_title_index
    ),
    code!(
        "persistence.sqlite._schema:_ensure_unique_title_index.<locals>.<lambda>",
        ensure_unique_title_index_lambda
    ),
    code!("persistence.sqlite._schema:_init_fts", init_fts),
    code!(
        "persistence.sqlite._schema:_init_fts.<locals>.ensure_and_rebuild",
        init_fts_ensure_and_rebuild
    ),
    code!(
        "persistence.sqlite._schema:_init_fts.<locals>.<lambda>",
        init_fts_lambda
    ),
    code!(
        "persistence.sqlite._schema:_run_admitted_startup_rebuild",
        run_admitted_startup_rebuild
    ),
    code!(
        "persistence.sqlite._schema:_backfill_gateway_metadata_from_sessions_json",
        backfill_gateway_metadata_from_sessions_json
    ),
    code!(
        "persistence.sqlite._schema:_is_fts5_unavailable_error",
        is_fts5_unavailable_error
    ),
    code!(
        "persistence.sqlite._schema:_is_trigram_unavailable_error",
        is_trigram_unavailable_error
    ),
    code!(
        "persistence.sqlite._schema:_db_has_legacy_inline_fts",
        db_has_legacy_inline_fts
    ),
    code!(
        "persistence.sqlite._schema:_db_has_trigram_tool_calls_projection",
        db_has_trigram_tool_calls_projection
    ),
    code!(
        "persistence.sqlite._schema:_db_needs_fts_storage_upgrade",
        db_needs_fts_storage_upgrade
    ),
    code!(
        "persistence.sqlite._schema:_warn_trigram_unavailable",
        warn_trigram_unavailable
    ),
    code!(
        "persistence.sqlite._schema:_warn_fts5_unavailable",
        warn_fts5_unavailable
    ),
    code!(
        "persistence.sqlite._schema:_drop_fts_triggers",
        drop_fts_triggers
    ),
    code!(
        "persistence.sqlite._schema:_ensure_fts_schema",
        ensure_fts_schema
    ),
    code!(
        "persistence.sqlite._schema:_is_fts_write_corruption_error",
        is_fts_write_corruption_error
    ),
    code!(
        "persistence.sqlite._schema:_enter_fts_fail_open",
        enter_fts_fail_open
    ),
    code!("persistence.sqlite._schema:_has_fts_trash", has_fts_trash),
    code!(
        "persistence.sqlite._schema:retired_cjk_index_present",
        retired_cjk_index_present
    ),
    code!(
        "persistence.sqlite._schema:drop_retired_cjk_index",
        drop_retired_cjk_index
    ),
    code!(
        "persistence.sqlite._schema:_stage_retired_cjk_index",
        stage_retired_cjk_index
    ),
    code!(
        "persistence.sqlite._schema:_try_incremental_merge_fts",
        try_incremental_merge_fts
    ),
    code!(
        "persistence.sqlite._schema:_fts_external_index_empty_with_messages",
        fts_external_index_empty_with_messages
    ),
    code!(
        "persistence.sqlite._schema:_fts_table_exists",
        fts_table_exists
    ),
    code!(
        "persistence.sqlite._schema:_present_fts_tables",
        present_fts_tables
    ),
    code!(
        "persistence.sqlite._schema:_merge_fts_incrementally",
        merge_fts_incrementally
    ),
    code!("persistence.sqlite._schema:_title_rank", title_rank),
    code!(
        "persistence.sqlite._schema:_reap_inactive_orphan_desktop_holders",
        reap_inactive_orphan_desktop_holders
    ),
    code!(
        "persistence.sqlite._schema:apply_declared_schema",
        apply_declared_schema
    ),
    code!(
        "persistence.sqlite._schema:reconcile_state_schema",
        reconcile_state_schema
    ),
];
