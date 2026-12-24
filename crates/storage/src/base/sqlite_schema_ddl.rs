//! `persistence.sqlite._schema_ddl` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite._schema_ddl:_sql_literal`
fn sql_literal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &text("'"),
                &world
                    .call(&text_, "replace", Args::new([text("'"), text("''")]))
                    .await?,
            )
            .await?,
            &text("'"),
        )
        .await
    })
}

/// `persistence.sqlite._schema_ddl:_sql_json_extract`
fn sql_json_extract(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let expression = locals.take("expression");
        let path = locals.take("path");
        let safe_json = {
            let mut shown_1 = String::new();
            shown_1.push_str("(CASE WHEN json_valid(");
            shown_1 += &shown(world, &expression, ' ', "").await?;
            shown_1.push_str(") THEN ");
            shown_1 += &shown(world, &expression, ' ', "").await?;
            shown_1.push_str(" ELSE json_object() END)");
            Val::from(shown_1)
        };
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("json_extract(");
            shown_2 += &shown(world, &safe_json, ' ', "").await?;
            shown_2.push_str(", ");
            shown_2 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite._schema_ddl:_sql_literal",
                    Args::new([path.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str(")");
            Val::from(shown_2)
        })
    })
}

/// `persistence.sqlite._schema_ddl:_non_continuation_child_sql`
fn non_continuation_child_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let child = locals.take("child");
        let parent = locals.take("parent");
        op(
            world,
            Op::Add,
            &world
                .call(
                    &text(""),
                    "join",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(
                            world,
                            &Val::tuple([
                                text("_branched_from"),
                                text("_delegate_from"),
                                text("_reset_from"),
                            ]),
                        )
                        .await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let marker = thing_3;
                            all_1.push({
                                let mut shown_4 = String::new();
                                shown_4.push_str("  AND COALESCE(");
                                shown_4 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "persistence.sqlite._schema_ddl:_sql_json_extract",
                                        Args::new([
                                            {
                                                let mut shown_5 = String::new();
                                                shown_5 += &shown(world, &child, ' ', "").await?;
                                                shown_5.push_str("model_config");
                                                Val::from(shown_5)
                                            },
                                            {
                                                let mut shown_6 = String::new();
                                                shown_6.push_str("$.");
                                                shown_6 += &shown(world, &marker, ' ', "").await?;
                                                Val::from(shown_6)
                                            },
                                        ]),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_4.push_str(", '') != ");
                                shown_4 += &shown(world, &parent, ' ', "").await?;
                                shown_4.push_str("\n");
                                Val::from(shown_4)
                            });
                        }
                        all_1
                    })]),
                )
                .await?,
            &{
                let mut shown_7 = String::new();
                shown_7.push_str("  AND COALESCE(");
                shown_7 += &shown(world, &child, ' ', "").await?;
                shown_7.push_str("source, '') != 'tool'\n");
                Val::from(shown_7)
            },
        )
        .await
    })
}

/// `persistence.sqlite._schema_ddl:_legacy_reset_child_sql`
fn legacy_reset_child_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let alias = locals.take("alias");
        let reasons_sql = locals.take("reasons_sql");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("EXISTS (SELECT 1 FROM sessions p            WHERE p.id = ");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".parent_session_id            AND p.end_reason IN (");
            shown_1 += &shown(world, &reasons_sql, ' ', "").await?;
            shown_1.push_str(")            AND ");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".session_key IS NOT NULL            AND ");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".session_key != ''            AND ");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".session_key = p.session_key)");
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite._schema_ddl:_ephemeral_child_sql`
fn ephemeral_child_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let alias = locals.take("alias");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("(");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".parent_session_id IS NOT NULL AND NOT (");
            shown_1 += &shown(
                world,
                &world
                    .call(
                        &world
                            .look_up("persistence.sqlite._schema_ddl:_BRANCH_CHILD_SQL")
                            .await?,
                        "format",
                        Args::default().with("a", alias.clone()),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(") AND NOT (");
            shown_1 += &shown(
                world,
                &world
                    .call(
                        &world
                            .look_up("persistence.sqlite._schema_ddl:_COMPRESSION_CHILD_SQL")
                            .await?,
                        "format",
                        Args::default().with("a", alias.clone()),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(") AND NOT (");
            shown_1 += &shown(
                world,
                &world
                    .call(
                        &world
                            .look_up("persistence.sqlite._schema_ddl:_RESET_CHILD_SQL")
                            .await?,
                        "format",
                        Args::default().with("a", alias.clone()),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("))");
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite._schema_ddl:_first_segments_not_marked_with_their_parent`
fn first_segments_not_marked_with_their_parent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.shared("cursor");
        let [part_8, part_9, part_10] = unpack(
            world,
            &world
                .iterator(&list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &Val::tuple([
                            Val::tuple([text("s"), text("_delegate_from")]),
                            Val::tuple([text("s"), text("_subagent_id")]),
                            Val::tuple([text("p"), text("_subagent_id")]),
                        ]),
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let [part_4, part_5] = unpack(world, &thing_3).await?;
                        let row = part_4;
                        let key = part_5;
                        all_1.push(
                            call(
                                world,
                                "persistence.sqlite._schema_ddl:_sql_json_extract",
                                Args::new([
                                    {
                                        let mut shown_6 = String::new();
                                        shown_6 += &shown(world, &row, ' ', "").await?;
                                        shown_6.push_str(".model_config");
                                        Val::from(shown_6)
                                    },
                                    {
                                        let mut shown_7 = String::new();
                                        shown_7.push_str("$.");
                                        shown_7 += &shown(world, &key, ' ', "").await?;
                                        Val::from(shown_7)
                                    },
                                ]),
                            )
                            .await?,
                        );
                    }
                    all_1
                }))
                .await?,
        )
        .await?;
        let marker = part_8;
        let own = part_9;
        let parent_own = part_10;
        let rows = world.call(&world.call(&cursor.get(), "execute", Args::new([{ let mut shown_11 = String::new();
shown_11.push_str("SELECT s.id, s.parent_session_id, ");
shown_11 += &shown(world, &marker, ' ', "").await?;
shown_11.push_str(", ");
shown_11 += &shown(world, &own, ' ', "").await?;
shown_11.push_str(", ");
shown_11 += &shown(world, &parent_own, ' ', "").await?;
shown_11.push_str(" FROM sessions s LEFT JOIN sessions p ON p.id = s.parent_session_id WHERE s.parent_session_id IS NOT NULL AND COALESCE(");
shown_11 += &shown(world, &marker, ' ', "").await?;
shown_11.push_str(", '') NOT IN ('', s.parent_session_id)");
Val::from(shown_11) }])).await?, "fetchall", Args::default()).await?;
        let first_segment = world.closure("persistence.sqlite._schema_ddl:_first_segments_not_marked_with_their_parent.<locals>.first_segment", &[], first_segments_not_marked_with_their_parent_first_segment, vec![Param { name: "parent_id", kind: "", default: None }, Param { name: "named", kind: "", default: None }, Param { name: "subagent", kind: "", default: None }, Param { name: "parent_subagent", kind: "", default: None }], &[("cursor", &cursor)]);
        Ok(list({
            let mut all_12 = Vec::new();
            let mut each_13 = Each::of(world, &rows).await?;
            while let Some(thing_14) = each_13.next(world).await? {
                let row = thing_14;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &first_segment,
                                "__call__",
                                Args::default()
                                    .all(
                                        &item(
                                            world,
                                            &row,
                                            &slice(world, Val::Int(1), Val::None, Val::None)
                                                .await?,
                                        )
                                        .await?,
                                        world,
                                    )
                                    .await?,
                            )
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_12.push(Val::tuple([
                    item(world, &row, &Val::Int(0)).await?,
                    item(world, &row, &Val::Int(1)).await?,
                ]));
            }
            all_12
        }))
    })
}

/// `persistence.sqlite._schema_ddl:_first_segments_not_marked_with_their_parent.<locals>.first_segment`
fn first_segments_not_marked_with_their_parent_first_segment(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parent_id = locals.take("parent_id");
        let named = locals.take("named");
        let subagent = locals.take("subagent");
        let parent_subagent = locals.take("parent_subagent");
        let cursor = locals.shared("cursor");
        if (!equal(world, &subagent, &parent_subagent).await?) && {
            let mut found_1 = true;
            let mut each_3 = Each::of(
                world,
                &Val::tuple([subagent.clone(), parent_subagent.clone()]),
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let i = thing_4;
                if !(world.is_instance(&i, &world.name("builtins:str")?).await?
                    && world.is_true(&i).await?)
                {
                    found_1 = false;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(
            !world
                .call(
                    &world
                        .call(
                            &cursor.get(),
                            "execute",
                            Args::new([
                                world
                                    .look_up("persistence.sqlite._schema_ddl:_SEGMENT_OF_SQL")
                                    .await?,
                                Val::tuple([named.clone(), parent_id.clone()]),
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

/// `persistence.sqlite._schema_ddl:_fts_indexed_content_sql`
fn fts_indexed_content_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let alias = locals.take("alias");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("CASE WHEN ");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".role = 'tool'\n         THEN substr(COALESCE(");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".content, ''), 1, ");
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite._schema_ddl:FTS_TOOL_CONTENT_PREFIX_CHARS")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(")\n         ELSE ");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".content END");
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite._schema_ddl:local_policy_target_expr`
fn local_policy_target_expr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value_col = locals.take("value_col");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("(CASE WHEN json_valid(");
            shown_1 += &shown(world, &value_col, ' ', "").await?;
            shown_1.push_str(") THEN json_extract(");
            shown_1 += &shown(world, &value_col, ' ', "").await?;
            shown_1.push_str(", '$.entry.session_id') END)");
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite._schema_ddl:create_state_meta_value_indexes`
fn create_state_meta_value_indexes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                world
                    .look_up("persistence.sqlite._schema_ddl:LOCAL_LINEAGE_INDEX_SQL")
                    .await?,
                world
                    .look_up("persistence.sqlite._schema_ddl:LOCAL_POLICY_TARGET_INDEX_SQL")
                    .await?,
                world
                    .look_up("persistence.sqlite._schema_ddl:LOCAL_RECEIPT_TARGET_INDEX_SQL")
                    .await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let sql = thing_2;
            world
                .call(&cursor, "execute", Args::new([sql.clone()]))
                .await?;
        }
        let create_uid_index_if_empty = world
            .look_up(
                "persistence.sqlite.conversation._store.uid_projection:create_uid_index_if_empty",
            )
            .await?;
        world
            .call(
                &create_uid_index_if_empty,
                "__call__",
                Args::new([cursor.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._schema_ddl:_list_revision_bump`
fn list_revision_bump(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("    INSERT INTO state_meta(key, value) VALUES ('");
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite._schema_ddl:SESSIONS_LIST_REVISION_KEY")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("', 1)\n    ON CONFLICT(key) DO UPDATE SET value = CAST(value AS INTEGER) + 1;\n    INSERT OR REPLACE INTO ");
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite._schema_ddl:SESSION_CHANGE_JOURNAL")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("(revision, session_id) VALUES (");
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite._schema_ddl:_LIST_REVISION_NOW")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(", ");
            shown_1 += &shown(world, &row, ' ', "").await?;
            shown_1.push_str(".id);\n    DELETE FROM ");
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite._schema_ddl:SESSION_CHANGE_JOURNAL")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("\n    WHERE revision <= ");
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite._schema_ddl:_LIST_REVISION_NOW")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" - ");
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite._schema_ddl:SESSION_CHANGE_JOURNAL_ROWS")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" OR revision > ");
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite._schema_ddl:_LIST_REVISION_NOW")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(";\n");
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite._schema_ddl:fts_trigram_session_sql`
fn fts_trigram_session_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let alias = locals.take("alias");
        let q = if world.is_true(&alias).await? {
            {
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &alias, ' ', "").await?;
                shown_1.push_str(".");
                Val::from(shown_1)
            }
        } else {
            text("")
        };
        op(world, Op::Add, &op(world, Op::Add, &{ let mut shown_2 = String::new();
shown_2 += &shown(world, &q, ' ', "").await?;
shown_2.push_str("source NOT IN (");
Val::from(shown_2) }, &world.call(&text(", "), "join", Args::new([list({ let mut all_3 = Vec::new();
let mut each_4 = Each::of(world, &world.look_up("persistence.sqlite._schema_ddl:FTS_TRIGRAM_EXCLUDED_SOURCES").await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
let src = thing_5;
all_3.push({ let mut shown_6 = String::new();
shown_6.push_str("'");
shown_6 += &shown(world, &src, ' ', "").await?;
shown_6.push_str("'");
Val::from(shown_6) });
}
all_3 })])).await?).await?, &{ let mut shown_7 = String::new();
shown_7.push_str(") AND ");
shown_7 += &shown(world, &call(world, "persistence.sqlite._schema_ddl:_sql_json_extract", Args::new([op(world, Op::Add, &q, &text("model_config")).await?, text("$._delegate_from")])).await?, ' ', "").await?;
shown_7.push_str(" IS NULL");
Val::from(shown_7) }).await
    })
}

/// `persistence.sqlite._schema_ddl:_stored_form`
fn stored_form(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sql = locals.take("sql");
        let collapsed = call(
            world,
            "re:sub",
            Args::new([
                text("\\s*([(),])\\s*"),
                text("\\1"),
                world
                    .call(
                        &text(" "),
                        "join",
                        Args::new([world
                            .call(
                                &{
                                    let first_1 = sql.clone();
                                    if world.is_true(&first_1).await? {
                                        first_1
                                    } else {
                                        text("")
                                    }
                                },
                                "split",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?,
            ]),
        )
        .await?;
        call(
            world,
            "re:sub",
            Args::new([
                text("^CREATE (VIRTUAL TABLE|VIEW) \"([^\"]+)\""),
                text("CREATE \\1 \\2"),
                collapsed.clone(),
            ]),
        )
        .await
    })
}

/// `persistence.sqlite._schema_ddl:_expected_stored_sql`
fn expected_stored_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ddl = locals.take("ddl");
        let kind = locals.take("kind");
        let name = locals.take("name");
        let start = world
            .call(
                &ddl,
                "index",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("CREATE ");
                    shown_1 += &shown(world, &kind, ' ', "").await?;
                    shown_1.push_str(" IF NOT EXISTS ");
                    shown_1 += &shown(world, &name, ' ', "").await?;
                    shown_1.push_str(" ");
                    Val::from(shown_1)
                }]),
            )
            .await?;
        let end = world
            .call(&ddl, "index", Args::new([text(";"), start.clone()]))
            .await?;
        call(
            world,
            "persistence.sqlite._schema_ddl:_stored_form",
            Args::new([world
                .call(
                    &item(
                        world,
                        &ddl,
                        &slice(world, start.clone(), end.clone(), Val::None).await?,
                    )
                    .await?,
                    "replace",
                    Args::new([text(" IF NOT EXISTS"), text(""), Val::Int(1)]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite._schema_ddl:_expected_vtable_sql`
fn expected_vtable_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ddl = locals.take("ddl");
        let table = locals.take("table");
        call(
            world,
            "persistence.sqlite._schema_ddl:_expected_stored_sql",
            Args::new([ddl.clone(), text("VIRTUAL TABLE"), table.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite._schema_ddl:_stored_vtables`
fn stored_vtables(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let rows = world.call(&world.call(&cursor, "execute", Args::new([text("SELECT name, sql FROM sqlite_master WHERE type = 'table' AND name IN (?, ?)"), world.look_up("persistence.sqlite._schema_ddl:_FTS_DDL_TABLES").await?])).await?, "fetchall", Args::default()).await?;
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &rows).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let name = part_4;
                let sql = part_5;
                new_1.put(
                    name.clone(),
                    call(
                        world,
                        "persistence.sqlite._schema_ddl:_stored_form",
                        Args::new([sql.clone()]),
                    )
                    .await?,
                );
            }
            new_1.done()
        })
    })
}

/// `persistence.sqlite._schema_ddl:_is_older_layout`
fn is_older_layout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let table = locals.take("table");
        let stored = locals.take("stored");
        if contains(
            world,
            &item(
                world,
                &item(
                    world,
                    &world
                        .look_up("persistence.sqlite._schema_ddl:FTS_VTABLE_LAYOUTS")
                        .await?,
                    &table,
                )
                .await?,
                &slice(world, Val::None, Val::Int(-1), Val::None).await?,
            )
            .await?,
            &stored,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        if equal(world, &table, &text("messages_fts")).await? {
            return Ok(Val::Bool(
                !contains(world, &stored, &text("tool_name")).await?,
            ));
        }
        Ok(Val::Bool(
            contains(
                world,
                &world.call(&stored, "lower", Args::default()).await?,
                &text("tool_calls"),
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite._schema_ddl:base_index_recognised`
fn base_index_recognised(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        Ok(Val::Bool(
            contains(
                world,
                &item(
                    world,
                    &world
                        .look_up("persistence.sqlite._schema_ddl:FTS_VTABLE_LAYOUTS")
                        .await?,
                    &text("messages_fts"),
                )
                .await?,
                &world
                    .call(
                        &call(
                            world,
                            "persistence.sqlite._schema_ddl:_stored_vtables",
                            Args::new([cursor.clone()]),
                        )
                        .await?,
                        "get",
                        Args::new([text("messages_fts")]),
                    )
                    .await?,
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite._schema_ddl:base_index_realigned_on_open`
fn base_index_realigned_on_open(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stored = locals.take("stored");
        Ok(Val::Bool(
            (contains(world, &stored, &text("tool_name")).await?)
                && (!contains(world, &stored, &text("messages_fts_src")).await?),
        ))
    })
}

/// `persistence.sqlite._schema_ddl:fts_layout_drift`
fn fts_layout_drift(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "persistence.sqlite._schema_ddl:_stored_vtables",
                            Args::new([cursor.clone()]),
                        )
                        .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let table = part_4;
                let stored = part_5;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite._schema_ddl:_is_older_layout",
                            Args::new([table.clone(), stored.clone()]),
                        )
                        .await?,
                    )
                    .await?
                    && !((equal(world, &table, &text("messages_fts")).await?)
                        && world
                            .is_true(
                                &call(
                                    world,
                                    "persistence.sqlite._schema_ddl:base_index_realigned_on_open",
                                    Args::new([stored.clone()]),
                                )
                                .await?,
                            )
                            .await?))
                {
                    continue;
                }
                all_1.push(table.clone());
            }
            all_1
        }))
    })
}

/// `persistence.sqlite._schema_ddl:fts_layout_current`
fn fts_layout_current(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let stored = call(
            world,
            "persistence.sqlite._schema_ddl:_stored_vtables",
            Args::new([cursor.clone()]),
        )
        .await?;
        if {
            let mut found_1 = false;
            let mut each_3 =
                Each::of(world, &world.call(&stored, "items", Args::default()).await?).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let table = part_5;
                let sql = part_6;
                if !equal(
                    world,
                    &sql,
                    &item(
                        world,
                        &item(
                            world,
                            &world
                                .look_up("persistence.sqlite._schema_ddl:FTS_VTABLE_LAYOUTS")
                                .await?,
                            &table,
                        )
                        .await?,
                        &Val::Int(-1),
                    )
                    .await?,
                )
                .await?
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Ok(Val::Bool(false));
        }
        if !contains(world, &stored, &text("messages_fts")).await? {
            return Ok(Val::Bool(true));
        }
        let row = world.call(&world.call(&cursor, "execute", Args::new([text("SELECT sql FROM sqlite_master WHERE type = 'view' AND name = 'messages_fts_src'")])).await?, "fetchone", Args::default()).await?;
        Ok(Val::Bool(
            !row.is_none()
                && (equal(
                    world,
                    &call(
                        world,
                        "persistence.sqlite._schema_ddl:_stored_form",
                        Args::new([item(world, &row, &Val::Int(0)).await?]),
                    )
                    .await?,
                    &call(
                        world,
                        "persistence.sqlite._schema_ddl:_expected_stored_sql",
                        Args::new([
                            world
                                .look_up("persistence.sqlite._schema_ddl:FTS_SQL")
                                .await?,
                            text("VIEW"),
                            text("messages_fts_src"),
                        ]),
                    )
                    .await?,
                )
                .await?),
        ))
    })
}

/// `persistence.sqlite._schema_ddl:base_source_view_is_stale`
fn base_source_view_is_stale(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let row = world.call(&world.call(&cursor, "execute", Args::new([text("SELECT sql FROM sqlite_master WHERE type = 'view' AND name = 'messages_fts_src'")])).await?, "fetchone", Args::default()).await?;
        Ok(Val::Bool(
            !row.is_none()
                && (!equal(
                    world,
                    &call(
                        world,
                        "persistence.sqlite._schema_ddl:_stored_form",
                        Args::new([item(world, &row, &Val::Int(0)).await?]),
                    )
                    .await?,
                    &call(
                        world,
                        "persistence.sqlite._schema_ddl:_expected_stored_sql",
                        Args::new([
                            world
                                .look_up("persistence.sqlite._schema_ddl:FTS_SQL")
                                .await?,
                            text("VIEW"),
                            text("messages_fts_src"),
                        ]),
                    )
                    .await?,
                )
                .await?),
        ))
    })
}

/// `persistence.sqlite._schema_ddl:_drop_orphan_fts_shadow_tables`
fn drop_orphan_fts_shadow_tables(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        let families = locals.take("families");
        let repaired = list(vec![]);
        let mut name = Val::None;
        let mut each_1 = Each::of(world, &families).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let family = thing_2;
            let vtable_live = world.call(&world.call(&cursor, "execute", Args::new([text("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ? AND sql LIKE 'CREATE VIRTUAL TABLE%'"), Val::tuple([family.clone()])])).await?, "fetchone", Args::default()).await?;
            if world.is_true(&vtable_live).await? {
                continue;
            }
            let shadows = list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &world
                        .look_up("persistence.sqlite._schema_ddl:_FTS5_SHADOW_SUFFIXES")
                        .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let suffix = thing_5;
                    all_3.push({
                        let mut shown_6 = String::new();
                        shown_6 += &shown(world, &family, ' ', "").await?;
                        shown_6.push_str("_");
                        shown_6 += &shown(world, &suffix, ' ', "").await?;
                        Val::from(shown_6)
                    });
                }
                all_3
            });
            let orphans = list({
                let mut all_7 = Vec::new();
                let mut each_8 = Each::of(world, &world.call(&world.call(&cursor, "execute", Args::new([{ let mut shown_10 = String::new();
shown_10.push_str("SELECT name FROM sqlite_master WHERE type = 'table' AND name IN (");
shown_10 += &shown(world, &world.call(&text(","), "join", Args::new([list({ let mut all_11 = Vec::new();
let mut each_12 = Each::of(world, &shadows).await?;
while let Some(thing_13) = each_12.next(world).await? {
let _unused = thing_13;
all_11.push(text("?"));
}
all_11 })])).await?, ' ', "").await?;
shown_10.push_str(")");
Val::from(shown_10) }, shadows.clone()])).await?, "fetchall", Args::default()).await?).await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let row = thing_9;
                    all_7.push(item(world, &row, &Val::Int(0)).await?);
                }
                all_7
            });
            if !world.is_true(&orphans).await? {
                continue;
            }
            let mut each_14 = Each::of(world, &orphans).await?;
            while let Some(thing_15) = each_14.next(world).await? {
                name = thing_15;
                world
                    .call(
                        &cursor,
                        "execute",
                        Args::new([{
                            let mut shown_16 = String::new();
                            shown_16.push_str("DROP TABLE \"");
                            shown_16 += &shown(world, &name, ' ', "").await?;
                            shown_16.push_str("\"");
                            Val::from(shown_16)
                        }]),
                    )
                    .await?;
            }
            world.call(&world.look_up("persistence.sqlite._schema_ddl:logger").await?, "warning", Args::new([text("Dropped orphan FTS5 shadow tables of %s (%s); the index is recreated from messages"), family.clone(), world.call(&text(", "), "join", Args::new([orphans.clone()])).await?])).await?;
            world
                .call(&repaired, "append", Args::new([family.clone()]))
                .await?;
        }
        Ok(repaired.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("persistence.sqlite._schema_ddl:_sql_literal", sql_literal),
    code!(
        "persistence.sqlite._schema_ddl:_sql_json_extract",
        sql_json_extract
    ),
    code!(
        "persistence.sqlite._schema_ddl:_non_continuation_child_sql",
        non_continuation_child_sql
    ),
    code!(
        "persistence.sqlite._schema_ddl:_legacy_reset_child_sql",
        legacy_reset_child_sql
    ),
    code!(
        "persistence.sqlite._schema_ddl:_ephemeral_child_sql",
        ephemeral_child_sql
    ),
    code!(
        "persistence.sqlite._schema_ddl:_first_segments_not_marked_with_their_parent",
        first_segments_not_marked_with_their_parent
    ),
    code!(
        "persistence.sqlite._schema_ddl:_first_segments_not_marked_with_their_parent.<locals>.first_segment",
        first_segments_not_marked_with_their_parent_first_segment
    ),
    code!(
        "persistence.sqlite._schema_ddl:_fts_indexed_content_sql",
        fts_indexed_content_sql
    ),
    code!(
        "persistence.sqlite._schema_ddl:local_policy_target_expr",
        local_policy_target_expr
    ),
    code!(
        "persistence.sqlite._schema_ddl:create_state_meta_value_indexes",
        create_state_meta_value_indexes
    ),
    code!(
        "persistence.sqlite._schema_ddl:_list_revision_bump",
        list_revision_bump
    ),
    code!(
        "persistence.sqlite._schema_ddl:fts_trigram_session_sql",
        fts_trigram_session_sql
    ),
    code!("persistence.sqlite._schema_ddl:_stored_form", stored_form),
    code!(
        "persistence.sqlite._schema_ddl:_expected_stored_sql",
        expected_stored_sql
    ),
    code!(
        "persistence.sqlite._schema_ddl:_expected_vtable_sql",
        expected_vtable_sql
    ),
    code!(
        "persistence.sqlite._schema_ddl:_stored_vtables",
        stored_vtables
    ),
    code!(
        "persistence.sqlite._schema_ddl:_is_older_layout",
        is_older_layout
    ),
    code!(
        "persistence.sqlite._schema_ddl:base_index_recognised",
        base_index_recognised
    ),
    code!(
        "persistence.sqlite._schema_ddl:base_index_realigned_on_open",
        base_index_realigned_on_open
    ),
    code!(
        "persistence.sqlite._schema_ddl:fts_layout_drift",
        fts_layout_drift
    ),
    code!(
        "persistence.sqlite._schema_ddl:fts_layout_current",
        fts_layout_current
    ),
    code!(
        "persistence.sqlite._schema_ddl:base_source_view_is_stale",
        base_source_view_is_stale
    ),
    code!(
        "persistence.sqlite._schema_ddl:_drop_orphan_fts_shadow_tables",
        drop_orphan_fts_shadow_tables
    ),
];
