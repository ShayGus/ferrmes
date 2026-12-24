//! `persistence.sqlite.conversation._store.sessions` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.sessions:_delegate_from_json`
fn delegate_from_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let col = locals.take("col");
        call(
            world,
            "persistence.sqlite.conversation._store.sessions:_sql_json_extract",
            Args::new([col.clone(), text("$._delegate_from")]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.sessions:_parse_model_config`
fn parse_model_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut raw = locals.take("raw");
        if world
            .is_instance(&raw, &world.name("builtins:str")?)
            .await?
            && world
                .is_true(&world.call(&raw, "strip", Args::default()).await?)
                .await?
        {
            let mut done_1 = block(async {
                raw = call(world, "json:loads", Args::new([raw.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(
                    world,
                    &error_2,
                    &Val::tuple([
                        world.look_up("json:JSONDecodeError").await?,
                        world.name("builtins:TypeError")?,
                    ]),
                )
                .await?
                {
                    done_1 = block(async {
                        return Ok(Flow::Return(NewDict::default().done()));
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        Ok(
            if world
                .is_instance(&raw, &world.name("builtins:dict")?)
                .await?
            {
                call(world, "builtins:dict", Args::new([raw.clone()])).await?
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `persistence.sqlite.conversation._store.sessions:_cwd_prefix_clause`
fn cwd_prefix_clause(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd_prefix = locals.take("cwd_prefix");
        let prefix = {
            let first_1 = world
                .call(&cwd_prefix, "rstrip", Args::new([text("/\\")]))
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                cwd_prefix.clone()
            }
        };
        let esc = call(
            world,
            "persistence.sqlite.conversation._store.sessions:_escape_like",
            Args::new([prefix.clone()]),
        )
        .await?;
        Ok(Val::tuple([
            text("(s.cwd = ? OR s.cwd LIKE ? ESCAPE '\\' OR s.cwd LIKE ? ESCAPE '\\')"),
            list(vec![
                prefix.clone(),
                {
                    let mut shown_2 = String::new();
                    shown_2 += &shown(world, &esc, ' ', "").await?;
                    shown_2.push_str("/%");
                    Val::from(shown_2)
                },
                {
                    let mut shown_3 = String::new();
                    shown_3 += &shown(world, &esc, ' ', "").await?;
                    shown_3.push_str("\\\\%");
                    Val::from(shown_3)
                },
            ]),
        ]))
    })
}

/// `persistence.sqlite.conversation._store.sessions:_workspace_key_clause`
fn workspace_key_clause(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let prefix = {
            let first_1 = world.call(&key, "rstrip", Args::new([text("/\\")])).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                key.clone()
            }
        };
        let [part_2, part_3] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.sessions:_cwd_prefix_clause",
                Args::new([prefix.clone()]),
            )
            .await?,
        )
        .await?;
        let cwd_clause = part_2;
        let cwd_params = part_3;
        Ok(Val::tuple([
            {
                let mut shown_4 = String::new();
                shown_4
                    .push_str("(s.git_repo_root = ? OR (COALESCE(s.git_repo_root, '') = '' AND ");
                shown_4 += &shown(world, &cwd_clause, ' ', "").await?;
                shown_4.push_str("))");
                Val::from(shown_4)
            },
            list({
                let mut all_5 = Vec::new();
                all_5.push(prefix.clone());
                all_5.extend(world.items(&cwd_params).await?);
                all_5
            }),
        ]))
    })
}

/// `persistence.sqlite.conversation._store.sessions:_where_sql`
fn where_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let clauses = locals.take("clauses");
        let lead = locals.take("lead");
        Ok(if world.is_true(&clauses).await? {
            {
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &lead, ' ', "").await?;
                shown_1.push_str("WHERE ");
                shown_1 += &shown(
                    world,
                    &world
                        .call(&text(" AND "), "join", Args::new([clauses.clone()]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            }
        } else {
            text("")
        })
    })
}

/// `persistence.sqlite.conversation._store.sessions:_voice_chat_sql`
fn voice_chat_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model_config = locals.take("model_config");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("(");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:_sql_json_extract",
                    Args::new([model_config.clone(), text("$._voice_chat")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" IS 1)");
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite.conversation._store.sessions:_session_filter_where`
fn session_filter_where(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exclude_children = locals.take("exclude_children");
        let source = locals.take("source");
        let sources = locals.take("sources");
        let session_key = locals.take("session_key");
        let exclude_sources = locals.take("exclude_sources");
        let cwd_prefix = locals.take("cwd_prefix");
        let min_message_count = locals.take("min_message_count");
        let archived_only = locals.take("archived_only");
        let include_archived = locals.take("include_archived");
        let include_subagents = locals.take("include_subagents");
        let local_created_sources = locals.take("local_created_sources");
        let workspace_key = locals.take("workspace_key");
        let include_hidden = locals.take("include_hidden");
        let mut where_ = list(vec![]);
        let params = list(vec![]);
        if world.is_true(&exclude_children).await? && world.is_true(&include_subagents).await? {
            world.call(&where_, "append", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("(");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.sessions:_LISTABLE_CHILD_SQL").await?, ' ', "").await?;
shown_1.push_str(" OR ");
shown_1 += &shown(world, &call(world, "persistence.sqlite.conversation._store.sessions:_delegate_from_json", Args::new([text("s.model_config")])).await?, ' ', "").await?;
shown_1.push_str(" IS NOT NULL)");
Val::from(shown_1) }])).await?;
        } else if world.is_true(&exclude_children).await? {
            where_ = change(world, Op::Add, &where_, &list(vec![world.look_up("persistence.sqlite.conversation._store.sessions:_LISTABLE_CHILD_SQL").await?, { let mut shown_2 = String::new();
shown_2 += &shown(world, &call(world, "persistence.sqlite.conversation._store.sessions:_delegate_from_json", Args::new([text("s.model_config")])).await?, ' ', "").await?;
shown_2.push_str(" IS NULL");
Val::from(shown_2) }])).await?;
        }
        let include_sources = if world.is_true(&source).await? {
            list(vec![source.clone()])
        } else {
            call(
                world,
                "builtins:list",
                Args::new([{
                    let first_3 = sources.clone();
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        list(vec![])
                    }
                }]),
            )
            .await?
        };
        let [part_4, part_5] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.sessions:_source_match_clause",
                Args::new([include_sources.clone(), local_created_sources.clone()]),
            )
            .await?,
        )
        .await?;
        let source_clause = part_4;
        let source_params = part_5;
        let mut each_6 = Each::of(world, &Val::tuple([Val::tuple([source_clause.clone(), source_params.clone()]), Val::tuple([text("s.session_key = ?"), if world.is_true(&session_key).await? { list(vec![session_key.clone()]) } else { list(vec![]) }]), Val::tuple([{ let mut shown_10 = String::new();
shown_10.push_str("s.source NOT IN (");
shown_10 += &shown(world, &call(world, "persistence.sqlite.conversation._store.sessions:_session_ids_placeholders", Args::new([{ let first_11 = exclude_sources.clone();
if world.is_true(&first_11).await? { first_11 } else { Val::tuple([]) } }])).await?, ' ', "").await?;
shown_10.push_str(")");
Val::from(shown_10) }, { let first_12 = exclude_sources.clone();
if world.is_true(&first_12).await? { first_12 } else { list(vec![]) } }]), if world.is_true(&cwd_prefix).await? { call(world, "persistence.sqlite.conversation._store.sessions:_cwd_prefix_clause", Args::new([cwd_prefix.clone()])).await? } else { Val::tuple([text(""), list(vec![])]) }, if world.is_true(&workspace_key).await? { call(world, "persistence.sqlite.conversation._store.sessions:_workspace_key_clause", Args::new([workspace_key.clone()])).await? } else { Val::tuple([text(""), list(vec![])]) }, Val::tuple([world.look_up("persistence.sqlite.conversation._store.sessions:_LINEAGE_MESSAGE_FLOOR_SQL").await?, if ordered(world, &min_message_count, &Val::Int(0), std::cmp::Ordering::is_gt).await? { op(world, Op::Mul, &list(vec![min_message_count.clone()]), &Val::Int(3)).await? } else { list(vec![]) }])])).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let [part_8, part_9] = unpack(world, &thing_7).await?;
            let clause = part_8;
            let values = part_9;
            if world.is_true(&values).await? {
                world
                    .call(&where_, "append", Args::new([clause.clone()]))
                    .await?;
                world
                    .call(&params, "extend", Args::new([values.clone()]))
                    .await?;
            }
        }
        if world.is_true(&archived_only).await? {
            world
                .call(&where_, "append", Args::new([text("s.archived = 1")]))
                .await?;
        } else if !world.is_true(&include_archived).await? {
            world
                .call(&where_, "append", Args::new([text("s.archived = 0")]))
                .await?;
        }
        if !world.is_true(&include_hidden).await? && !world.is_true(&archived_only).await? {
            world
                .call(&where_, "append", Args::new([text("s.hidden = 0")]))
                .await?;
        }
        Ok(Val::tuple([where_.clone(), params.clone()]))
    })
}

/// `persistence.sqlite.conversation._store.sessions:_expand_compression_lineage_ids`
fn expand_compression_lineage_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let frontier = locals.take("frontier");
        let ids = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &frontier).await?;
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
            return Ok(list(vec![]));
        }
        let out = list(vec![]);
        let mut each_4 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.sessions:_id_chunks",
                Args::new([
                    ids.clone(),
                    op(
                        world,
                        Op::Floor,
                        &world
                            .look_up(
                                "persistence.sqlite.conversation._store.sessions:_SQL_IN_CHUNK",
                            )
                            .await?,
                        &Val::Int(4),
                    )
                    .await?,
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let chunk = thing_5;
            let ph = call(
                world,
                "persistence.sqlite.conversation._store.sessions:_session_ids_placeholders",
                Args::new([chunk.clone()]),
            )
            .await?;
            let child_filter = {
                let mut shown_6 = String::new();
                shown_6 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.sessions:_sql_json_extract",
                        Args::new([text("child.model_config"), text("$._branched_from")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_6.push_str(" IS NULL AND ");
                shown_6 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.sessions:_sql_json_extract",
                        Args::new([text("child.model_config"), text("$._delegate_from")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_6.push_str(" IS NULL AND NOT (");
                shown_6 += &shown(world, &world.call(&world.look_up("persistence.sqlite.conversation._store.sessions:_RESET_CHILD_SQL").await?, "format", Args::default().with("a", text("child"))).await?, ' ', "").await?;
                shown_6.push_str(") AND COALESCE(child.source, '') != 'tool'");
                Val::from(shown_6)
            };
            world.call(&out, "extend", Args::new([list({ let mut all_7 = Vec::new();
let mut each_8 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_10 = String::new();
shown_10.push_str("SELECT child.id FROM sessions parent JOIN sessions child ON child.parent_session_id = parent.id WHERE parent.id IN (");
shown_10 += &shown(world, &ph, ' ', "").await?;
shown_10.push_str(") AND parent.end_reason = 'compression' AND ");
shown_10 += &shown(world, &child_filter, ' ', "").await?;
Val::from(shown_10) }, chunk.clone()])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_9) = each_8.next(world).await? {
let row = thing_9;
all_7.push(item(world, &row, &text("id")).await?);
}
all_7 })])).await?;
            world.call(&out, "extend", Args::new([list({ let mut all_11 = Vec::new();
let mut each_12 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_14 = String::new();
shown_14.push_str("SELECT parent.id FROM sessions child JOIN sessions parent ON parent.id = child.parent_session_id WHERE child.id IN (");
shown_14 += &shown(world, &ph, ' ', "").await?;
shown_14.push_str(") AND parent.end_reason = 'compression' AND ");
shown_14 += &shown(world, &child_filter, ' ', "").await?;
Val::from(shown_14) }, chunk.clone()])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_13) = each_12.next(world).await? {
let row = thing_13;
all_11.push(item(world, &row, &text("id")).await?);
}
all_11 })])).await?;
        }
        Ok(out.clone())
    })
}

/// `persistence.sqlite.conversation._store.sessions:_collect_delegate_child_ids`
fn collect_delegate_child_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let parent_ids = locals.take("parent_ids");
        let df = call(
            world,
            "persistence.sqlite.conversation._store.sessions:_delegate_from_json",
            Args::default(),
        )
        .await?;
        let seeds = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &parent_ids).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let sid = thing_3;
                if !world.is_true(&sid).await? {
                    continue;
                }
                all_1.push(sid.clone());
            }
            all_1
        })
        .await?;
        let found = call(world, "builtins:set", Args::new([seeds.clone()])).await?;
        let mut frontier = call(world, "builtins:list", Args::new([seeds.clone()])).await?;
        let mut chunk = Val::None;
        let mut ph = Val::None;
        let mut cursor = Val::None;
        let mut row = Val::None;
        while world.is_true(&frontier).await? {
            let next_frontier = list(vec![]);
            let mut each_4 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:_id_chunks",
                    Args::new([
                        frontier.clone(),
                        op(
                            world,
                            Op::Floor,
                            &world
                                .look_up(
                                    "persistence.sqlite.conversation._store.sessions:_SQL_IN_CHUNK",
                                )
                                .await?,
                            &Val::Int(2),
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                chunk = thing_5;
                ph = call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:_session_ids_placeholders",
                    Args::new([chunk.clone()]),
                )
                .await?;
                cursor = world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            {
                                let mut shown_6 = String::new();
                                shown_6.push_str("SELECT id FROM sessions WHERE ");
                                shown_6 += &shown(world, &df, ' ', "").await?;
                                shown_6.push_str(" IN (");
                                shown_6 += &shown(world, &ph, ' ', "").await?;
                                shown_6.push_str(") OR (parent_session_id IN (");
                                shown_6 += &shown(world, &ph, ' ', "").await?;
                                shown_6.push_str(") AND ");
                                shown_6 += &shown(world, &df, ' ', "").await?;
                                shown_6.push_str(" IS NOT NULL)");
                                Val::from(shown_6)
                            },
                            op(world, Op::Add, &chunk, &chunk).await?,
                        ]),
                    )
                    .await?;
                let mut each_7 = Each::of(
                    world,
                    &world.call(&cursor, "fetchall", Args::default()).await?,
                )
                .await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    row = thing_8;
                    if !contains(world, &found, &item(world, &row, &text("id")).await?).await? {
                        world
                            .call(
                                &found,
                                "add",
                                Args::new([item(world, &row, &text("id")).await?]),
                            )
                            .await?;
                        world
                            .call(
                                &next_frontier,
                                "append",
                                Args::new([item(world, &row, &text("id")).await?]),
                            )
                            .await?;
                    }
                }
            }
            frontier = next_frontier.clone();
        }
        Ok(list({
            let mut all_9 = Vec::new();
            let mut each_10 = Each::of(world, &found).await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let sid = thing_11;
                if !(!contains(world, &seeds, &sid).await?) {
                    continue;
                }
                all_9.push(sid.clone());
            }
            all_9
        }))
    })
}

/// `persistence.sqlite.conversation._store.sessions:_delete_delegate_children`
fn delete_delegate_children(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let parent_ids = locals.take("parent_ids");
        let media_root = locals.take("media_root");
        let ids = call(
            world,
            "persistence.sqlite.conversation._store.sessions:_collect_delegate_child_ids",
            Args::new([conn.clone(), parent_ids.clone()]),
        )
        .await?;
        let retire_sessions = world
            .look_up("persistence.sqlite.conversation._store.retirement:retire_sessions")
            .await?;
        world
            .call(
                &retire_sessions,
                "__call__",
                Args::new([conn.clone(), ids.clone()]).with("media_root", media_root.clone()),
            )
            .await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.sessions:_id_chunks",
                Args::new([ids.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let chunk = thing_2;
            let ph = call(
                world,
                "persistence.sqlite.conversation._store.sessions:_session_ids_placeholders",
                Args::new([chunk.clone()]),
            )
            .await?;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        {
                            let mut shown_3 = String::new();
                            shown_3.push_str("DELETE FROM messages WHERE session_id IN (");
                            shown_3 += &shown(world, &ph, ' ', "").await?;
                            shown_3.push_str(")");
                            Val::from(shown_3)
                        },
                        chunk.clone(),
                    ]),
                )
                .await?;
            world.call(&conn, "execute", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("UPDATE sessions SET parent_session_id = NULL WHERE parent_session_id IN (");
shown_4 += &shown(world, &ph, ' ', "").await?;
shown_4.push_str(")");
Val::from(shown_4) }, chunk.clone()])).await?;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        {
                            let mut shown_5 = String::new();
                            shown_5.push_str("DELETE FROM sessions WHERE id IN (");
                            shown_5 += &shown(world, &ph, ' ', "").await?;
                            shown_5.push_str(")");
                            Val::from(shown_5)
                        },
                        chunk.clone(),
                    ]),
                )
                .await?;
        }
        Ok(ids.clone())
    })
}

/// `persistence.sqlite.conversation._store.sessions:classify_session_status`
fn classify_session_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let role = locals.take("role");
        let has_tool_calls = locals.take("has_tool_calls");
        let finish_reason = locals.take("finish_reason");
        let normalized_finish_reason = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = finish_reason.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if contains(
            world,
            &world
                .look_up("persistence.sqlite.conversation._store.sessions:_ERROR_FINISH_REASONS")
                .await?,
            &normalized_finish_reason,
        )
        .await?
        {
            return world
                .look_up("persistence.sqlite.conversation._store.sessions:SESSION_STATUS_ERROR")
                .await;
        }
        if equal(world, &normalized_finish_reason, &text("interrupted")).await? {
            return world
                .look_up(
                    "persistence.sqlite.conversation._store.sessions:SESSION_STATUS_INTERRUPTED",
                )
                .await;
        }
        let r = world
            .call(
                &world
                    .call(
                        &{
                            let first_2 = role.clone();
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if (contains(
            world,
            &set(world, vec![text("user"), text("tool")]).await?,
            &r,
        )
        .await?)
            || ((equal(world, &r, &text("assistant")).await?)
                && world.is_true(&has_tool_calls).await?)
        {
            return world
                .look_up(
                    "persistence.sqlite.conversation._store.sessions:SESSION_STATUS_INTERRUPTED",
                )
                .await;
        }
        world
            .look_up("persistence.sqlite.conversation._store.sessions:SESSION_STATUS_COMPLETE")
            .await
    })
}

/// `persistence.sqlite.conversation._store.sessions:_inherit_col_sql`
fn inherit_col_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let col = locals.take("col");
        let extra = locals.take("extra");
        let pad = op(
            world,
            Op::Mul,
            &text(" "),
            &op(
                world,
                Op::Add,
                &Val::Int(30),
                &call(world, "builtins:len", Args::new([col.clone()])).await?,
            )
            .await?,
        )
        .await?;
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &col, ' ', "").await?;
            shown_1.push_str(" = COALESCE(sessions.");
            shown_1 += &shown(world, &col, ' ', "").await?;
            shown_1.push_str(",\n");
            shown_1 += &shown(world, &pad, ' ', "").await?;
            shown_1.push_str("(SELECT p.");
            shown_1 += &shown(world, &col, ' ', "").await?;
            shown_1.push_str(" FROM sessions p\n");
            shown_1 += &shown(world, &pad, ' ', "").await?;
            shown_1.push_str("  WHERE p.id = sessions.parent_session_id");
            shown_1 += &shown(world, &extra, ' ', "").await?;
            shown_1.push_str("))");
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite.conversation._store.sessions:_HasDbPath.db_path`
fn has_db_path_db_path(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.sqlite.conversation._store.sessions:_own_profile_name`
fn own_profile_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let mut done_1 = block(async {
            let profile_id_re = world.look_up("hermes_constants:PROFILE_ID_RE").await?;
            let get_default_hermes_root = world
                .look_up("hermes_constants:get_default_hermes_root")
                .await?;
            let root = world
                .call(
                    &world
                        .call(&get_default_hermes_root, "__call__", Args::default())
                        .await?,
                    "resolve",
                    Args::default(),
                )
                .await?;
            let parent = world
                .get(
                    &world
                        .call(
                            &call(
                                world,
                                "persistence.sqlite.conversation._store.sessions:Path",
                                Args::new([world.get(&holder, "db_path").await?]),
                            )
                            .await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?,
                    "parent",
                )
                .await?;
            if equal(world, &parent, &root).await? {
                return Ok(Flow::Return(text("default")));
            }
            let is_profile_dir = Val::Bool(
                equal(
                    world,
                    &world.get(&parent, "parent").await?,
                    &op(world, Op::Div, &root, &text("profiles")).await?,
                )
                .await?,
            );
            if world.is_true(&is_profile_dir).await?
                && world
                    .is_true(
                        &world
                            .call(
                                &profile_id_re,
                                "fullmatch",
                                Args::new([world.get(&parent, "name").await?]),
                            )
                            .await?,
                    )
                    .await?
            {
                return Ok(Flow::Return(world.get(&parent, "name").await?));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite.conversation._store.sessions:logger")
                                .await?,
                            "debug",
                            Args::new([text("own-profile derivation failed")])
                                .with("exc_info", error_2.clone()),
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

/// `persistence.sqlite.conversation._store.sessions:_inherit_parent_session_metadata`
fn inherit_parent_session_metadata(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let inherit_project = locals.take("inherit_project");
        world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.sessions:_INHERIT_PARENT_META_SQL").await?, Val::tuple([session_id.clone()])])).await?;
        if world.is_true(&inherit_project).await? {
            world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.sessions:_INHERIT_PARENT_PROJECT_SQL").await?, Val::tuple([session_id.clone()])])).await?;
        }
        world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.sessions:_INHERIT_PARENT_ROUTING_SQL").await?, Val::tuple([session_id.clone()])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.sessions:_insert_session_row`
fn insert_session_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.take("session_id");
        let source = locals.take("source");
        let model = locals.take("model");
        let model_config = locals.take("model_config");
        let system_prompt = locals.take("system_prompt");
        let user_id = locals.take("user_id");
        let session_key = locals.take("session_key");
        let chat_id = locals.take("chat_id");
        let chat_type = locals.take("chat_type");
        let thread_id = locals.take("thread_id");
        let parent_session_id = locals.take("parent_session_id");
        let cwd = locals.take("cwd");
        let profile_name = locals.take("profile_name");
        let git_repo_root = locals.take("git_repo_root");
        let origin_json = locals.take("origin_json");
        let display_name = locals.take("display_name");
        let transport_profile = locals.take("transport_profile");
        let insert_session_row_in_transaction = Shared::of(world.look_up("persistence.sqlite.conversation._store.worker_lifecycle:insert_session_row_in_transaction").await?);
        let params = Shared::of(
            call(
                world,
                "builtins:dict",
                Args::default()
                    .with("session_id", session_id.clone())
                    .with("source", source.clone())
                    .with("model", model.clone())
                    .with("model_config", model_config.clone())
                    .with("system_prompt", system_prompt.clone())
                    .with("user_id", user_id.clone())
                    .with("session_key", session_key.clone())
                    .with("chat_id", chat_id.clone())
                    .with("chat_type", chat_type.clone())
                    .with("thread_id", thread_id.clone())
                    .with("parent_session_id", parent_session_id.clone())
                    .with("cwd", cwd.clone())
                    .with("profile_name", profile_name.clone())
                    .with("git_repo_root", git_repo_root.clone())
                    .with("origin_json", origin_json.clone())
                    .with("display_name", display_name.clone())
                    .with("transport_profile", transport_profile.clone()),
            )
            .await?,
        );
        world.call(&holder.get(), "_execute_write", Args::new([world.closure("persistence.sqlite.conversation._store.sessions:_insert_session_row.<locals>.<lambda>", &[], insert_session_row_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("holder", &holder), ("insert_session_row_in_transaction", &insert_session_row_in_transaction), ("params", &params)])]).with("patience_s", world.get(&holder.get(), "_TRANSCRIPT_WRITE_PATIENCE_S").await?)).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.sessions:_insert_session_row.<locals>.<lambda>`
fn insert_session_row_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let holder = locals.shared("holder");
        let insert_session_row_in_transaction = locals.shared("insert_session_row_in_transaction");
        let params = locals.shared("params");
        Ok(world
            .call(
                &insert_session_row_in_transaction.get(),
                "__call__",
                Args::new([holder.get(), conn.clone()])
                    .all_named(&params.get(), world)
                    .await?,
            )
            .await?)
    })
}

/// `persistence.sqlite.conversation._store.sessions:create_session`
fn create_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let source = locals.take("source");
        let kwargs = locals.take("kwargs");
        call(
            world,
            "persistence.sqlite.conversation._store.sessions:_insert_session_row",
            Args::new([holder.clone(), session_id.clone(), source.clone()])
                .all_named(&kwargs, world)
                .await?,
        )
        .await?;
        Ok(session_id.clone())
    })
}

/// `persistence.sqlite.conversation._store.sessions:end_session`
fn end_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let end_reason = locals.shared("end_reason");
        world
            .call(
                &holder.get(),
                "_execute_write",
                Args::new([world.closure(
                    "persistence.sqlite.conversation._store.sessions:end_session.<locals>.<lambda>",
                    &[],
                    end_session_lambda,
                    vec![Param {
                        name: "conn",
                        kind: "",
                        default: None,
                    }],
                    &[
                        ("end_reason", &end_reason),
                        ("holder", &holder),
                        ("session_id", &session_id),
                    ],
                )]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.sessions:end_session.<locals>.<lambda>`
fn end_session_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let end_reason = locals.shared("end_reason");
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        Ok(call(world, "persistence.sqlite.conversation._store.sessions:_end_and_bump", Args::new([holder.get(), conn.clone(), text("UPDATE sessions SET ended_at = ?, end_reason = ? WHERE id = ? AND ended_at IS NULL"), Val::tuple([call(world, "time:time", Args::default()).await?, end_reason.get(), session_id.get()]), session_id.get(), end_reason.get()])).await?)
    })
}

/// `persistence.sqlite.conversation._store.sessions:_end_and_bump`
fn end_and_bump(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let sql = locals.take("sql");
        let params = locals.take("params");
        let session_id = locals.take("session_id");
        let reason = locals.take("reason");
        let changed = world
            .get(
                &world
                    .call(&conn, "execute", Args::new([sql.clone(), params.clone()]))
                    .await?,
                "rowcount",
            )
            .await?;
        if world.is_true(&changed).await? {
            call(
                world,
                "persistence.sqlite.conversation._store.sessions:_bump_conversation_generation",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    reason.clone(),
                ]),
            )
            .await?;
        }
        Ok(changed.clone())
    })
}

/// `persistence.sqlite.conversation._store.sessions:_retire_undrained_queue_rows_conn`
fn retire_undrained_queue_rows_conn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        world.get(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("UPDATE messages SET active = 0 WHERE session_id = ? AND role = 'user' AND active = 1 AND COALESCE(");
shown_1 += &shown(world, &call(world, "persistence.sqlite.conversation._store.sessions:_sql_json_extract", Args::new([text("display_metadata"), op(world, Op::Add, &text("$."), &world.look_up("persistence.sqlite.conversation._store.sessions:QUEUED_PROMPT_METADATA_KEY").await?).await?])).await?, ' ', "").await?;
shown_1.push_str(", 0) = 1");
Val::from(shown_1) }, Val::tuple([session_id.clone()])])).await?, "rowcount").await
    })
}

/// `persistence.sqlite.conversation._store.sessions:retire_undrained_queue_rows`
fn retire_undrained_queue_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.shared("session_id");
        world.call(&holder, "_execute_write", Args::new([world.closure("persistence.sqlite.conversation._store.sessions:retire_undrained_queue_rows.<locals>.<lambda>", &[], retire_undrained_queue_rows_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("session_id", &session_id)])])).await
    })
}

/// `persistence.sqlite.conversation._store.sessions:retire_undrained_queue_rows.<locals>.<lambda>`
fn retire_undrained_queue_rows_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.shared("session_id");
        Ok(call(
            world,
            "persistence.sqlite.conversation._store.sessions:_retire_undrained_queue_rows_conn",
            Args::new([conn.clone(), session_id.get()]),
        )
        .await?)
    })
}

/// `persistence.sqlite.conversation._store.sessions:reopen_session`
fn reopen_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.shared("session_id");
        let do_ = world.closure(
            "persistence.sqlite.conversation._store.sessions:reopen_session.<locals>._do",
            &[],
            reopen_session_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[("session_id", &session_id)],
        );
        world
            .call(&holder, "_execute_write", Args::new([do_.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.sessions:reopen_session.<locals>._do`
fn reopen_session_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.shared("session_id");
        call(
            world,
            "persistence.sqlite.conversation._store.sessions:_retire_undrained_queue_rows_conn",
            Args::new([conn.clone(), session_id.get()]),
        )
        .await?;
        world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("UPDATE sessions AS child SET model_config = json_set(COALESCE(child.model_config, '{}'), '$._reset_from', child.parent_session_id) WHERE child.parent_session_id = ? AND ");
shown_1 += &shown(world, &call(world, "persistence.sqlite.conversation._store.sessions:_sql_json_extract", Args::new([text("child.model_config"), text("$._reset_from")])).await?, ' ', "").await?;
shown_1.push_str(" IS NULL AND ");
shown_1 += &shown(world, &call(world, "persistence.sqlite.conversation._store.sessions:_sql_json_extract", Args::new([text("child.model_config"), text("$._branched_from")])).await?, ' ', "").await?;
shown_1.push_str(" IS NULL AND ");
shown_1 += &shown(world, &call(world, "persistence.sqlite.conversation._store.sessions:_sql_json_extract", Args::new([text("child.model_config"), text("$._delegate_from")])).await?, ' ', "").await?;
shown_1.push_str(" IS NULL AND COALESCE(child.source, '') != 'tool' AND child.started_at >= (SELECT p.started_at FROM sessions p WHERE p.id = child.parent_session_id) AND ");
shown_1 += &shown(world, &call(world, "persistence.sqlite.conversation._store.sessions:_legacy_reset_child_sql", Args::new([text("child"), call(world, "persistence.sqlite.conversation._store.sessions:_session_ids_placeholders", Args::new([world.look_up("persistence.sqlite.conversation._store.sessions:_RESET_END_REASONS").await?])).await?])).await?, ' ', "").await?;
Val::from(shown_1) }, Val::tuple({ let mut all_2 = Vec::new();
all_2.push(session_id.get());
all_2.extend(world.items(&world.look_up("persistence.sqlite.conversation._store.sessions:_RESET_END_REASONS").await?).await?);
all_2 })])).await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET ended_at = NULL, end_reason = NULL WHERE id = ?"),
                    Val::tuple([session_id.get()]),
                ]),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.sessions:_unarchive_auto_archived_lineage",
            Args::new([conn.clone(), session_id.get()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.sessions:promote_to_session_reset`
fn promote_to_session_reset(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let reason = locals.shared("reason");
        if !world.is_true(&session_id.get()).await? {
            return Ok(Val::Bool(false));
        }
        let now = Shared::of(call(world, "time:time", Args::default()).await?);
        let mut done_1 = block(async {
return Ok(Flow::Return(call(world, "builtins:bool", Args::new([world.call(&holder.get(), "_execute_write", Args::new([world.closure("persistence.sqlite.conversation._store.sessions:promote_to_session_reset.<locals>.<lambda>", &[], promote_to_session_reset_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("holder", &holder), ("now", &now), ("reason", &reason), ("session_id", &session_id)])])).await?])).await?));
}).await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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

/// `persistence.sqlite.conversation._store.sessions:promote_to_session_reset.<locals>.<lambda>`
fn promote_to_session_reset_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let holder = locals.shared("holder");
        let now = locals.shared("now");
        let reason = locals.shared("reason");
        let session_id = locals.shared("session_id");
        Ok(call(world, "persistence.sqlite.conversation._store.sessions:_end_and_bump", Args::new([holder.get(), conn.clone(), { let mut shown_1 = String::new();
shown_1.push_str("UPDATE sessions SET ended_at = ?, end_reason = ? WHERE id = ? AND (ended_at IS NULL OR end_reason IN (");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.sessions:_RECOVERABLE_END_REASONS_SQL").await?, ' ', "").await?;
shown_1.push_str("))");
Val::from(shown_1) }, Val::tuple([now.get(), reason.get(), session_id.get()]), session_id.get(), reason.get()])).await?)
    })
}

/// `persistence.sqlite.conversation._store.sessions:update_session_cwd`
fn update_session_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.shared("session_id");
        let cwd = locals.shared("cwd");
        let git_branch = locals.take("git_branch");
        let git_repo_root = locals.take("git_repo_root");
        let replace_git_meta = locals.shared("replace_git_meta");
        if !world.is_true(&session_id.get()).await? || !world.is_true(&cwd.get()).await? {
            return Ok(Val::None);
        }
        let branch = Shared::of(
            world
                .call(
                    &{
                        let first_1 = git_branch.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?,
        );
        let repo_root = Shared::of(
            world
                .call(
                    &{
                        let first_2 = git_repo_root.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?,
        );
        let do_ = world.closure(
            "persistence.sqlite.conversation._store.sessions:update_session_cwd.<locals>._do",
            &[],
            update_session_cwd_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("branch", &branch),
                ("cwd", &cwd),
                ("replace_git_meta", &replace_git_meta),
                ("repo_root", &repo_root),
                ("session_id", &session_id),
            ],
        );
        world
            .call(&holder, "_execute_write", Args::new([do_.clone()]))
            .await
    })
}

/// `persistence.sqlite.conversation._store.sessions:update_session_cwd.<locals>._do`
fn update_session_cwd_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let branch = locals.shared("branch");
        let cwd = locals.shared("cwd");
        let replace_git_meta = locals.shared("replace_git_meta");
        let repo_root = locals.shared("repo_root");
        let session_id = locals.shared("session_id");
        let current = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT cwd FROM sessions WHERE id = ?"),
                            Val::tuple([session_id.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if current.is_none() {
            return Ok(Val::None);
        }
        let sets = list(vec![
            text("cwd = ?"),
            text("git_metadata_generation = COALESCE(git_metadata_generation, 0) + 1"),
        ]);
        let params = list(vec![cwd.get()]);
        if (!equal(
            world,
            &item(world, &current, &Val::Int(0)).await?,
            &cwd.get(),
        )
        .await?)
            || world.is_true(&replace_git_meta.get()).await?
        {
            world
                .call(
                    &sets,
                    "extend",
                    Args::new([Val::tuple([
                        text("git_branch = ?"),
                        text("git_repo_root = ?"),
                    ])]),
                )
                .await?;
            world
                .call(
                    &params,
                    "extend",
                    Args::new([Val::tuple([
                        {
                            let first_1 = branch.get();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                Val::None
                            }
                        },
                        {
                            let first_2 = repo_root.get();
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                Val::None
                            }
                        },
                    ])]),
                )
                .await?;
        } else {
            let mut each_3 = Each::of(
                world,
                &Val::tuple([
                    Val::tuple([text("git_branch"), branch.get()]),
                    Val::tuple([text("git_repo_root"), repo_root.get()]),
                ]),
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let col = part_5;
                let val = part_6;
                if world.is_true(&val).await? {
                    world
                        .call(
                            &sets,
                            "append",
                            Args::new([{
                                let mut shown_7 = String::new();
                                shown_7 += &shown(world, &col, ' ', "").await?;
                                shown_7.push_str(" = ?");
                                Val::from(shown_7)
                            }]),
                        )
                        .await?;
                    world
                        .call(&params, "append", Args::new([val.clone()]))
                        .await?;
                }
            }
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    {
                        let mut shown_8 = String::new();
                        shown_8.push_str("UPDATE sessions SET ");
                        shown_8 += &shown(
                            world,
                            &world
                                .call(&text(", "), "join", Args::new([sets.clone()]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_8.push_str(" WHERE id = ?");
                        Val::from(shown_8)
                    },
                    list({
                        let mut all_9 = Vec::new();
                        all_9.extend(world.items(&params).await?);
                        all_9.push(session_id.get());
                        all_9
                    }),
                ]),
            )
            .await?;
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT git_metadata_generation FROM sessions WHERE id = ?"),
                            Val::tuple([session_id.get()]),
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
            call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?
        })
    })
}

/// `persistence.sqlite.conversation._store.sessions:publish_session_git_metadata`
fn publish_session_git_metadata(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let cwd = locals.take("cwd");
        let generation = locals.take("generation");
        let git_branch = locals.take("git_branch");
        let git_repo_root = locals.take("git_repo_root");
        let valid_generation = {
            let first_2 = Val::Bool(
                world
                    .is_instance(&generation, &world.name("builtins:int")?)
                    .await?,
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(
                        !(world
                            .is_instance(&generation, &world.name("builtins:bool")?)
                            .await?),
                    );
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            ordered(world, &generation, &Val::Int(1), std::cmp::Ordering::is_ge)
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
        if !world.is_true(&session_id).await?
            || !world.is_true(&cwd).await?
            || !world.is_true(&valid_generation).await?
        {
            return Ok(Val::Bool(false));
        }
        let fields = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &Val::tuple([
                    Val::tuple([
                        text("git_branch"),
                        world
                            .call(
                                &{
                                    let first_6 = git_branch.clone();
                                    if world.is_true(&first_6).await? {
                                        first_6
                                    } else {
                                        text("")
                                    }
                                },
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    ]),
                    Val::tuple([
                        text("git_repo_root"),
                        world
                            .call(
                                &{
                                    let first_7 = git_repo_root.clone();
                                    if world.is_true(&first_7).await? {
                                        first_7
                                    } else {
                                        text("")
                                    }
                                },
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    ]),
                ]),
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_8, part_9] = unpack(world, &thing_5).await?;
                let col = part_8;
                let val = part_9;
                if !world.is_true(&val).await? {
                    continue;
                }
                all_3.push(Val::tuple([col.clone(), val.clone()]));
            }
            all_3
        });
        if !world.is_true(&fields).await? {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            equal(
                world,
                &world
                    .call(
                        &holder,
                        "_write_rowcount",
                        Args::new([
                            {
                                let mut shown_10 = String::new();
                                shown_10.push_str("UPDATE sessions SET ");
                                shown_10 += &shown(
                                    world,
                                    &world
                                        .call(
                                            &text(", "),
                                            "join",
                                            Args::new([list({
                                                let mut all_11 = Vec::new();
                                                let mut each_12 = Each::of(world, &fields).await?;
                                                while let Some(thing_13) =
                                                    each_12.next(world).await?
                                                {
                                                    let [part_14, part_15] =
                                                        unpack(world, &thing_13).await?;
                                                    let col = part_14;
                                                    let _unused = part_15;
                                                    all_11.push({
                                                        let mut shown_16 = String::new();
                                                        shown_16 +=
                                                            &shown(world, &col, ' ', "").await?;
                                                        shown_16.push_str(" = ?");
                                                        Val::from(shown_16)
                                                    });
                                                }
                                                all_11
                                            })]),
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_10.push_str(
                                    " WHERE id = ? AND cwd = ? AND git_metadata_generation = ?",
                                );
                                Val::from(shown_10)
                            },
                            op(
                                world,
                                Op::Add,
                                &list({
                                    let mut all_17 = Vec::new();
                                    let mut each_18 = Each::of(world, &fields).await?;
                                    while let Some(thing_19) = each_18.next(world).await? {
                                        let [part_20, part_21] = unpack(world, &thing_19).await?;
                                        let _unused = part_20;
                                        let val = part_21;
                                        all_17.push(val.clone());
                                    }
                                    all_17
                                }),
                                &list(vec![session_id.clone(), cwd.clone(), generation.clone()]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                &Val::Int(1),
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite.conversation._store.sessions:backfill_repo_roots`
fn backfill_repo_roots(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let cwd_to_root = locals.take("cwd_to_root");
        let pairs = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world.call(&cwd_to_root, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let cwd = part_4;
                let root = part_5;
                if !(world.is_true(&root).await? && world.is_true(&cwd).await?) {
                    continue;
                }
                all_1.push(Val::tuple([root.clone(), cwd.clone()]));
            }
            all_1
        });
        if world.is_true(&pairs).await? {
            world.call(&holder, "_write_sql", Args::new([text("UPDATE sessions SET git_repo_root = ? WHERE cwd = ? AND COALESCE(git_repo_root, '') = ''"), pairs.clone()]).with("many", Val::Bool(true))).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.sessions:touch_session_activity`
fn touch_session_activity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let ts = locals.take("ts");
        let description = locals.take("description");
        let provenance = locals.take("provenance");
        if !world.is_true(&session_id).await? {
            return Ok(Val::None);
        }
        let when = call(
            world,
            "builtins:float",
            Args::new([if !ts.is_none() {
                ts.clone()
            } else {
                call(world, "time:time", Args::default()).await?
            }]),
        )
        .await?;
        world.call(&holder, "_write_sql", Args::new([text("UPDATE sessions SET last_activity_at = ?, last_activity_description = ?, last_activity_provenance = ? WHERE id = ? AND (last_activity_at IS NULL OR last_activity_at < ?)"), Val::tuple([when.clone(), call(world, "persistence.sqlite.conversation._store.sessions:bound_activity_description", Args::new([description.clone()])).await?, world.get(&call(world, "persistence.sqlite.conversation._store.sessions:normalize_activity_provenance", Args::new([provenance.clone()])).await?, "value").await?, session_id.clone(), when.clone()])]).with("patience_s", world.get(&holder, "_ACTIVITY_WRITE_PATIENCE_S").await?)).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.sessions:clear_session_activity_labels`
fn clear_session_activity_labels(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        if !world.is_true(&session_id).await? {
            return Ok(Val::None);
        }
        let mut row = Val::None;
        let mut done_1 = block(async {
row = world.call(&holder, "_read_one", Args::new([text("SELECT last_activity_description, last_activity_provenance FROM sessions WHERE id = ?"), Val::tuple([session_id.clone()])])).await?;
Ok(Flow::Next)
}).await;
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
        if !row.is_none() && !(world.is_true(&item(world, &row, &Val::Int(0)).await?).await?) && (!(world.is_true(&item(world, &row, &Val::Int(1)).await?).await?) || (equal(world, &item(world, &row, &Val::Int(1)).await?, &world.get(&world.look_up("persistence.sqlite.conversation._store.sessions:ActivityProvenance").await?, "UNKNOWN.value").await?).await?)) {
return Ok(Val::None);
}
        world.call(&holder, "_write_sql", Args::new([text("UPDATE sessions SET last_activity_description = ?, last_activity_provenance = ? WHERE id = ?"), Val::tuple([text(""), world.get(&world.look_up("persistence.sqlite.conversation._store.sessions:ActivityProvenance").await?, "UNKNOWN.value").await?, session_id.clone()])]).with("patience_s", world.get(&holder, "_ACTIVITY_WRITE_PATIENCE_S").await?)).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.sessions:update_session_meta`
fn update_session_meta(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let model_config_json = locals.take("model_config_json");
        let model = locals.take("model");
        world
            .call(&holder, "flush_token_counts", Args::default())
            .await?;
        world.call(&holder, "_write_sql", Args::new([text("UPDATE sessions SET model_config = ?, model = COALESCE(?, model) WHERE id = ?"), Val::tuple([model_config_json.clone(), model.clone(), session_id.clone()])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.sessions:update_system_prompt`
fn update_system_prompt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let system_prompt = locals.shared("system_prompt");
        let do_ = world.closure(
            "persistence.sqlite.conversation._store.sessions:update_system_prompt.<locals>._do",
            &[],
            update_system_prompt_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("holder", &holder),
                ("session_id", &session_id),
                ("system_prompt", &system_prompt),
            ],
        );
        world
            .call(&holder.get(), "_execute_write", Args::new([do_.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.sessions:update_system_prompt.<locals>._do`
fn update_system_prompt_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let system_prompt = locals.shared("system_prompt");
        world.call(&conn, "execute", Args::new([text("UPDATE sessions SET system_prompt_hash = ?, system_prompt = NULL WHERE id = ?"), Val::tuple([world.call(&holder.get(), "_store_system_prompt", Args::new([conn.clone(), system_prompt.get()])).await?, session_id.get()])])).await?;
        call(
            world,
            "persistence.sqlite.conversation._store.sessions:_delete_unreferenced_system_prompts",
            Args::new([conn.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.sessions:update_session_tool_names`
fn update_session_tool_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let pin = locals.take("pin");
        let payload = Shared::of(if !pin.is_none() {
            call(world, "json:dumps", Args::new([pin.clone()])).await?
        } else {
            Val::None
        });
        let do_ = world.closure("persistence.sqlite.conversation._store.sessions:update_session_tool_names.<locals>._do", &[], update_session_tool_names_do, vec![Param { name: "conn", kind: "", default: None }], &[("holder", &holder), ("payload", &payload), ("session_id", &session_id)]);
        world
            .call(&holder.get(), "_execute_write", Args::new([do_.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.sessions:update_session_tool_names.<locals>._do`
fn update_session_tool_names_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let holder = locals.shared("holder");
        let payload = locals.shared("payload");
        let session_id = locals.shared("session_id");
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET tool_names = ? WHERE id = ?"),
                    Val::tuple([
                        world
                            .call(
                                &holder.get(),
                                "_store_system_prompt",
                                Args::new([conn.clone(), payload.get()]),
                            )
                            .await?,
                        session_id.get(),
                    ]),
                ]),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.sessions:_delete_unreferenced_system_prompts",
            Args::new([conn.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.sessions:update_session_model`
fn update_session_model(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.shared("session_id");
        let model = locals.shared("model");
        let provider = locals.take("provider");
        let base_url = locals.take("base_url");
        let api_mode = locals.take("api_mode");
        world
            .call(&holder, "flush_token_counts", Args::default())
            .await?;
        let patch = {
            let new_1 = NewDict::default();
            new_1.put(text("browser_model_lock"), Val::None);
            new_1.done()
        };
        if world.is_true(&model.get()).await? {
            put_item(world, &patch, &text("model"), model.get()).await?;
        }
        if world.is_true(&provider).await? {
            let route = {
                let new_2 = NewDict::default();
                new_2.put(text("provider"), provider.clone());
                new_2.put(text("base_url"), {
                    let first_3 = base_url.clone();
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        Val::None
                    }
                });
                new_2.put(text("api_mode"), {
                    let first_4 = api_mode.clone();
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        Val::None
                    }
                });
                new_2.done()
            };
            world
                .call(
                    &patch,
                    "update",
                    Args::new([route.clone()]).with("gateway_runtime", {
                        let new_5 = NewDict::default();
                        new_5.all(&route, world).await?;
                        new_5.put(text("model"), {
                            let first_6 = model.get();
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                Val::None
                            }
                        });
                        new_5.done()
                    }),
                )
                .await?;
        }
        call(world, "persistence.sqlite.conversation._store.sessions:_write_model_config_patch", Args::new([holder.clone(), session_id.get(), patch.clone(), text("UPDATE sessions SET model = ?, model_config = ? WHERE id = ?"), world.closure("persistence.sqlite.conversation._store.sessions:update_session_model.<locals>.<lambda>", &[], update_session_model_lambda, vec![Param { name: "merged", kind: "", default: None }], &[("model", &model), ("session_id", &session_id)])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.sessions:update_session_model.<locals>.<lambda>`
fn update_session_model_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let merged = locals.take("merged");
        let model = locals.shared("model");
        let session_id = locals.shared("session_id");
        Ok(Val::tuple([model.get(), merged.clone(), session_id.get()]))
    })
}

/// `persistence.sqlite.conversation._store.sessions:_write_model_config_patch`
fn write_model_config_patch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let patch = locals.shared("patch");
        let sql = locals.shared("sql");
        let params = locals.shared("params");
        let do_ = world.closure("persistence.sqlite.conversation._store.sessions:_write_model_config_patch.<locals>._do", &[], write_model_config_patch_do, vec![Param { name: "conn", kind: "", default: None }], &[("holder", &holder), ("params", &params), ("patch", &patch), ("session_id", &session_id), ("sql", &sql)]);
        world
            .call(&holder.get(), "_execute_write", Args::new([do_.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.sessions:_write_model_config_patch.<locals>._do`
fn write_model_config_patch_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let holder = locals.shared("holder");
        let params = locals.shared("params");
        let patch = locals.shared("patch");
        let session_id = locals.shared("session_id");
        let sql = locals.shared("sql");
        let merged = call(
            world,
            "persistence.sqlite.conversation._store.sessions:_merge_model_config_json",
            Args::new([holder.get(), conn.clone(), session_id.get(), patch.get()]),
        )
        .await?;
        if is_same(
            &merged,
            &world
                .look_up(
                    "persistence.sqlite.conversation._store.sessions:_MODEL_CONFIG_ROW_MISSING",
                )
                .await?,
        ) {
            return Ok(Val::None);
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    sql.get(),
                    if world.is_true(&params.get()).await? {
                        world
                            .call(&params.get(), "__call__", Args::new([merged.clone()]))
                            .await?
                    } else {
                        Val::tuple([merged.clone(), session_id.get()])
                    },
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.sessions:_merge_model_config_json`
fn merge_model_config_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let patch = locals.take("patch");
        let on_missing = locals.take("on_missing");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT model_config FROM sessions WHERE id = ?"),
                            Val::tuple([session_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none() {
            if equal(world, &on_missing, &text("raise")).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_1 = String::new();
                            shown_1.push_str("Session not found: ");
                            shown_1 += &shown(world, &session_id, ' ', "").await?;
                            Val::from(shown_1)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            return world
                .look_up(
                    "persistence.sqlite.conversation._store.sessions:_MODEL_CONFIG_ROW_MISSING",
                )
                .await;
        }
        let config = call(
            world,
            "persistence.sqlite.conversation._store.sessions:_parse_model_config",
            Args::new([item(world, &row, &Val::Int(0)).await?]),
        )
        .await?;
        let mut each_2 =
            Each::of(world, &world.call(&patch, "items", Args::default()).await?).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let key = part_4;
            let value = part_5;
            if value.is_none() {
                world
                    .call(&config, "pop", Args::new([key.clone(), Val::None]))
                    .await?;
            } else {
                put_item(world, &config, &key, value.clone()).await?;
            }
        }
        Ok(if world.is_true(&config).await? {
            call(world, "json:dumps", Args::new([config.clone()])).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation._store.sessions:patch_session_model_config`
fn patch_session_model_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let patch = locals.take("patch");
        if !world.is_true(&session_id).await? || !world.is_true(&patch).await? {
            return Ok(Val::None);
        }
        call(
            world,
            "persistence.sqlite.conversation._store.sessions:_write_model_config_patch",
            Args::new([holder.clone(), session_id.clone(), patch.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.sessions:get_session_model_config_value`
fn get_session_model_config_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let key = locals.take("key");
        let default = locals.take("default");
        let session = {
            let first_1 = call(
                world,
                "persistence.sqlite.conversation._store.sessions:get_session",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        world
            .call(
                &call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:_parse_model_config",
                    Args::new([world
                        .call(&session, "get", Args::new([text("model_config")]))
                        .await?]),
                )
                .await?,
                "get",
                Args::new([key.clone(), default.clone()]),
            )
            .await
    })
}

/// `persistence.sqlite.conversation._store.sessions:update_session_runtime_lock`
fn update_session_runtime_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.shared("session_id");
        let model = locals.shared("model");
        let provider = locals.take("provider");
        let model_options = locals.take("model_options");
        let route_source = locals.take("route_source");
        let confirmed = locals.take("confirmed");
        let lock = {
            let new_1 = NewDict::default();
            new_1.put(text("provider"), {
                let first_2 = provider.clone();
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("")
                }
            });
            new_1.put(text("model"), {
                let first_3 = model.get();
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    text("")
                }
            });
            new_1.put(text("model_options"), {
                let first_4 = model_options.clone();
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    NewDict::default().done()
                }
            });
            new_1.put(text("route_source"), {
                let first_5 = route_source.clone();
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    text("")
                }
            });
            new_1.put(
                text("confirmed"),
                call(world, "builtins:bool", Args::new([confirmed.clone()])).await?,
            );
            new_1.put(
                text("updated_at"),
                call(world, "time:time", Args::default()).await?,
            );
            new_1.done()
        };
        call(world, "persistence.sqlite.conversation._store.sessions:_write_model_config_patch", Args::new([holder.clone(), session_id.get(), { let new_6 = NewDict::default();
new_6.put(text("browser_model_lock"), lock.clone());
new_6.done() }, text("UPDATE sessions SET\n                   model_config = ?,\n                   model = COALESCE(?, model)\n                   WHERE id = ?"), world.closure("persistence.sqlite.conversation._store.sessions:update_session_runtime_lock.<locals>.<lambda>", &[], update_session_runtime_lock_lambda, vec![Param { name: "merged", kind: "", default: None }], &[("model", &model), ("session_id", &session_id)])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.sessions:update_session_runtime_lock.<locals>.<lambda>`
fn update_session_runtime_lock_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let merged = locals.take("merged");
        let model = locals.shared("model");
        let session_id = locals.shared("session_id");
        Ok(Val::tuple([merged.clone(), model.get(), session_id.get()]))
    })
}

/// `persistence.sqlite.conversation._store.sessions:set_session_yolo`
fn set_session_yolo(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let enabled = locals.take("enabled");
        if !world.is_true(&session_id).await? {
            return Ok(Val::None);
        }
        call(
            world,
            "persistence.sqlite.conversation._store.sessions:_write_model_config_patch",
            Args::new([holder.clone(), session_id.clone(), {
                let new_1 = NewDict::default();
                new_1.put(
                    text("yolo_mode"),
                    call(world, "builtins:bool", Args::new([enabled.clone()])).await?,
                );
                new_1.done()
            }]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.sessions:session_yolo_enabled`
fn session_yolo_enabled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_meta = locals.take("session_meta");
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.sessions:_parse_model_config",
                        Args::new([world
                            .call(
                                &{
                                    let first_1 = session_meta.clone();
                                    if world.is_true(&first_1).await? {
                                        first_1
                                    } else {
                                        NewDict::default().done()
                                    }
                                },
                                "get",
                                Args::new([text("model_config")]),
                            )
                            .await?]),
                    )
                    .await?,
                    "get",
                    Args::new([text("yolo_mode")]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.sessions:get_session`
fn get_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        world
            .call(&holder, "flush_for_read", Args::default())
            .await?;
        let row = world.call(&holder, "_read_one", Args::new([text("SELECT s.*, COALESCE(sp.prompt, s.system_prompt) AS _system_prompt_resolved, COALESCE(tp.prompt, s.tool_names) AS _tool_names_resolved FROM sessions s LEFT JOIN system_prompts sp ON sp.hash = s.system_prompt_hash LEFT JOIN system_prompts tp ON tp.hash = s.tool_names WHERE s.id = ?"), Val::tuple([session_id.clone()])])).await?;
        Ok(if world.is_true(&row).await? {
            call(
                world,
                "persistence.sqlite.conversation._store.sessions:_session_row_dict",
                Args::new([row.clone()]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation._store.sessions:get_session_list_row`
fn get_session_list_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let row = world.call(&holder, "_read_one", Args::new([text("SELECT id, source, title, started_at, ended_at, message_count, model, hidden, archived FROM sessions WHERE id = ?"), Val::tuple([session_id.clone()])])).await?;
        Ok(if world.is_true(&row).await? {
            call(world, "builtins:dict", Args::new([row.clone()])).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation._store.sessions:get_recent_session_model_route`
fn get_recent_session_model_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        world
            .call(&holder, "flush_for_read", Args::default())
            .await?;
        let row = world.call(&holder, "_read_one", Args::new([text("SELECT model, billing_provider, billing_base_url, billing_mode,\n                      api_call_count\n                 FROM session_model_usage\n                WHERE session_id = ?\n                  AND task = ''\n                  AND model <> 'unknown'\n                  AND billing_provider <> ''\n                ORDER BY last_seen DESC, rowid DESC\n                LIMIT 1"), Val::tuple([session_id.clone()])])).await?;
        Ok(if world.is_true(&row).await? {
            call(world, "builtins:dict", Args::new([row.clone()])).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation._store.sessions:resolve_session_id`
fn resolve_session_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id_or_prefix = locals.take("session_id_or_prefix");
        let exact = call(
            world,
            "persistence.sqlite.conversation._store.sessions:get_session",
            Args::new([holder.clone(), session_id_or_prefix.clone()]),
        )
        .await?;
        if world.is_true(&exact).await? {
            return item(world, &exact, &text("id")).await;
        }
        let matches = world.call(&holder, "_read_all", Args::new([text("SELECT id FROM sessions WHERE id LIKE ? ESCAPE '\\' ORDER BY started_at DESC LIMIT 2"), Val::tuple([{ let mut shown_1 = String::new();
shown_1 += &shown(world, &call(world, "persistence.sqlite.conversation._store.sessions:_escape_like", Args::new([session_id_or_prefix.clone()])).await?, ' ', "").await?;
shown_1.push_str("%");
Val::from(shown_1) }])])).await?;
        Ok(
            if equal(
                world,
                &call(world, "builtins:len", Args::new([matches.clone()])).await?,
                &Val::Int(1),
            )
            .await?
            {
                item(
                    world,
                    &item(world, &matches, &Val::Int(0)).await?,
                    &text("id"),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.conversation._store.sessions:backfill_null_session_profiles`
fn backfill_null_session_profiles(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let profile_name = locals.take("profile_name");
        let stamp = world
            .call(
                &{
                    let first_1 = profile_name.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&stamp).await? {
            return Ok(Val::Int(0));
        }
        call(world, "builtins:int", Args::new([{ let first_2 = world.call(&holder, "_write_rowcount", Args::new([text("UPDATE sessions\n               SET profile_name = ?\n             WHERE profile_name IS NULL OR TRIM(profile_name) = ''"), Val::tuple([stamp.clone()])])).await?;
if world.is_true(&first_2).await? { first_2 } else { Val::Int(0) } }])).await
    })
}

/// `persistence.sqlite.conversation._store.sessions:backfill_acp_session_cwd`
fn backfill_acp_session_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        call(world, "builtins:int", Args::new([{ let first_1 = world.call(&holder, "_write_rowcount", Args::new([text("UPDATE sessions\n                  SET cwd = json_extract(model_config, '$.cwd')\n                WHERE source = 'acp'\n                  AND COALESCE(cwd, '') = ''\n                  AND json_valid(model_config)\n                  AND COALESCE(json_extract(model_config, '$.cwd'), '') != ''"), Val::tuple([])])).await?;
if world.is_true(&first_1).await? { first_1 } else { Val::Int(0) } }])).await
    })
}

/// `persistence.sqlite.conversation._store.sessions:_set_lineage_column`
fn set_lineage_column(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let column = locals.shared("column");
        let session_id = locals.shared("session_id");
        let value = locals.shared("value");
        let extra_set_sql = locals.shared("extra_set_sql");
        call(world, "builtins:bool", Args::new([world.call(&holder.get(), "_execute_write", Args::new([world.closure("persistence.sqlite.conversation._store.sessions:_set_lineage_column.<locals>.<lambda>", &[], set_lineage_column_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("column", &column), ("extra_set_sql", &extra_set_sql), ("holder", &holder), ("session_id", &session_id), ("value", &value)])])).await?])).await
    })
}

/// `persistence.sqlite.conversation._store.sessions:_set_lineage_column.<locals>.<lambda>`
fn set_lineage_column_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let column = locals.shared("column");
        let extra_set_sql = locals.shared("extra_set_sql");
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let value = locals.shared("value");
        Ok(call(
            world,
            "persistence.sqlite.conversation._store.sessions:_set_lineage_column_in_transaction",
            Args::new([
                holder.get(),
                conn.clone(),
                column.get(),
                session_id.get(),
                value.get(),
            ])
            .with("extra_set_sql", extra_set_sql.get()),
        )
        .await?)
    })
}

/// `persistence.sqlite.conversation._store.sessions:_set_lineage_column_in_transaction`
fn set_lineage_column_in_transaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let column = locals.take("column");
        let session_id = locals.take("session_id");
        let value = locals.take("value");
        let mut extra_set_sql = locals.take("extra_set_sql");
        if (equal(world, &column, &text("archived")).await?)
            && !world.is_true(&extra_set_sql).await?
        {
            extra_set_sql = text(", auto_archived = 0");
        }
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([op(world, Op::Add, &world.look_up("persistence.sqlite.conversation._store.sessions:_LINEAGE_CTE_SQL").await?, &{ let mut shown_4 = String::new();
shown_4.push_str("\n            UPDATE sessions\n            SET ");
shown_4 += &shown(world, &column, ' ', "").await?;
shown_4.push_str(" = ?");
shown_4 += &shown(world, &extra_set_sql, ' ', "").await?;
shown_4.push_str("\n            WHERE id IN (SELECT id FROM lineage)\n            RETURNING id\n            ");
Val::from(shown_4) }).await?, Val::tuple([session_id.clone(), session_id.clone(), value.clone()])])).await?, "fetchall", Args::default()).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(item(world, &row, &Val::Int(0)).await?);
            }
            all_1
        }))
    })
}

/// `persistence.sqlite.conversation._store.sessions:set_session_archived`
fn set_session_archived(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let archived = locals.shared("archived");
        let notify = locals.take("notify");
        let retire_canonical_bot_chat_in_transaction = Shared::of(world.look_up("persistence.sqlite.conversation._store.titles:_retire_canonical_bot_chat_in_transaction").await?);
        let do_ = world.closure(
            "persistence.sqlite.conversation._store.sessions:set_session_archived.<locals>._do",
            &[],
            set_session_archived_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                (
                    "_retire_canonical_bot_chat_in_transaction",
                    &retire_canonical_bot_chat_in_transaction,
                ),
                ("archived", &archived),
                ("holder", &holder),
                ("session_id", &session_id),
            ],
        );
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(&holder.get(), "_execute_write", Args::new([do_.clone()]))
                .await?,
        )
        .await?;
        let ids = part_1;
        let newly_archived = part_2;
        Ok(Val::tuple([
            call(world, "builtins:bool", Args::new([ids.clone()])).await?,
            if world.is_true(&newly_archived).await? && world.is_true(&notify).await? {
                call(world, "builtins:tuple", Args::new([ids.clone()])).await?
            } else {
                Val::tuple([])
            },
        ]))
    })
}

/// `persistence.sqlite.conversation._store.sessions:set_session_archived.<locals>._do`
fn set_session_archived_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let retire_canonical_bot_chat_in_transaction =
            locals.shared("_retire_canonical_bot_chat_in_transaction");
        let archived = locals.shared("archived");
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT archived FROM sessions WHERE id = ?"),
                            Val::tuple([session_id.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        let ids = call(
            world,
            "persistence.sqlite.conversation._store.sessions:_set_lineage_column_in_transaction",
            Args::new([
                holder.get(),
                conn.clone(),
                text("archived"),
                session_id.get(),
                call(world, "builtins:int", Args::new([archived.get()])).await?,
            ])
            .with("extra_set_sql", text(", auto_archived = 0")),
        )
        .await?;
        if world.is_true(&archived.get()).await? && world.is_true(&ids).await? {
            world
                .call(
                    &retire_canonical_bot_chat_in_transaction.get(),
                    "__call__",
                    Args::new([holder.get(), conn.clone(), session_id.get()]),
                )
                .await?;
        }
        Ok(Val::tuple([
            ids.clone(),
            call(
                world,
                "builtins:bool",
                Args::new([{
                    let first_3 = archived.get();
                    if world.is_true(&first_3).await? {
                        {
                            let first_2 = ids.clone();
                            if world.is_true(&first_2).await? {
                                {
                                    let first_1 = Val::Bool(!row.is_none());
                                    if world.is_true(&first_1).await? {
                                        Val::Bool(
                                            !(world
                                                .is_true(&item(world, &row, &Val::Int(0)).await?)
                                                .await?),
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
                }]),
            )
            .await?,
        ]))
    })
}

/// `persistence.sqlite.conversation._store.sessions:_auto_archive_lineage`
fn auto_archive_lineage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        call(
            world,
            "persistence.sqlite.conversation._store.sessions:_set_lineage_column",
            Args::new([
                holder.clone(),
                text("archived"),
                session_id.clone(),
                Val::Int(1),
            ])
            .with(
                "extra_set_sql",
                text(", auto_archived = CASE WHEN archived = 0 THEN 1 ELSE auto_archived END"),
            ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.sessions:_unarchive_auto_archived_lineage`
fn unarchive_auto_archived_lineage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let params = Val::tuple([session_id.clone(), session_id.clone()]);
        let manual = world.call(&world.call(&conn, "execute", Args::new([op(world, Op::Add, &world.look_up("persistence.sqlite.conversation._store.sessions:_LINEAGE_CTE_SQL").await?, &text("\n            SELECT 1 FROM sessions\n            WHERE id IN (SELECT id FROM lineage) AND archived <> 0 AND COALESCE(auto_archived, 0) = 0\n            LIMIT 1\n            ")).await?, params.clone()])).await?, "fetchone", Args::default()).await?;
        if !manual.is_none() {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(ordered(world, &world.get(&world.call(&conn, "execute", Args::new([op(world, Op::Add, &world.look_up("persistence.sqlite.conversation._store.sessions:_LINEAGE_CTE_SQL").await?, &text("\n            UPDATE sessions SET archived = 0, auto_archived = 0\n            WHERE id IN (SELECT id FROM lineage) AND archived <> 0\n            ")).await?, params.clone()])).await?, "rowcount").await?, &Val::Int(0), std::cmp::Ordering::is_gt).await?))
    })
}

/// `persistence.sqlite.conversation._store.sessions:unarchive_recoverable_session`
fn unarchive_recoverable_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        if !world.is_true(&session_id).await? {
            return Ok(Val::Bool(false));
        }
        let mut row = Val::None;
        let mut done_1 = block(async {
            row = call(
                world,
                "persistence.sqlite.conversation._store.sessions:get_session",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        if !world.is_true(&row).await?
            || !(world
                .is_true(
                    &world
                        .call(&row, "get", Args::new([text("archived")]))
                        .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut tip = row.clone();
        let mut done_3 = block(async {
            let tip_id = {
                let first_4 = call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:get_compression_tip",
                    Args::new([holder.clone(), session_id.clone()]),
                )
                .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    session_id.clone()
                }
            };
            if !equal(world, &tip_id, &session_id).await? {
                tip = {
                    let first_5 = call(
                        world,
                        "persistence.sqlite.conversation._store.sessions:get_session",
                        Args::new([holder.clone(), tip_id.clone()]),
                    )
                    .await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        row.clone()
                    }
                };
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_3 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_3 = block(async { Ok(Flow::Next) }).await;
            }
        }
        done_3?;
        if !contains(
            world,
            &world
                .look_up("persistence.sqlite.conversation._store.sessions:RECOVERABLE_END_REASONS")
                .await?,
            &{
                let first_7 = world
                    .call(&tip, "get", Args::new([text("end_reason")]))
                    .await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    text("")
                }
            },
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        if !(world
            .is_true(
                &item(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.sessions:set_session_archived",
                        Args::new([holder.clone(), session_id.clone(), Val::Bool(false)]),
                    )
                    .await?,
                    &Val::Int(0),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        world
            .call(
                &holder,
                "_write_sql",
                Args::new([
                    text("UPDATE sessions SET ended_at = NULL, end_reason = NULL WHERE id = ?"),
                    Val::tuple([item(world, &tip, &text("id")).await?]),
                ]),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.conversation._store.sessions:set_session_pinned`
fn set_session_pinned(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let pinned = locals.take("pinned");
        let result = call(
            world,
            "persistence.sqlite.conversation._store.sessions:_set_lineage_column",
            Args::new([
                holder.clone(),
                text("pinned"),
                session_id.clone(),
                call(world, "builtins:int", Args::new([pinned.clone()])).await?,
            ]),
        )
        .await?;
        if world.is_true(&pinned).await? {
            let row = call(
                world,
                "persistence.sqlite.conversation._store.sessions:get_session",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
            let is_canonical_bot_chat = {
                let first_3 = call(world, "builtins:bool", Args::new([row.clone()])).await?;
                if world.is_true(&first_3).await? {
                    {
                        let first_2 = call(
                            world,
                            "builtins:bool",
                            Args::new([world
                                .call(&row, "get", Args::new([text("hidden")]))
                                .await?]),
                        )
                        .await?;
                        if world.is_true(&first_2).await? {
                            Val::Bool(equal(world, &{ let first_1 = world.call(&row, "get", Args::new([text("title")])).await?;
if world.is_true(&first_1).await? { first_1 } else { text("") } }, &world.look_up("persistence.sqlite.conversation._store.sessions:CANONICAL_BOT_CHAT_TITLE").await?).await?)
                        } else {
                            first_2
                        }
                    }
                } else {
                    first_3
                }
            };
            if !world.is_true(&is_canonical_bot_chat).await? {
                call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:_set_lineage_column",
                    Args::new([
                        holder.clone(),
                        text("hidden"),
                        session_id.clone(),
                        Val::Int(0),
                    ]),
                )
                .await?;
            }
        }
        Ok(result.clone())
    })
}

/// `persistence.sqlite.conversation._store.sessions:set_session_hidden`
fn set_session_hidden(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let hidden = locals.take("hidden");
        call(
            world,
            "persistence.sqlite.conversation._store.sessions:_set_lineage_column",
            Args::new([
                holder.clone(),
                text("hidden"),
                session_id.clone(),
                call(world, "builtins:int", Args::new([hidden.clone()])).await?,
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.sessions:set_session_read`
fn set_session_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let read = locals.take("read");
        call(
            world,
            "persistence.sqlite.conversation._store.sessions:_set_lineage_column",
            Args::new([
                holder.clone(),
                text("last_read_at"),
                session_id.clone(),
                if world.is_true(&read).await? {
                    call(world, "time:time", Args::default()).await?
                } else {
                    Val::Float(0.0)
                },
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.sessions:session_unread`
fn session_unread(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_row = locals.take("session_row");
        let last_read = world
            .call(&session_row, "get", Args::new([text("last_read_at")]))
            .await?;
        if last_read.is_none() {
            return Ok(Val::Bool(false));
        }
        let last_active = {
            let first_1 = world
                .call(&session_row, "get", Args::new([text("last_active")]))
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(&session_row, "get", Args::new([text("started_at")]))
                    .await?
            }
        };
        Ok(Val::Bool(
            ordered(
                world,
                &call(
                    world,
                    "builtins:float",
                    Args::new([{
                        let first_2 = last_active.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            Val::Int(0)
                        }
                    }]),
                )
                .await?,
                &call(world, "builtins:float", Args::new([last_read.clone()])).await?,
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite.conversation._store.sessions:_chain_search_where`
fn chain_search_where(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let where_sql = locals.take("where_sql");
        let id_needle = locals.take("id_needle");
        let search_needle = locals.take("search_needle");
        let params = list(vec![]);
        let clauses = list(vec![]);
        let like = world.closure(
            "persistence.sqlite.conversation._store.sessions:_chain_search_where.<locals>.like",
            &[],
            chain_search_where_like,
            vec![Param {
                name: "needle",
                kind: "",
                default: None,
            }],
            &[],
        );
        if world.is_true(&id_needle).await? {
            world.call(&clauses, "append", Args::new([text("EXISTS (SELECT 1 FROM chain cq        WHERE cq.root_id = s.id          AND LOWER(cq.cur_id) LIKE ? ESCAPE '\\')")])).await?;
            world
                .call(
                    &params,
                    "append",
                    Args::new([world
                        .call(&like, "__call__", Args::new([id_needle.clone()]))
                        .await?]),
                )
                .await?;
        }
        if world.is_true(&search_needle).await? {
            let compact_needle = call(
                world,
                "re:sub",
                Args::new([text("[\\W_]+"), text(""), search_needle.clone()]),
            )
            .await?;
            let mut search_clause = text(
                "EXISTS (SELECT 1 FROM chain cq JOIN sessions cs ON cs.id = cq.cur_id WHERE cq.root_id = s.id AND (LOWER(COALESCE(cs.title, '')) LIKE ? ESCAPE '\\' OR LOWER(cq.cur_id) LIKE ? ESCAPE '\\'",
            );
            world
                .call(
                    &params,
                    "extend",
                    Args::new([op(
                        world,
                        Op::Mul,
                        &list(vec![
                            world
                                .call(&like, "__call__", Args::new([search_needle.clone()]))
                                .await?,
                        ]),
                        &Val::Int(2),
                    )
                    .await?]),
                )
                .await?;
            if world.is_true(&compact_needle).await? {
                search_clause = change(world, Op::Add, &search_clause, &text(" OR REPLACE(REPLACE(REPLACE(REPLACE(LOWER(COALESCE(cs.title, '')), '-', ''), '_', ''), '.', ''), ' ', '') LIKE ? ESCAPE '\\'")).await?;
                world
                    .call(
                        &params,
                        "append",
                        Args::new([world
                            .call(&like, "__call__", Args::new([compact_needle.clone()]))
                            .await?]),
                    )
                    .await?;
            }
            world
                .call(
                    &clauses,
                    "append",
                    Args::new([op(world, Op::Add, &search_clause, &text("))")).await?]),
                )
                .await?;
        }
        if !world.is_true(&clauses).await? {
            return Ok(Val::tuple([where_sql.clone(), params.clone()]));
        }
        let combined = world
            .call(&text(" AND "), "join", Args::new([clauses.clone()]))
            .await?;
        Ok(Val::tuple([
            if world.is_true(&where_sql).await? {
                {
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &where_sql, ' ', "").await?;
                    shown_1.push_str(" AND ");
                    shown_1 += &shown(world, &combined, ' ', "").await?;
                    Val::from(shown_1)
                }
            } else {
                {
                    let mut shown_2 = String::new();
                    shown_2.push_str("WHERE ");
                    shown_2 += &shown(world, &combined, ' ', "").await?;
                    Val::from(shown_2)
                }
            },
            params.clone(),
        ]))
    })
}

/// `persistence.sqlite.conversation._store.sessions:_chain_search_where.<locals>.like`
fn chain_search_where_like(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let needle = locals.take("needle");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("%");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:_escape_like",
                    Args::new([needle.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("%");
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite.conversation._store.sessions:list_recent_sessions_bounded`
fn list_recent_sessions_bounded(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let mut limit = locals.take("limit");
        let exclude_sources = locals.take("exclude_sources");
        let mut timeout_seconds = locals.take("timeout_seconds");
        let mut candidate_limit = locals.take("candidate_limit");
        let mut lineage_limit = locals.take("lineage_limit");
        limit = call(
            world,
            "builtins:max",
            Args::new([
                Val::Int(1),
                call(world, "builtins:int", Args::new([limit.clone()])).await?,
            ]),
        )
        .await?;
        timeout_seconds = call(
            world,
            "builtins:max",
            Args::new([
                Val::Float(0.0),
                call(
                    world,
                    "builtins:float",
                    Args::new([timeout_seconds.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        if candidate_limit.is_none() {
            candidate_limit = call(
                world,
                "builtins:max",
                Args::new([
                    Val::Int(128),
                    op(world, Op::Mul, &limit, &Val::Int(8)).await?,
                ]),
            )
            .await?;
        }
        candidate_limit = call(
            world,
            "builtins:max",
            Args::new([
                limit.clone(),
                call(
                    world,
                    "builtins:min",
                    Args::new([
                        call(world, "builtins:int", Args::new([candidate_limit.clone()])).await?,
                        Val::Int(2048),
                    ]),
                )
                .await?,
            ]),
        )
        .await?;
        if lineage_limit.is_none() {
            lineage_limit = call(
                world,
                "builtins:min",
                Args::new([
                    Val::Int(8192),
                    op(world, Op::Mul, &candidate_limit, &Val::Int(8)).await?,
                ]),
            )
            .await?;
        }
        lineage_limit = call(
            world,
            "builtins:max",
            Args::new([
                candidate_limit.clone(),
                call(
                    world,
                    "builtins:min",
                    Args::new([
                        call(world, "builtins:int", Args::new([lineage_limit.clone()])).await?,
                        Val::Int(8192),
                    ]),
                )
                .await?,
            ]),
        )
        .await?;
        let candidate_clauses = list(vec![text("s.archived = 0"), text("s.hidden = 0"), {
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:_delegate_from_json",
                    Args::new([text("s.model_config")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" IS NULL");
            Val::from(shown_1)
        }]);
        let candidate_params = list(vec![]);
        if world.is_true(&exclude_sources).await? {
            let placeholders = world
                .call(
                    &text(","),
                    "join",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(world, &exclude_sources).await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let _unused = thing_4;
                            all_2.push(text("?"));
                        }
                        all_2
                    })]),
                )
                .await?;
            world
                .call(
                    &candidate_clauses,
                    "append",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("s.source NOT IN (");
                        shown_5 += &shown(world, &placeholders, ' ', "").await?;
                        shown_5.push_str(")");
                        Val::from(shown_5)
                    }]),
                )
                .await?;
            world
                .call(
                    &candidate_params,
                    "extend",
                    Args::new([exclude_sources.clone()]),
                )
                .await?;
        }
        let candidate_where = world
            .call(
                &text(" AND "),
                "join",
                Args::new([candidate_clauses.clone()]),
            )
            .await?;
        let compression_parent_edge = {
            let mut shown_6 = String::new();
            shown_6.push_str("\n            parent.end_reason = 'compression'\n            AND child.parent_session_id = parent.id\n            AND json_extract(\n                COALESCE(child.model_config, '{}'), '$._branched_from'\n            ) IS NULL\n            AND ");
            shown_6 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:_delegate_from_json",
                    Args::new([text("child.model_config")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_6.push_str(
                " IS NULL\n            AND COALESCE(child.source, '') != 'tool'\n        ",
            );
            Val::from(shown_6)
        };
        let query = {
            let mut shown_7 = String::new();
            shown_7.push_str("\n            WITH RECURSIVE\n            recent_candidates(id) AS (\n                SELECT s.id\n                FROM sessions s\n                WHERE ");
            shown_7 += &shown(world, &candidate_where, ' ', "").await?;
            shown_7.push_str("\n                ORDER BY COALESCE(s.last_activity_at, s.started_at) DESC,\n                         s.started_at DESC, s.id DESC\n                LIMIT ?\n            ),\n            ancestors(candidate_id, cur_id) AS (\n                SELECT id, id FROM recent_candidates\n                UNION\n                SELECT a.candidate_id, parent.id\n                FROM ancestors a\n                JOIN sessions child ON child.id = a.cur_id\n                JOIN sessions parent ON ");
            shown_7 += &shown(world, &compression_parent_edge, ' ', "").await?;
            shown_7.push_str("\n                LIMIT ?\n            ),\n            candidate_roots(root_id) AS (\n                SELECT DISTINCT a.cur_id\n                FROM ancestors a\n                JOIN sessions child ON child.id = a.cur_id\n                WHERE NOT EXISTS (\n                    SELECT 1\n                    FROM sessions parent\n                    WHERE ");
            shown_7 += &shown(world, &compression_parent_edge, ' ', "").await?;
            shown_7.push_str("\n                )\n            ),\n            chain(root_id, cur_id) AS (\n                SELECT root_id, root_id FROM candidate_roots\n                UNION\n                SELECT c.root_id, child.id\n                FROM chain c\n                JOIN sessions parent ON parent.id = c.cur_id\n                JOIN sessions child ON ");
            shown_7 += &shown(world, &compression_parent_edge, ' ', "").await?;
            shown_7.push_str("\n                LIMIT ?\n            ),\n            chain_rows AS (\n                SELECT\n                    c.root_id,\n                    c.cur_id,\n                    ");
            shown_7 += &shown(world, &call(world, "persistence.sqlite.conversation._store.sessions:_sql_session_last_active_by_id", Args::new([text("c.cur_id")])).await?, ' ', "").await?;
            shown_7.push_str(" AS activity,\n                    CASE WHEN EXISTS (\n                        SELECT 1\n                        FROM sessions parent\n                        JOIN sessions child ON ");
            shown_7 += &shown(world, &compression_parent_edge, ' ', "").await?;
            shown_7.push_str("\n                        WHERE parent.id = c.cur_id\n                    ) THEN 0 ELSE 1 END AS is_tip\n                FROM chain c\n            ),\n            ranked_tips AS (\n                SELECT root_id, cur_id, activity,\n                       ROW_NUMBER() OVER (\n                           PARTITION BY root_id\n                           ORDER BY activity DESC, cur_id DESC\n                       ) AS rank_in_root\n                FROM chain_rows\n                WHERE is_tip = 1\n            )\n            SELECT\n                tip.id,\n                tip.source,\n                tip.model,\n                COALESCE(tip.title, s.title) AS title,\n                s.started_at AS started_at,\n                tip.ended_at,\n                tip.end_reason,\n                tip.message_count,\n                tip.tool_call_count,\n                rt.activity AS last_active,\n                ");
            shown_7 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:_sql_preview_raw",
                    Args::new([text("tip.id")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_7.push_str(",\n                CASE WHEN s.id != tip.id THEN s.id ELSE NULL END\n                    AS _lineage_root_id\n            FROM ranked_tips rt\n            JOIN sessions s ON s.id = rt.root_id\n            JOIN sessions tip ON tip.id = rt.cur_id\n            WHERE rt.rank_in_root = 1\n              AND s.archived = 0\n              AND s.hidden = 0\n              AND ");
            shown_7 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite.conversation._store.sessions:_LISTABLE_CHILD_SQL")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_7.push_str("\n              AND ");
            shown_7 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:_delegate_from_json",
                    Args::new([text("s.model_config")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_7.push_str(" IS NULL\n            ORDER BY rt.activity DESC, s.started_at DESC, tip.id DESC\n            LIMIT ?\n        ");
            Val::from(shown_7)
        };
        let params = op(
            world,
            Op::Add,
            &candidate_params,
            &list(vec![
                candidate_limit.clone(),
                lineage_limit.clone(),
                lineage_limit.clone(),
                limit.clone(),
            ]),
        )
        .await?;
        let deadline = Shared::of(
            op(
                world,
                Op::Add,
                &call(world, "time:monotonic", Args::default()).await?,
                &timeout_seconds,
            )
            .await?,
        );
        let interrupted_by_deadline = Shared::of(Val::Bool(false));
        let deadline_progress_handler = world.closure("persistence.sqlite.conversation._store.sessions:list_recent_sessions_bounded.<locals>._deadline_progress_handler", &[], list_recent_sessions_bounded_deadline_progress_handler, vec![], &[("deadline", &deadline), ("interrupted_by_deadline", &interrupted_by_deadline)]);
        let mut rows = Val::None;
        let mut done_8 = block(async {
            let scope_9 = world.call(&holder, "_read_ctx", Args::default()).await?;
            let entered_11 = enter(world, &scope_9).await?;
            let done_10 = block(async {
                let conn = entered_11;
                world
                    .call(
                        &conn,
                        "set_progress_handler",
                        Args::new([deadline_progress_handler.clone(), Val::Int(1000)]),
                    )
                    .await?;
                let done_12 = block(async {
                    rows = world
                        .call(
                            &world
                                .call(&conn, "execute", Args::new([query.clone(), params.clone()]))
                                .await?,
                            "fetchall",
                            Args::default(),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                block(async {
                    world
                        .call(
                            &conn,
                            "set_progress_handler",
                            Args::new([Val::None, Val::Int(0)]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await?;
                done_12?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_9, done_10).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_14) = &done_8 {
            let error_14 = error_14.clone();
            if takes(
                world,
                &error_14,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                let exc = Val::from(error_14.clone());
                done_8 = block(async {
                    if world.is_true(&interrupted_by_deadline.get()).await?
                        && (contains(
                            world,
                            &world
                                .call(
                                    &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                            &text("interrupt"),
                        )
                        .await?)
                    {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "builtins:TimeoutError",
                                Args::new([{
                                    let mut shown_15 = String::new();
                                    shown_15.push_str("recent-session browse exceeded ");
                                    shown_15 += &shown(world, &timeout_seconds, ' ', "g").await?;
                                    shown_15.push_str("s deadline");
                                    Val::from(shown_15)
                                }]),
                            )
                            .await?,
                            &exc,
                        )
                        .await);
                    }
                    return Err(error_14.clone());
                })
                .await;
            }
        }
        done_8?;
        let sessions = list(vec![]);
        let mut each_16 = Each::of(world, &rows).await?;
        while let Some(thing_17) = each_16.next(world).await? {
            let row = thing_17;
            let session = call(
                world,
                "persistence.sqlite.conversation._store.sessions:_session_row_dict",
                Args::new([row.clone()]),
            )
            .await?;
            put_item(
                world,
                &session,
                &text("preview"),
                call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:_shape_preview",
                    Args::new([world
                        .call(&session, "pop", Args::new([text("_preview_raw"), text("")]))
                        .await?]),
                )
                .await?,
            )
            .await?;
            put_item(
                world,
                &session,
                &text("unread"),
                call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:session_unread",
                    Args::new([session.clone()]),
                )
                .await?,
            )
            .await?;
            world
                .call(&sessions, "append", Args::new([session.clone()]))
                .await?;
        }
        Ok(sessions.clone())
    })
}

/// `persistence.sqlite.conversation._store.sessions:list_recent_sessions_bounded.<locals>._deadline_progress_handler`
fn list_recent_sessions_bounded_deadline_progress_handler(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let deadline = locals.shared("deadline");
        let _interrupted_by_deadline = locals.shared("interrupted_by_deadline");
        if ordered(
            world,
            &call(world, "time:monotonic", Args::default()).await?,
            &deadline.get(),
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            _interrupted_by_deadline.set(Val::Bool(true));
            return Ok(Val::Int(1));
        }
        Ok(Val::Int(0))
    })
}

/// `persistence.sqlite.conversation._store.sessions:_list_row`
fn list_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let s = call(
            world,
            "persistence.sqlite.conversation._store.sessions:_session_row_dict",
            Args::new([row.clone()]),
        )
        .await?;
        put_item(
            world,
            &s,
            &text("preview"),
            call(
                world,
                "persistence.sqlite.conversation._store.sessions:_shape_preview",
                Args::new([world
                    .call(&s, "pop", Args::new([text("_preview_raw"), text("")]))
                    .await?]),
            )
            .await?,
        )
        .await?;
        world
            .call(
                &s,
                "pop",
                Args::new([text("_effective_last_active"), Val::None]),
            )
            .await?;
        Ok(s.clone())
    })
}

/// `persistence.sqlite.conversation._store.sessions:list_sessions_rich`
fn list_sessions_rich(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let source = locals.take("source");
        let sources = locals.take("sources");
        let exclude_sources = locals.take("exclude_sources");
        let cwd_prefix = locals.take("cwd_prefix");
        let limit = locals.take("limit");
        let offset = locals.take("offset");
        let include_children = locals.take("include_children");
        let min_message_count = locals.take("min_message_count");
        let project_compression_tips = locals.take("project_compression_tips");
        let order_by_last_active = locals.take("order_by_last_active");
        let include_archived = locals.take("include_archived");
        let archived_only = locals.take("archived_only");
        let id_query = locals.take("id_query");
        let search_query = locals.take("search_query");
        let compact_rows = locals.take("compact_rows");
        let include_pinned = locals.take("include_pinned");
        let session_key = locals.take("session_key");
        let include_hidden = locals.take("include_hidden");
        let include_subagents = locals.take("include_subagents");
        let local_created_sources = locals.take("local_created_sources");
        let workspace_key = locals.take("workspace_key");
        let include_preview = locals.take("include_preview");
        world
            .call(&holder, "flush_for_read", Args::default())
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.sessions:_session_filter_where",
                Args::default()
                    .with(
                        "exclude_children",
                        Val::Bool(!world.is_true(&include_children).await?),
                    )
                    .with("source", source.clone())
                    .with("sources", sources.clone())
                    .with("session_key", session_key.clone())
                    .with("exclude_sources", exclude_sources.clone())
                    .with("cwd_prefix", cwd_prefix.clone())
                    .with("min_message_count", min_message_count.clone())
                    .with("archived_only", archived_only.clone())
                    .with("include_archived", include_archived.clone())
                    .with("include_subagents", include_subagents.clone())
                    .with("local_created_sources", local_created_sources.clone())
                    .with("workspace_key", workspace_key.clone())
                    .with("include_hidden", include_hidden.clone()),
            )
            .await?,
        )
        .await?;
        let where_clauses = part_1;
        let mut params = part_2;
        let mut heads = NewDict::default().done();
        let exclude_superseded_segments = world
            .look_up("persistence.sqlite.conversation._store.local:exclude_superseded_segments")
            .await?;
        if !world.is_true(&include_children).await? {
            heads = world
                .call(
                    &exclude_superseded_segments,
                    "__call__",
                    Args::new([holder.clone(), where_clauses.clone(), params.clone()]),
                )
                .await?;
        }
        let where_sql = call(
            world,
            "persistence.sqlite.conversation._store.sessions:_where_sql",
            Args::new([where_clauses.clone()]),
        )
        .await?;
        let preview_expr = if world.is_true(&include_preview).await? {
            call(
                world,
                "persistence.sqlite.conversation._store.sessions:_sql_preview_raw",
                Args::default(),
            )
            .await?
        } else {
            text("NULL AS _preview_raw")
        };
        let select_head = op(world, Op::Add, &op(world, Op::Add, &{ let mut shown_3 = String::new();
shown_3.push_str("SELECT ");
shown_3 += &shown(world, &if world.is_true(&compact_rows).await? { call(world, "persistence.sqlite.conversation._store.sessions:_compact_session_cols", Args::new([world.get(&holder, "db_path.parent").await?])).await? } else { text("s.*") }, ' ', "").await?;
Val::from(shown_3) }, &if world.is_true(&compact_rows).await? { text("") } else { text(", COALESCE(sp.prompt, s.system_prompt) AS _system_prompt_resolved") }).await?, &{ let mut shown_4 = String::new();
shown_4.push_str(",\n                    ");
shown_4 += &shown(world, &preview_expr, ' ', "").await?;
shown_4.push_str(",\n                    ");
Val::from(shown_4) }).await?;
        let prompt_join = if world.is_true(&compact_rows).await? {
            text("")
        } else {
            text("LEFT JOIN system_prompts sp ON sp.hash = s.system_prompt_hash")
        };
        let from_sessions = {
            let mut shown_5 = String::new();
            shown_5.push_str("FROM sessions s\n                ");
            shown_5 += &shown(world, &prompt_join, ' ', "").await?;
            Val::from(shown_5)
        };
        let mut query = Val::None;
        if world.is_true(&order_by_last_active).await? {
            let id_needle = world
                .call(
                    &world
                        .call(
                            &{
                                let first_6 = id_query.clone();
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    text("")
                                }
                            },
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?;
            let search_needle = world
                .call(
                    &world
                        .call(
                            &{
                                let first_7 = search_query.clone();
                                if world.is_true(&first_7).await? {
                                    first_7
                                } else {
                                    text("")
                                }
                            },
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?;
            let seed_where = if world.is_true(&id_needle).await?
                || world.is_true(&search_needle).await?
            {
                where_sql.clone()
            } else {
                call(world, "persistence.sqlite.conversation._store.sessions:_where_sql", Args::new([op(world, Op::Add, &where_clauses, &list(vec![text("EXISTS (SELECT 1 FROM sessions _seed_c WHERE _seed_c.parent_session_id = s.id)")])).await?])).await?
            };
            let [part_8, part_9] = unpack(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:_chain_search_where",
                    Args::new([where_sql.clone(), id_needle.clone(), search_needle.clone()]),
                )
                .await?,
            )
            .await?;
            let outer_where = part_8;
            let id_params = part_9;
            query = {
                let mut shown_10 = String::new();
                shown_10.push_str("\n                WITH RECURSIVE chain(root_id, cur_id) AS (\n                    SELECT s.id, s.id FROM sessions s ");
                shown_10 += &shown(world, &seed_where, ' ', "").await?;
                shown_10.push_str("\n                    UNION ALL\n                    SELECT c.root_id, child.id\n                    FROM chain c\n                    JOIN sessions parent ON parent.id = c.cur_id\n                    JOIN sessions child ON child.parent_session_id = c.cur_id\n                    WHERE parent.end_reason = 'compression'\n                      AND ");
                shown_10 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.sessions:_sql_json_extract",
                        Args::new([text("child.model_config"), text("$._branched_from")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_10.push_str(" IS NULL\n                      AND ");
                shown_10 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.sessions:_sql_json_extract",
                        Args::new([text("child.model_config"), text("$._delegate_from")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_10.push_str(" IS NULL\n                      AND NOT (");
                shown_10 += &shown(world, &world.call(&world.look_up("persistence.sqlite.conversation._store.sessions:_RESET_CHILD_SQL").await?, "format", Args::default().with("a", text("child"))).await?, ' ', "").await?;
                shown_10.push_str(")\n                      AND COALESCE(child.source, '') != 'tool'\n                      ");
                shown_10 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.sessions:_SUBAGENT_CHILD_CLAUSE").await?, ' ', "").await?;
                shown_10.push_str("\n                ),\n                chain_max AS (\n                    SELECT\n                        root_id,\n                        MAX(");
                shown_10 += &shown(world, &call(world, "persistence.sqlite.conversation._store.sessions:_sql_session_last_active_by_id", Args::new([text("cur_id")])).await?, ' ', "").await?;
                shown_10.push_str(") AS effective_last_active\n                    FROM chain\n                    GROUP BY root_id\n                ),\n                page AS (\n                    SELECT s.id AS page_id,\n                        COALESCE(cm.effective_last_active, ");
                shown_10 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.sessions:_sql_session_last_active",
                        Args::new([text("s")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_10.push_str(",\n                                 ");
                shown_10 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.sessions:_sql_in_window",
                        Args::new([text("s.started_at")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_10.push_str(") AS effective_last_active\n                    FROM sessions s\n                    LEFT JOIN chain_max cm ON cm.root_id = s.id\n                    ");
                shown_10 += &shown(world, &outer_where, ' ', "").await?;
                shown_10.push_str("\n                    ORDER BY effective_last_active DESC, s.started_at DESC, s.id DESC\n                    LIMIT ? OFFSET ?\n                )\n                ");
                shown_10 += &shown(world, &select_head, ' ', "").await?;
                shown_10 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.sessions:_sql_session_last_active",
                        Args::new([text("s")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_10.push_str(" AS last_active,\n                    page.effective_last_active AS _effective_last_active\n                FROM page\n                JOIN sessions s ON s.id = page.page_id\n                ");
                shown_10 += &shown(world, &prompt_join, ' ', "").await?;
                shown_10.push_str("\n                ORDER BY _effective_last_active DESC, s.started_at DESC, s.id DESC\n            ");
                Val::from(shown_10)
            };
            params = op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &op(world, Op::Add, &params, &params).await?,
                    &id_params,
                )
                .await?,
                &list(vec![limit.clone(), offset.clone()]),
            )
            .await?;
        } else {
            query = {
                let mut shown_11 = String::new();
                shown_11.push_str("\n                ");
                shown_11 += &shown(world, &select_head, ' ', "").await?;
                shown_11 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.sessions:_sql_session_last_active",
                        Args::new([text("s")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_11.push_str(" AS last_active\n                ");
                shown_11 += &shown(world, &from_sessions, ' ', "").await?;
                shown_11.push_str("\n                ");
                shown_11 += &shown(world, &where_sql, ' ', "").await?;
                shown_11.push_str("\n                ORDER BY s.started_at DESC\n                LIMIT ? OFFSET ?\n            ");
                Val::from(shown_11)
            };
            world
                .call(
                    &params,
                    "extend",
                    Args::new([list(vec![limit.clone(), offset.clone()])]),
                )
                .await?;
        }
        let mut rows = Val::None;
        let mut done_12 = block(async {
            rows = world
                .call(
                    &holder,
                    "_read_all",
                    Args::new([query.clone(), params.clone()]),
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
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                let exc = Val::from(error_13.clone());
                done_12 = block(async {
if !world.is_true(&order_by_last_active).await? || (!contains(world, &call(world, "builtins:str", Args::new([exc.clone()])).await?, &text("no such column: parent.created_source")).await?) {
return Err(error_13.clone());
}
rows = world.call(&holder, "_read_all", Args::new([world.call(&query, "replace", Args::new([world.look_up("persistence.sqlite.conversation._store.sessions:_SUBAGENT_CHILD_CLAUSE").await?, text("")])).await?, params.clone()])).await?;
Ok(Flow::Next)
}).await;
            }
        }
        done_12?;
        let mut sessions = list({
            let mut all_14 = Vec::new();
            let mut each_15 = Each::of(world, &rows).await?;
            while let Some(thing_16) = each_15.next(world).await? {
                let row_2 = thing_16;
                all_14.push(
                    call(
                        world,
                        "persistence.sqlite.conversation._store.sessions:_list_row",
                        Args::new([row_2.clone()]),
                    )
                    .await?,
                );
            }
            all_14
        });
        let mut s = Val::None;
        if world.is_true(&include_pinned).await? {
            let seen_ids = set(world, {
                let mut all_17 = Vec::new();
                let mut each_18 = Each::of(world, &sessions).await?;
                while let Some(thing_19) = each_18.next(world).await? {
                    let s_2 = thing_19;
                    all_17.push(item(world, &s_2, &text("id")).await?);
                }
                all_17
            })
            .await?;
            let [part_21, part_22] = unpack(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:_session_filter_where",
                    Args::default()
                        .with(
                            "exclude_children",
                            Val::Bool(!world.is_true(&include_children).await?),
                        )
                        .with("source", source.clone())
                        .with("sources", sources.clone())
                        .with("session_key", session_key.clone())
                        .with("exclude_sources", exclude_sources.clone())
                        .with("cwd_prefix", cwd_prefix.clone())
                        .with("min_message_count", min_message_count.clone())
                        .with("archived_only", Val::Bool(false))
                        .with("include_archived", Val::Bool(true))
                        .with("include_subagents", include_subagents.clone())
                        .with("local_created_sources", local_created_sources.clone())
                        .with("workspace_key", workspace_key.clone())
                        .with("include_hidden", {
                            let first_20 = include_hidden.clone();
                            if world.is_true(&first_20).await? {
                                first_20
                            } else {
                                archived_only.clone()
                            }
                        }),
                )
                .await?,
            )
            .await?;
            let pinned_clauses = part_21;
            let pinned_params = part_22;
            if world.is_true(&heads).await? {
                world
                    .call(
                        &exclude_superseded_segments,
                        "__call__",
                        Args::new([
                            holder.clone(),
                            pinned_clauses.clone(),
                            pinned_params.clone(),
                        ]),
                    )
                    .await?;
            }
            world
                .call(&pinned_clauses, "append", Args::new([text("s.pinned = 1")]))
                .await?;
            let pinned_where = call(
                world,
                "persistence.sqlite.conversation._store.sessions:_where_sql",
                Args::new([pinned_clauses.clone()]),
            )
            .await?;
            let pinned_query = {
                let mut shown_23 = String::new();
                shown_23.push_str("\n                ");
                shown_23 += &shown(world, &select_head, ' ', "").await?;
                shown_23 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.sessions:_sql_session_last_active",
                        Args::new([text("s")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_23.push_str(" AS last_active\n                ");
                shown_23 += &shown(world, &from_sessions, ' ', "").await?;
                shown_23.push_str("\n                ");
                shown_23 += &shown(world, &pinned_where, ' ', "").await?;
                shown_23.push_str("\n                ORDER BY s.started_at DESC\n            ");
                Val::from(shown_23)
            };
            let mut each_24 = Each::of(
                world,
                &world
                    .call(
                        &holder,
                        "_read_all",
                        Args::new([pinned_query.clone(), pinned_params.clone()]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_25) = each_24.next(world).await? {
                let row = thing_25;
                s = call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:_list_row",
                    Args::new([row.clone()]),
                )
                .await?;
                if !contains(world, &seen_ids, &item(world, &s, &text("id")).await?).await? {
                    world
                        .call(
                            &seen_ids,
                            "add",
                            Args::new([item(world, &s, &text("id")).await?]),
                        )
                        .await?;
                    world
                        .call(&sessions, "append", Args::new([s.clone()]))
                        .await?;
                }
            }
        }
        if world.is_true(&project_compression_tips).await?
            && !world.is_true(&include_children).await?
        {
            let project_compression_tips_2 = world
                .look_up(
                    "persistence.sqlite.conversation._store.session_list:project_compression_tips",
                )
                .await?;
            sessions = world
                .call(
                    &project_compression_tips_2,
                    "__call__",
                    Args::new([holder.clone(), sessions.clone(), compact_rows.clone()])
                        .with("include_preview", include_preview.clone()),
                )
                .await?;
        }
        if world.is_true(&heads).await? {
            let annotate_local_lineages = world
                .look_up("persistence.sqlite.conversation._store.local:annotate_local_lineages")
                .await?;
            sessions = world
                .call(
                    &annotate_local_lineages,
                    "__call__",
                    Args::new([sessions.clone(), heads.clone()]),
                )
                .await?;
        }
        if world.is_true(&include_preview).await? {
            let hydrate_branch_first_messages = world.look_up("persistence.sqlite.conversation._store.portability:hydrate_branch_first_messages").await?;
            world
                .call(
                    &hydrate_branch_first_messages,
                    "__call__",
                    Args::new([holder.clone(), sessions.clone()]),
                )
                .await?;
        }
        let mut each_26 = Each::of(world, &sessions).await?;
        while let Some(thing_27) = each_26.next(world).await? {
            s = thing_27;
            put_item(
                world,
                &s,
                &text("unread"),
                call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:session_unread",
                    Args::new([s.clone()]),
                )
                .await?,
            )
            .await?;
        }
        Ok(sessions.clone())
    })
}

/// `persistence.sqlite.conversation._store.sessions:session_previews_batch`
fn session_previews_batch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_ids = locals.take("session_ids");
        let unique = call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(world, &{
                            let first_4 = session_ids.clone();
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                Val::tuple([])
                            }
                        })
                        .await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let sid = thing_3;
                            if !world.is_true(&sid).await? {
                                continue;
                            }
                            all_1
                                .push(call(world, "builtins:str", Args::new([sid.clone()])).await?);
                        }
                        all_1
                    })]),
                )
                .await?]),
        )
        .await?;
        if !world.is_true(&unique).await? {
            return Ok(NewDict::default().done());
        }
        let shape_preview = world
            .look_up("persistence.sqlite._state.common:_shape_preview")
            .await?;
        let id_chunks = world
            .look_up("persistence.sqlite.conversation._store.sql_common:_id_chunks")
            .await?;
        let out = NewDict::default().done();
        let mut row = Val::None;
        let mut each_5 = Each::of(
            world,
            &world
                .call(&id_chunks, "__call__", Args::new([unique.clone()]))
                .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let chunk = thing_6;
            let rows = world.call(&holder, "_read_all", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("SELECT s.id, ");
shown_7 += &shown(world, &call(world, "persistence.sqlite.conversation._store.sessions:_sql_preview_raw", Args::new([text("s.id")])).await?, ' ', "").await?;
shown_7.push_str(" FROM sessions s WHERE s.id IN (");
shown_7 += &shown(world, &call(world, "persistence.sqlite.conversation._store.sessions:_session_ids_placeholders", Args::new([chunk.clone()])).await?, ' ', "").await?;
shown_7.push_str(")");
Val::from(shown_7) }, call(world, "builtins:list", Args::new([chunk.clone()])).await?])).await?;
            let mut each_8 = Each::of(world, &rows).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                row = thing_9;
                let new_10 = world
                    .call(
                        &shape_preview,
                        "__call__",
                        Args::new([item(world, &row, &text("_preview_raw")).await?]),
                    )
                    .await?;
                put_item(
                    world,
                    &out,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &row, &text("id")).await?]),
                    )
                    .await?,
                    new_10,
                )
                .await?;
            }
        }
        Ok(out.clone())
    })
}

/// `persistence.sqlite.conversation._store.sessions:session_lifecycle_statuses`
fn session_lifecycle_statuses(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_ids = locals.take("session_ids");
        let ids = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &{
                let first_4 = session_ids.clone();
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    list(vec![])
                }
            })
            .await?;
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
        let statuses = {
            let new_5 = NewDict::default();
            let mut each_6 = Each::of(world, &ids).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let sid = thing_7;
                new_5.put(sid.clone(), text("empty"));
            }
            new_5.done()
        };
        let rows = world.call(&holder, "_read_all", Args::new([{ let mut shown_8 = String::new();
shown_8.push_str("\n            SELECT m.session_id, m.role,\n                   m.tool_calls IS NOT NULL AS has_tool_calls,\n                   m.finish_reason\n            FROM messages m\n            JOIN (\n                SELECT session_id, MAX(id) AS max_id\n                FROM messages\n                WHERE session_id IN (");
shown_8 += &shown(world, &call(world, "persistence.sqlite.conversation._store.sessions:_session_ids_placeholders", Args::new([ids.clone()])).await?, ' ', "").await?;
shown_8.push_str(")\n                GROUP BY session_id\n            ) latest ON m.id = latest.max_id\n        ");
Val::from(shown_8) }, ids.clone()])).await?;
        let mut each_9 = Each::of(world, &rows).await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let row = thing_10;
            let new_11 = call(
                world,
                "persistence.sqlite.conversation._store.sessions:classify_session_status",
                Args::default()
                    .with("role", item(world, &row, &text("role")).await?)
                    .with(
                        "has_tool_calls",
                        call(
                            world,
                            "builtins:bool",
                            Args::new([item(world, &row, &text("has_tool_calls")).await?]),
                        )
                        .await?,
                    )
                    .with(
                        "finish_reason",
                        item(world, &row, &text("finish_reason")).await?,
                    ),
            )
            .await?;
            put_item(
                world,
                &statuses,
                &item(world, &row, &text("session_id")).await?,
                new_11,
            )
            .await?;
        }
        Ok(statuses.clone())
    })
}

/// `persistence.sqlite.conversation._store.sessions:_is_explicit_branch_session`
fn is_explicit_branch_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        if !world.is_true(&session_id).await? {
            return Ok(Val::Bool(false));
        }
        let row = world
            .call(
                &holder,
                "_read_one",
                Args::new([
                    text("SELECT model_config FROM sessions WHERE id = ?"),
                    Val::tuple([session_id.clone()]),
                ]),
            )
            .await?;
        Ok({
            let first_1 = Val::Bool(!row.is_none());
            if world.is_true(&first_1).await? {
                call(world, "builtins:bool", Args::new([world.call(&call(world, "persistence.sqlite.conversation._store.sessions:_parse_model_config", Args::new([item(world, &row, &Val::Int(0)).await?])).await?, "get", Args::new([text("_branched_from")])).await?])).await?
            } else {
                first_1
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.sessions:_session_lineage_root_to_tip`
fn session_lineage_root_to_tip(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        if !world.is_true(&session_id).await? {
            return Ok(list(vec![session_id.clone()]));
        }
        let chain = list(vec![]);
        let mut current = session_id.clone();
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            while world.is_true(&current).await?
                && (!contains(world, &chain, &current).await?)
                && (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([chain.clone()])).await?,
                    &Val::Int(100),
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                world
                    .call(&chain, "append", Args::new([current.clone()]))
                    .await?;
                let row = world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    text("SELECT parent_session_id FROM sessions WHERE id = ?"),
                                    Val::tuple([current.clone()]),
                                ]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?;
                if row.is_none() {
                    break;
                }
                current = item(world, &row, &Val::Int(0)).await?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok({
            let first_4 = call(
                world,
                "builtins:list",
                Args::new([call(world, "builtins:reversed", Args::new([chain.clone()])).await?]),
            )
            .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                list(vec![session_id.clone()])
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.sessions:delegate_descendant_ids`
fn delegate_descendant_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let seeds = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:reversed",
                Args::new([call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:_session_lineage_root_to_tip",
                    Args::new([holder.clone(), session_id.clone()]),
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let sid = thing_2;
            let row = world
                .call(
                    &holder,
                    "_read_one",
                    Args::new([
                        text("SELECT model_config FROM sessions WHERE id = ?"),
                        Val::tuple([sid.clone()]),
                    ]),
                )
                .await?;
            let config = if !row.is_none() {
                call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:_parse_model_config",
                    Args::new([item(world, &row, &Val::Int(0)).await?]),
                )
                .await?
            } else {
                NewDict::default().done()
            };
            if world
                .is_true(
                    &world
                        .call(&config, "get", Args::new([text("_delegate_from")]))
                        .await?,
                )
                .await?
            {
                break;
            }
            world
                .call(&seeds, "append", Args::new([sid.clone()]))
                .await?;
            if world
                .is_true(
                    &world
                        .call(&config, "get", Args::new([text("_branched_from")]))
                        .await?,
                )
                .await?
            {
                break;
            }
        }
        let found = list(vec![]);
        let mut frontier = seeds.clone();
        let mut conn = Val::None;
        let mut children = Val::None;
        while world.is_true(&frontier).await? {
            let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
conn = entered_5;
children = list({ let mut all_6 = Vec::new();
let mut each_7 = Each::of(world, &call(world, "persistence.sqlite.conversation._store.sessions:_collect_delegate_child_ids", Args::new([conn.clone(), frontier.clone()])).await?).await?;
while let Some(thing_8) = each_7.next(world).await? {
let c = thing_8;
if !(!contains(world, &found, &c).await?) { continue; }
all_6.push(c.clone());
}
all_6 });
Ok(Flow::Next)
}).await;
            leave(world, &scope_3, done_4).await?;
            let segments = list({
                let mut all_9 = Vec::new();
                let mut each_10 = Each::of(world, &children).await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let c = thing_11;
                    let mut each_12 = Each::of(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.conversation._store.sessions:get_compression_chain",
                            Args::new([holder.clone(), c.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_13) = each_12.next(world).await? {
                        let seg = thing_13;
                        all_9.push(seg.clone());
                    }
                }
                all_9
            });
            frontier = list({
                let mut all_14 = Vec::new();
                let mut each_15 = Each::of(
                    world,
                    &world
                        .call(
                            &world.name("builtins:dict")?,
                            "fromkeys",
                            Args::new([segments.clone()]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_16) = each_15.next(world).await? {
                    let seg = thing_16;
                    if !(!contains(world, &found, &seg).await?) {
                        continue;
                    }
                    all_14.push(seg.clone());
                }
                all_14
            });
            world
                .call(&found, "extend", Args::new([frontier.clone()]))
                .await?;
        }
        Ok(found.clone())
    })
}

/// `persistence.sqlite.conversation._store.sessions:search_sessions`
fn search_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let source = locals.take("source");
        let limit = locals.take("limit");
        let offset = locals.take("offset");
        let workspace_key = locals.take("workspace_key");
        let local_created_sources = locals.take("local_created_sources");
        let skip_launch_stubs = locals.take("skip_launch_stubs");
        let where_clauses = if world.is_true(&skip_launch_stubs).await? {
            list(vec![
                call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:launch_stub_filter_sql",
                    Args::new([holder.clone()]),
                )
                .await?,
            ])
        } else {
            list(vec![])
        };
        let params = list(vec![]);
        if world.is_true(&source).await? {
            let sources = if world
                .is_instance(&source, &world.name("builtins:str")?)
                .await?
            {
                list(vec![source.clone()])
            } else {
                call(world, "builtins:list", Args::new([source.clone()])).await?
            };
            let [part_1, part_2] = unpack(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:_source_match_clause",
                    Args::new([sources.clone(), local_created_sources.clone()]),
                )
                .await?,
            )
            .await?;
            let clause = part_1;
            let bound = part_2;
            world
                .call(&where_clauses, "append", Args::new([clause.clone()]))
                .await?;
            world
                .call(&params, "extend", Args::new([bound.clone()]))
                .await?;
        }
        if world.is_true(&workspace_key).await? {
            let [part_3, part_4] = unpack(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:_workspace_key_clause",
                    Args::new([workspace_key.clone()]),
                )
                .await?,
            )
            .await?;
            let ws_clause = part_3;
            let ws_params = part_4;
            world
                .call(&where_clauses, "append", Args::new([ws_clause.clone()]))
                .await?;
            world
                .call(&params, "extend", Args::new([ws_params.clone()]))
                .await?;
        }
        Ok(list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &world.call(&holder, "_read_all", Args::new([{ let mut shown_8 = String::new();
shown_8.push_str("SELECT s.*, COALESCE(sp.prompt, s.system_prompt) AS _system_prompt_resolved, ");
shown_8 += &shown(world, &call(world, "persistence.sqlite.conversation._store.sessions:_sql_session_last_active", Args::new([text("s")])).await?, ' ', "").await?;
shown_8.push_str(" AS last_active FROM sessions s LEFT JOIN system_prompts sp ON sp.hash = s.system_prompt_hash ");
shown_8 += &shown(world, &call(world, "persistence.sqlite.conversation._store.sessions:_where_sql", Args::new([where_clauses.clone(), text(" ")])).await?, ' ', "").await?;
shown_8.push_str(" ORDER BY last_active DESC, s.started_at DESC, s.id DESC LIMIT ? OFFSET ?");
Val::from(shown_8) }, list({ let mut all_9 = Vec::new();
all_9.extend(world.items(&params).await?);
all_9.push(limit.clone());
all_9.push(offset.clone());
all_9 })])).await?).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let row = thing_7;
                all_5.push(
                    call(
                        world,
                        "persistence.sqlite.conversation._store.sessions:_session_row_dict",
                        Args::new([row.clone()]),
                    )
                    .await?,
                );
            }
            all_5
        }))
    })
}

/// `persistence.sqlite.conversation._store.sessions:session_count`
fn session_count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let source = locals.take("source");
        let sources = locals.take("sources");
        let cwd_prefix = locals.take("cwd_prefix");
        let min_message_count = locals.take("min_message_count");
        let include_archived = locals.take("include_archived");
        let archived_only = locals.take("archived_only");
        let exclude_children = locals.take("exclude_children");
        let exclude_sources = locals.take("exclude_sources");
        let include_subagents = locals.take("include_subagents");
        let local_created_sources = locals.take("local_created_sources");
        let include_hidden = locals.take("include_hidden");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.sessions:_session_filter_where",
                Args::default()
                    .with("exclude_children", exclude_children.clone())
                    .with("source", source.clone())
                    .with("sources", sources.clone())
                    .with("exclude_sources", exclude_sources.clone())
                    .with("cwd_prefix", cwd_prefix.clone())
                    .with("min_message_count", min_message_count.clone())
                    .with("archived_only", archived_only.clone())
                    .with("include_archived", include_archived.clone())
                    .with("include_subagents", include_subagents.clone())
                    .with("local_created_sources", local_created_sources.clone())
                    .with("include_hidden", include_hidden.clone()),
            )
            .await?,
        )
        .await?;
        let where_clauses = part_1;
        let params = part_2;
        if world.is_true(&exclude_children).await? {
            let exclude_superseded_segments = world
                .look_up("persistence.sqlite.conversation._store.local:exclude_superseded_segments")
                .await?;
            world
                .call(
                    &exclude_superseded_segments,
                    "__call__",
                    Args::new([holder.clone(), where_clauses.clone(), params.clone()]),
                )
                .await?;
        }
        let row = world
            .call(
                &holder,
                "_read_one",
                Args::new([
                    {
                        let mut shown_3 = String::new();
                        shown_3.push_str("SELECT COUNT(*) FROM sessions s");
                        shown_3 += &shown(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.conversation._store.sessions:_where_sql",
                                Args::new([where_clauses.clone(), text(" ")]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_3)
                    },
                    params.clone(),
                ]),
            )
            .await?;
        Ok(if !row.is_none() {
            call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::Int(0)
        })
    })
}

/// `persistence.sqlite.conversation._store.sessions:session_count_ge`
fn session_count_ge(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let n = locals.take("n");
        Ok(Val::Bool(
            ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world
                        .call(
                            &holder,
                            "_read_all",
                            Args::new([
                                text("SELECT 1 FROM sessions LIMIT ?"),
                                Val::tuple([n.clone()]),
                            ]),
                        )
                        .await?]),
                )
                .await?,
                &n,
                std::cmp::Ordering::is_ge,
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite.conversation._store.sessions:session_count_by_source`
fn session_count_by_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let include_archived = locals.take("include_archived");
        let archived_only = locals.take("archived_only");
        let exclude_children = locals.take("exclude_children");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.sessions:_session_filter_where",
                Args::default()
                    .with("exclude_children", exclude_children.clone())
                    .with("archived_only", archived_only.clone())
                    .with("include_archived", include_archived.clone()),
            )
            .await?,
        )
        .await?;
        let where_clauses = part_1;
        let params = part_2;
        if world.is_true(&exclude_children).await? {
            let exclude_superseded_segments = world
                .look_up("persistence.sqlite.conversation._store.local:exclude_superseded_segments")
                .await?;
            world
                .call(
                    &exclude_superseded_segments,
                    "__call__",
                    Args::new([holder.clone(), where_clauses.clone(), params.clone()]),
                )
                .await?;
        }
        let mut rows = Val::None;
        let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_5 = enter(world, &scope_3).await?;
        let done_4 = block(async {
let conn = entered_5;
if world.get(&holder, "_conn").await?.is_none() {
return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([text("SessionDB connection is closed")])).await?).await);
}
rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("SELECT COALESCE(NULLIF(s.source, ''), 'cli') AS source, COUNT(*) AS count FROM sessions s");
shown_6 += &shown(world, &call(world, "persistence.sqlite.conversation._store.sessions:_where_sql", Args::new([where_clauses.clone(), text(" ")])).await?, ' ', "").await?;
shown_6.push_str(" GROUP BY COALESCE(NULLIF(s.source, ''), 'cli') ORDER BY count DESC");
Val::from(shown_6) }, params.clone()])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_3, done_4).await?;
        Ok({
            let new_7 = NewDict::default();
            let mut each_8 = Each::of(world, &rows).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let row = thing_9;
                new_7.put(
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &row, &text("source")).await?]),
                    )
                    .await?,
                    call(
                        world,
                        "builtins:int",
                        Args::new([{
                            let first_10 = item(world, &row, &text("count")).await?;
                            if world.is_true(&first_10).await? {
                                first_10
                            } else {
                                Val::Int(0)
                            }
                        }]),
                    )
                    .await?,
                );
            }
            new_7.done()
        })
    })
}

/// `persistence.sqlite.conversation._store.sessions:declared_scope_identity`
fn declared_scope_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let session = call(
            world,
            "persistence.sqlite.conversation._store.sessions:get_session",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        if !world.is_true(&session).await? {
            return Ok(Val::tuple([Val::Bool(false), text("")]));
        }
        Ok(Val::tuple([
            call(
                world,
                "persistence.sqlite.conversation._store.sessions:_is_explicit_fork_child_row",
                Args::new([holder.clone(), session.clone()]),
            )
            .await?,
            world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_1 = world
                                .call(&session, "get", Args::new([text("source")]))
                                .await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?,
        ]))
    })
}

/// `persistence.sqlite.conversation._store.sessions:get_session_delete_targets`
fn get_session_delete_targets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let mut scope = Val::None;
        let mut delegate_ids = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            if !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([
                                        text("SELECT 1 FROM sessions WHERE id = ? LIMIT 1"),
                                        Val::tuple([session_id.clone()]),
                                    ]),
                                )
                                .await?,
                            "fetchone",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(list(vec![])));
            }
            let owned_lineage_ids = world
                .look_up("persistence.sqlite.conversation._store.local:owned_lineage_ids")
                .await?;
            scope = world
                .call(
                    &owned_lineage_ids,
                    "__call__",
                    Args::new([conn.clone(), session_id.clone()]),
                )
                .await?;
            delegate_ids = call(
                world,
                "persistence.sqlite.conversation._store.sessions:_collect_delegate_child_ids",
                Args::new([conn.clone(), scope.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(list({
            let mut all_4 = Vec::new();
            all_4.push(session_id.clone());
            all_4.extend(
                world
                    .items(
                        &call(
                            world,
                            "builtins:sorted",
                            Args::new([op(
                                world,
                                Op::Sub,
                                &call(world, "builtins:set", Args::new([scope.clone()])).await?,
                                &set(world, vec![session_id.clone()]).await?,
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await?,
            );
            all_4.extend(
                world
                    .items(
                        &call(world, "builtins:sorted", Args::new([delegate_ids.clone()])).await?,
                    )
                    .await?,
            );
            all_4
        }))
    })
}

/// `persistence.sqlite.conversation._store.sessions:_expand_compression_lineage`
fn expand_compression_lineage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_ids = locals.take("session_ids");
        let seen = call(world, "builtins:set", Args::new([session_ids.clone()])).await?;
        let mut frontier = call(world, "builtins:list", Args::new([session_ids.clone()])).await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([world
                    .look_up("persistence.sqlite.conversation._store.sessions:_CHAIN_CAP")
                    .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _unused = thing_2;
            if !world.is_true(&frontier).await? {
                break;
            }
            let targets = call(
                world,
                "persistence.sqlite.conversation._store.sessions:_expand_compression_lineage_ids",
                Args::new([conn.clone(), frontier.clone()]),
            )
            .await?;
            frontier = list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &targets).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let sid_2 = thing_5;
                    if !(!contains(world, &seen, &sid_2).await?) {
                        continue;
                    }
                    all_3.push(sid_2.clone());
                }
                all_3
            });
            world
                .call(&seen, "update", Args::new([frontier.clone()]))
                .await?;
        }
        let local_conversation_ids = world
            .look_up("persistence.sqlite.conversation._store.local:local_conversation_ids")
            .await?;
        let mut each_6 = Each::of(
            world,
            &call(world, "builtins:list", Args::new([seen.clone()])).await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let sid = thing_7;
            world
                .call(
                    &seen,
                    "update",
                    Args::new([world
                        .call(
                            &local_conversation_ids,
                            "__call__",
                            Args::new([conn.clone(), sid.clone()]),
                        )
                        .await?]),
                )
                .await?;
        }
        call(world, "builtins:list", Args::new([seen.clone()])).await
    })
}

/// `persistence.sqlite.conversation._store.sessions:delete_session`
fn delete_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let sessions_dir = locals.take("sessions_dir");
        let expected_delete_ids = locals.take("expected_delete_ids");
        let expected_display_messages = locals.shared("expected_display_messages");
        let exclude_active_write_guards = locals.shared("exclude_active_write_guards");
        let include_compression_chain = locals.take("include_compression_chain");
        let media_root = locals.shared("media_root");
        if world.is_true(&include_compression_chain).await? {
            return item(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:delete_sessions",
                    Args::new([holder.get(), list(vec![session_id.get()])])
                        .with("sessions_dir", sessions_dir.clone())
                        .with(
                            "exclude_active_write_guards",
                            exclude_active_write_guards.get(),
                        )
                        .with("include_compression_chain", Val::Bool(true))
                        .with("media_root", media_root.get()),
                )
                .await?,
                &Val::Int(1),
            )
            .await;
        }
        let removed_ids = Shared::of(list(vec![]));
        let expected_ids = Shared::of(if !expected_delete_ids.is_none() {
            call(
                world,
                "builtins:set",
                Args::new([expected_delete_ids.clone()]),
            )
            .await?
        } else {
            Val::None
        });
        let do_ = world.closure(
            "persistence.sqlite.conversation._store.sessions:delete_session.<locals>._do",
            &[],
            delete_session_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("exclude_active_write_guards", &exclude_active_write_guards),
                ("expected_display_messages", &expected_display_messages),
                ("expected_ids", &expected_ids),
                ("holder", &holder),
                ("media_root", &media_root),
                ("removed_ids", &removed_ids),
                ("session_id", &session_id),
            ],
        );
        world
            .call(&holder.get(), "_execute_write", Args::new([do_.clone()]))
            .await?;
        call(world, "builtins:tuple", Args::new([removed_ids.get()])).await
    })
}

/// `persistence.sqlite.conversation._store.sessions:delete_session.<locals>._do`
fn delete_session_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let exclude_active_write_guards = locals.shared("exclude_active_write_guards");
        let expected_display_messages = locals.shared("expected_display_messages");
        let expected_ids = locals.shared("expected_ids");
        let holder = locals.shared("holder");
        let media_root = locals.shared("media_root");
        let removed_ids = locals.shared("removed_ids");
        let session_id = locals.shared("session_id");
        if world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT 1 FROM sessions WHERE id = ? LIMIT 1"),
                            Val::tuple([session_id.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?
            .is_none()
        {
            return Ok(Val::Bool(false));
        }
        let owned_lineage_ids = world
            .look_up("persistence.sqlite.conversation._store.local:owned_lineage_ids")
            .await?;
        let scope = world
            .call(
                &owned_lineage_ids,
                "__call__",
                Args::new([conn.clone(), session_id.get()]),
            )
            .await?;
        let target_ids = if world.is_true(&exclude_active_write_guards.get()).await?
            || !expected_ids.get().is_none()
        {
            list({
                let mut all_1 = Vec::new();
                all_1.extend(world.items(&scope).await?);
                all_1.extend(world.items(&call(world, "persistence.sqlite.conversation._store.sessions:_collect_delegate_child_ids", Args::new([conn.clone(), scope.clone()])).await?).await?);
                all_1
            })
        } else {
            Val::None
        };
        if world.is_true(&exclude_active_write_guards.get()).await?
            && !target_ids.is_none()
            && world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.sessions:_guarded_ids",
                        Args::new([holder.get(), conn.clone(), target_ids.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:SessionActiveWriteGuardError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("session '");
                        shown_2 += &shown(world, &session_id.get(), ' ', "").await?;
                        shown_2.push_str(
                            "' (or a delegate child) has an active turn lease or compression lock",
                        );
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !expected_ids.get().is_none()
            && !target_ids.is_none()
            && (!equal(
                world,
                &expected_ids.get(),
                &call(world, "builtins:set", Args::new([target_ids.clone()])).await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if !expected_display_messages.get().is_none()
            && {
                let mut found_3 = false;
                let mut each_5 = Each::of(
                    world,
                    &world
                        .call(&expected_display_messages.get(), "items", Args::default())
                        .await?,
                )
                .await?;
                'search_4: while let Some(thing_6) = each_5.next(world).await? {
                    let [part_7, part_8] = unpack(world, &thing_6).await?;
                    let covered_id = part_7;
                    let expected = part_8;
                    if !equal(world, &call(world, "persistence.sqlite.conversation._store.sessions:_display_messages_from_conn", Args::new([holder.get(), conn.clone(), covered_id.clone()])).await?, &expected).await? {
found_3 = true;
break 'search_4;
}
                }
                found_3
            }
        {
            return Ok(Val::Bool(false));
        }
        let retire_sessions = world
            .look_up("persistence.sqlite.conversation._store.retirement:retire_sessions")
            .await?;
        world
            .call(
                &retire_sessions,
                "__call__",
                Args::new([conn.clone(), scope.clone()]).with("media_root", media_root.get()),
            )
            .await?;
        let delegate_ids = call(
            world,
            "persistence.sqlite.conversation._store.sessions:_delete_delegate_children",
            Args::new([conn.clone(), scope.clone()]).with("media_root", media_root.get()),
        )
        .await?;
        let mut each_9 = Each::of(world, &scope).await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let sid = thing_10;
            world.call(&conn, "execute", Args::new([text("UPDATE sessions SET parent_session_id = NULL WHERE parent_session_id = ?"), Val::tuple([sid.clone()])])).await?;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("DELETE FROM messages WHERE session_id = ?"),
                        Val::tuple([sid.clone()]),
                    ]),
                )
                .await?;
        }
        world
            .call(
                &conn,
                "executemany",
                Args::new([
                    text("DELETE FROM sessions WHERE id = ?"),
                    list({
                        let mut all_11 = Vec::new();
                        let mut each_12 = Each::of(world, &scope).await?;
                        while let Some(thing_13) = each_12.next(world).await? {
                            let sid_2 = thing_13;
                            all_11.push(Val::tuple([sid_2.clone()]));
                        }
                        all_11
                    }),
                ]),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.sessions:_delete_unreferenced_system_prompts",
            Args::new([conn.clone()]),
        )
        .await?;
        world
            .call(
                &removed_ids.get(),
                "extend",
                Args::new([list({
                    let mut all_14 = Vec::new();
                    all_14.push(session_id.get());
                    all_14.extend(
                        world
                            .items(
                                &call(
                                    world,
                                    "builtins:sorted",
                                    Args::new([op(
                                        world,
                                        Op::Sub,
                                        &call(world, "builtins:set", Args::new([scope.clone()]))
                                            .await?,
                                        &set(world, vec![session_id.get()]).await?,
                                    )
                                    .await?]),
                                )
                                .await?,
                            )
                            .await?,
                    );
                    all_14.extend(
                        world
                            .items(
                                &call(world, "builtins:sorted", Args::new([delegate_ids.clone()]))
                                    .await?,
                            )
                            .await?,
                    );
                    all_14
                })]),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.conversation._store.sessions:discard_unadmitted_session`
fn discard_unadmitted_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.shared("session_id");
        let media_root = locals.take("media_root");
        let do_ = world.closure("persistence.sqlite.conversation._store.sessions:discard_unadmitted_session.<locals>._do", &[], discard_unadmitted_session_do, vec![Param { name: "conn", kind: "", default: None }], &[("session_id", &session_id)]);
        let result = world
            .call(&holder, "_execute_write", Args::new([do_.clone()]))
            .await?;
        if result.is_none() {
            return call(
                world,
                "persistence.sqlite.conversation._store.sessions:delete_session",
                Args::new([holder.clone(), session_id.get()])
                    .with("media_root", media_root.clone()),
            )
            .await;
        }
        Ok(result.clone())
    })
}

/// `persistence.sqlite.conversation._store.sessions:discard_unadmitted_session.<locals>._do`
fn discard_unadmitted_session_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.shared("session_id");
        if world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM session_admissions WHERE target_session_id=? UNION ALL SELECT 1 FROM worker_executions WHERE session_id=? LIMIT 1"), Val::tuple([session_id.get(), session_id.get()])])).await?, "fetchone", Args::default()).await?).await? {
return Ok(Val::None);
}
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("DELETE FROM messages WHERE session_id = ?"),
                    Val::tuple([session_id.get()]),
                ]),
            )
            .await?;
        let cur = world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("DELETE FROM sessions WHERE id = ?"),
                    Val::tuple([session_id.get()]),
                ]),
            )
            .await?;
        Ok(
            if ordered(
                world,
                &world.get(&cur, "rowcount").await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                Val::tuple([session_id.get()])
            } else {
                Val::tuple([])
            },
        )
    })
}

/// `persistence.sqlite.conversation._store.sessions:delete_session_if_empty`
fn delete_session_if_empty(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let media_root = locals.shared("media_root");
        let do_ = world.closure(
            "persistence.sqlite.conversation._store.sessions:delete_session_if_empty.<locals>._do",
            &[],
            delete_session_if_empty_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("holder", &holder),
                ("media_root", &media_root),
                ("session_id", &session_id),
            ],
        );
        Ok(
            if world
                .is_true(
                    &world
                        .call(&holder.get(), "_execute_write", Args::new([do_.clone()]))
                        .await?,
                )
                .await?
            {
                Val::tuple([session_id.get()])
            } else {
                Val::tuple([])
            },
        )
    })
}

/// `persistence.sqlite.conversation._store.sessions:delete_session_if_empty.<locals>._do`
fn delete_session_if_empty_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let holder = locals.shared("holder");
        let media_root = locals.shared("media_root");
        let session_id = locals.shared("session_id");
        let owned_lineage_ids = world
            .look_up("persistence.sqlite.conversation._store.local:owned_lineage_ids")
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:_guarded_ids",
                    Args::new([holder.get(), conn.clone(), list(vec![session_id.get()])]),
                )
                .await?,
            )
            .await?
            || (!equal(
                world,
                &world
                    .call(
                        &owned_lineage_ids,
                        "__call__",
                        Args::new([conn.clone(), session_id.get()]),
                    )
                    .await?,
                &list(vec![session_id.get()]),
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let eligible = world.call(&world.call(&conn, "execute", Args::new([text("\n                SELECT 1 FROM sessions\n                WHERE id = ?\n                  AND title IS NULL\n                  AND NOT EXISTS (\n                      SELECT 1 FROM messages WHERE messages.session_id = sessions.id\n                  )\n                  AND NOT EXISTS (\n                      SELECT 1 FROM sessions child\n                      WHERE child.parent_session_id = sessions.id\n                  )\n                "), Val::tuple([session_id.get()])])).await?, "fetchone", Args::default()).await?;
        if eligible.is_none() {
            return Ok(Val::Bool(false));
        }
        let retire_sessions = world
            .look_up("persistence.sqlite.conversation._store.retirement:retire_sessions")
            .await?;
        world
            .call(
                &retire_sessions,
                "__call__",
                Args::new([conn.clone(), list(vec![session_id.get()])])
                    .with("expiring", list(vec![session_id.get()]))
                    .with("media_root", media_root.get()),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("DELETE FROM sessions WHERE id = ?"),
                    Val::tuple([session_id.get()]),
                ]),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.sessions:_delete_unreferenced_system_prompts",
            Args::new([conn.clone()]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.conversation._store.sessions:delete_sessions`
fn delete_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_ids = locals.take("session_ids");
        let exclude_active_write_guards = locals.shared("exclude_active_write_guards");
        let skipped_ids = locals.shared("skipped_ids");
        let include_compression_chain = locals.shared("include_compression_chain");
        let media_root = locals.shared("media_root");
        let unique_ids = Shared::of(
            call(
                world,
                "builtins:list",
                Args::new([set(world, {
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &{
                        let first_4 = session_ids.clone();
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            Val::tuple([])
                        }
                    })
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let sid = thing_3;
                        if !(world
                            .is_instance(&sid, &world.name("builtins:str")?)
                            .await?
                            && world.is_true(&sid).await?)
                        {
                            continue;
                        }
                        all_1.push(sid.clone());
                    }
                    all_1
                })
                .await?]),
            )
            .await?,
        );
        if !world.is_true(&unique_ids.get()).await? {
            return Ok(Val::tuple([Val::Int(0), Val::tuple([])]));
        }
        let removed_ids = Shared::of(list(vec![]));
        let do_ = world.closure(
            "persistence.sqlite.conversation._store.sessions:delete_sessions.<locals>._do",
            &[],
            delete_sessions_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("exclude_active_write_guards", &exclude_active_write_guards),
                ("holder", &holder),
                ("include_compression_chain", &include_compression_chain),
                ("media_root", &media_root),
                ("removed_ids", &removed_ids),
                ("skipped_ids", &skipped_ids),
                ("unique_ids", &unique_ids),
            ],
        );
        let count = world
            .call(&holder.get(), "_execute_write", Args::new([do_.clone()]))
            .await?;
        Ok(Val::tuple([
            count.clone(),
            call(world, "builtins:tuple", Args::new([removed_ids.get()])).await?,
        ]))
    })
}

/// `persistence.sqlite.conversation._store.sessions:delete_sessions.<locals>._do`
fn delete_sessions_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.shared("conn");
        let exclude_active_write_guards = locals.shared("exclude_active_write_guards");
        let holder = locals.shared("holder");
        let include_compression_chain = locals.shared("include_compression_chain");
        let media_root = locals.shared("media_root");
        let removed_ids = locals.shared("removed_ids");
        let skipped_ids = locals.shared("skipped_ids");
        let unique_ids = locals.shared("unique_ids");
        let mut existing = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.sessions:_id_chunks",
                    Args::new([unique_ids.get()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let chunk_2 = thing_3;
                let mut each_4 = Each::of(world, &world.call(&world.call(&conn.get(), "execute", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("SELECT id FROM sessions WHERE id IN (");
shown_6 += &shown(world, &call(world, "persistence.sqlite.conversation._store.sessions:_session_ids_placeholders", Args::new([chunk_2.clone()])).await?, ' ', "").await?;
shown_6.push_str(")");
Val::from(shown_6) }, chunk_2.clone()])).await?, "fetchall", Args::default()).await?).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let row = thing_5;
                    all_1.push(item(world, &row, &text("id")).await?);
                }
            }
            all_1
        });
        if !world.is_true(&existing).await? {
            return Ok(Val::Int(0));
        }
        let owned_lineage_ids = Shared::of(
            world
                .look_up("persistence.sqlite.conversation._store.local:owned_lineage_ids")
                .await?,
        );
        let expand = world.closure("persistence.sqlite.conversation._store.sessions:delete_sessions.<locals>._do.<locals>.expand", &[], delete_sessions_do_expand, vec![Param { name: "ids", kind: "", default: None }], &[("conn", &conn), ("holder", &holder), ("include_compression_chain", &include_compression_chain), ("owned_lineage_ids", &owned_lineage_ids)]);
        let mut expanded = world
            .call(&expand, "__call__", Args::new([existing.clone()]))
            .await?;
        let guard_pool = list({
            let mut all_7 = Vec::new();
            all_7.extend(world.items(&expanded).await?);
            all_7.extend(world.items(&call(world, "persistence.sqlite.conversation._store.sessions:_collect_delegate_child_ids", Args::new([conn.get(), expanded.clone()])).await?).await?);
            all_7
        });
        let live_ledger_sql = Shared::of(
            world
                .look_up("persistence.sqlite.conversation._store.retirement:_LIVE_LEDGER_SQL")
                .await?,
        );
        let guarded_or_busy = world.closure("persistence.sqlite.conversation._store.sessions:delete_sessions.<locals>._do.<locals>._guarded_or_busy", &[], delete_sessions_do_guarded_or_busy, vec![Param { name: "ids", kind: "", default: None }], &[("_LIVE_LEDGER_SQL", &live_ledger_sql), ("conn", &conn), ("holder", &holder)]);
        if world.is_true(&exclude_active_write_guards.get()).await? {
            let mut active_ids = call(world, "builtins:set", Args::default()).await?;
            if world
                .is_true(
                    &world
                        .call(
                            &guarded_or_busy,
                            "__call__",
                            Args::new([guard_pool.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                if world.is_true(&include_compression_chain.get()).await? {
                    let mut each_8 = Each::of(world, &existing).await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        let sid = thing_9;
                        let member_lineage = call(world, "builtins:set", Args::new([call(world, "persistence.sqlite.conversation._store.sessions:_expand_compression_lineage", Args::new([holder.get(), conn.get(), list(vec![sid.clone()])])).await?])).await?;
                        world
                            .call(&member_lineage, "add", Args::new([sid.clone()]))
                            .await?;
                        if world.is_true(&world.call(&guarded_or_busy, "__call__", Args::new([list({ let mut all_10 = Vec::new();
all_10.extend(world.items(&member_lineage).await?);
all_10.extend(world.items(&call(world, "persistence.sqlite.conversation._store.sessions:_collect_delegate_child_ids", Args::new([conn.get(), call(world, "builtins:list", Args::new([member_lineage.clone()])).await?])).await?).await?);
all_10 })])).await?).await? {
world.call(&active_ids, "add", Args::new([sid.clone()])).await?;
}
                    }
                } else {
                    let mut members = Val::None;
                    active_ids = set(world, { let mut all_11 = Vec::new();
let mut each_12 = Each::of(world, &existing).await?;
while let Some(thing_13) = each_12.next(world).await? {
let sid_2 = thing_13;
if !(world.is_true(&world.call(&guarded_or_busy, "__call__", Args::new([list({ let mut all_14 = Vec::new();
all_14.extend(world.items(&{ members = world.call(&expand, "__call__", Args::new([list(vec![sid_2.clone()])])).await?; members.clone() }).await?);
all_14.extend(world.items(&call(world, "persistence.sqlite.conversation._store.sessions:_collect_delegate_child_ids", Args::new([conn.get(), members.clone()])).await?).await?);
all_14 })])).await?).await?) { continue; }
all_11.push(sid_2.clone());
}
all_11 }).await?;
                }
            }
            existing = list({
                let mut all_15 = Vec::new();
                let mut each_16 = Each::of(world, &existing).await?;
                while let Some(thing_17) = each_16.next(world).await? {
                    let sid_2 = thing_17;
                    if !(!contains(world, &active_ids, &sid_2).await?) {
                        continue;
                    }
                    all_15.push(sid_2.clone());
                }
                all_15
            });
            if !skipped_ids.get().is_none() {
                world
                    .call(
                        &skipped_ids.get(),
                        "extend",
                        Args::new([call(
                            world,
                            "builtins:sorted",
                            Args::new([active_ids.clone()]),
                        )
                        .await?]),
                    )
                    .await?;
            }
            if !world.is_true(&existing).await? {
                return Ok(Val::Int(0));
            }
            expanded = world
                .call(&expand, "__call__", Args::new([existing.clone()]))
                .await?;
        }
        let retire_sessions = world
            .look_up("persistence.sqlite.conversation._store.retirement:retire_sessions")
            .await?;
        world
            .call(
                &retire_sessions,
                "__call__",
                Args::new([conn.get(), expanded.clone()]).with("media_root", media_root.get()),
            )
            .await?;
        let delegate_ids = call(
            world,
            "persistence.sqlite.conversation._store.sessions:_delete_delegate_children",
            Args::new([conn.get(), expanded.clone()]).with("media_root", media_root.get()),
        )
        .await?;
        let mut each_18 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.sessions:_id_chunks",
                Args::new([expanded.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_19) = each_18.next(world).await? {
            let chunk = thing_19;
            let ph = call(
                world,
                "persistence.sqlite.conversation._store.sessions:_session_ids_placeholders",
                Args::new([chunk.clone()]),
            )
            .await?;
            world.call(&conn.get(), "execute", Args::new([{ let mut shown_20 = String::new();
shown_20.push_str("UPDATE sessions SET parent_session_id = NULL WHERE parent_session_id IN (");
shown_20 += &shown(world, &ph, ' ', "").await?;
shown_20.push_str(")");
Val::from(shown_20) }, chunk.clone()])).await?;
            world
                .call(
                    &conn.get(),
                    "execute",
                    Args::new([
                        {
                            let mut shown_21 = String::new();
                            shown_21.push_str("DELETE FROM messages WHERE session_id IN (");
                            shown_21 += &shown(world, &ph, ' ', "").await?;
                            shown_21.push_str(")");
                            Val::from(shown_21)
                        },
                        chunk.clone(),
                    ]),
                )
                .await?;
            world
                .call(
                    &conn.get(),
                    "execute",
                    Args::new([
                        {
                            let mut shown_22 = String::new();
                            shown_22.push_str("DELETE FROM sessions WHERE id IN (");
                            shown_22 += &shown(world, &ph, ' ', "").await?;
                            shown_22.push_str(")");
                            Val::from(shown_22)
                        },
                        chunk.clone(),
                    ]),
                )
                .await?;
        }
        call(
            world,
            "persistence.sqlite.conversation._store.sessions:_delete_unreferenced_system_prompts",
            Args::new([conn.get()]),
        )
        .await?;
        world
            .call(
                &removed_ids.get(),
                "extend",
                Args::new([list({
                    let mut all_23 = Vec::new();
                    all_23.extend(world.items(&expanded).await?);
                    all_23.extend(world.items(&delegate_ids).await?);
                    all_23
                })]),
            )
            .await?;
        call(world, "builtins:len", Args::new([existing.clone()])).await
    })
}

/// `persistence.sqlite.conversation._store.sessions:delete_sessions.<locals>._do.<locals>.expand`
fn delete_sessions_do_expand(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ids = locals.take("ids");
        let conn = locals.shared("conn");
        let holder = locals.shared("holder");
        let include_compression_chain = locals.shared("include_compression_chain");
        let owned_lineage_ids = locals.shared("owned_lineage_ids");
        if world.is_true(&include_compression_chain.get()).await? {
            return call(
                world,
                "persistence.sqlite.conversation._store.sessions:_expand_compression_lineage",
                Args::new([holder.get(), conn.get(), ids.clone()]),
            )
            .await;
        }
        call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(world, &ids).await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let sid = thing_3;
                            let mut each_4 = Each::of(
                                world,
                                &world
                                    .call(
                                        &owned_lineage_ids.get(),
                                        "__call__",
                                        Args::new([conn.get(), sid.clone()]),
                                    )
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_5) = each_4.next(world).await? {
                                let x = thing_5;
                                all_1.push(x.clone());
                            }
                        }
                        all_1
                    })]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.sessions:delete_sessions.<locals>._do.<locals>._guarded_or_busy`
fn delete_sessions_do_guarded_or_busy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ids = locals.take("ids");
        let live_ledger_sql = locals.shared("_LIVE_LEDGER_SQL");
        let conn = locals.shared("conn");
        let holder = locals.shared("holder");
        Ok({
            let first_5 = call(
                world,
                "persistence.sqlite.conversation._store.sessions:_guarded_ids",
                Args::new([holder.get(), conn.get(), ids.clone()]),
            )
            .await?;
            if world.is_true(&first_5).await? {
                first_5
            } else {
                Val::Bool({
                    let mut found_1 = false;
                    let mut each_3 = Each::of(world, &ids).await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let x = thing_4;
                        if world
                            .is_true(
                                &world
                                    .call(
                                        &world
                                            .call(
                                                &conn.get(),
                                                "execute",
                                                Args::new([
                                                    live_ledger_sql.get(),
                                                    Val::tuple([x.clone(), x.clone()]),
                                                ]),
                                            )
                                            .await?,
                                        "fetchone",
                                        Args::default(),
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
                })
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.sessions:count_empty_sessions`
fn count_empty_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let row = world.call(&holder, "_read_one", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT COUNT(*) FROM sessions WHERE ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.sessions:_EMPTY_SWEEP_WHERE").await?, ' ', "").await?;
Val::from(shown_1) }])).await?;
        Ok(if !row.is_none() {
            call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::Int(0)
        })
    })
}

/// `persistence.sqlite.conversation._store.sessions:delete_empty_sessions`
fn delete_empty_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let media_root = locals.shared("media_root");
        let removed_ids = Shared::of(list(vec![]));
        let do_ = world.closure(
            "persistence.sqlite.conversation._store.sessions:delete_empty_sessions.<locals>._do",
            &[],
            delete_empty_sessions_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[("media_root", &media_root), ("removed_ids", &removed_ids)],
        );
        world
            .call(&holder, "_execute_write", Args::new([do_.clone()]))
            .await?;
        call(world, "builtins:tuple", Args::new([removed_ids.get()])).await
    })
}

/// `persistence.sqlite.conversation._store.sessions:delete_empty_sessions.<locals>._do`
fn delete_empty_sessions_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let media_root = locals.shared("media_root");
        let removed_ids = locals.shared("removed_ids");
        let mut session_ids = set(world, { let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("SELECT id FROM sessions WHERE ");
shown_4 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.sessions:_EMPTY_SWEEP_WHERE").await?, ' ', "").await?;
Val::from(shown_4) }])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let row = thing_3;
all_1.push(item(world, &row, &text("id")).await?);
}
all_1 }).await?;
        let retire_prunable = world
            .look_up("persistence.sqlite.conversation._store.retirement:retire_prunable")
            .await?;
        session_ids = world
            .call(
                &retire_prunable,
                "__call__",
                Args::new([
                    conn.clone(),
                    call(world, "builtins:sorted", Args::new([session_ids.clone()])).await?,
                ])
                .with("media_root", media_root.get()),
            )
            .await?;
        if !world.is_true(&session_ids).await? {
            return Ok(Val::Int(0));
        }
        let mut each_5 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.sessions:_id_chunks",
                Args::new([session_ids.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let chunk = thing_6;
            let ph = call(
                world,
                "persistence.sqlite.conversation._store.sessions:_session_ids_placeholders",
                Args::new([chunk.clone()]),
            )
            .await?;
            world.call(&conn, "execute", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("UPDATE sessions SET parent_session_id = NULL WHERE parent_session_id IN (");
shown_7 += &shown(world, &ph, ' ', "").await?;
shown_7.push_str(")");
Val::from(shown_7) }, chunk.clone()])).await?;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        {
                            let mut shown_8 = String::new();
                            shown_8.push_str("DELETE FROM messages WHERE session_id IN (");
                            shown_8 += &shown(world, &ph, ' ', "").await?;
                            shown_8.push_str(")");
                            Val::from(shown_8)
                        },
                        chunk.clone(),
                    ]),
                )
                .await?;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        {
                            let mut shown_9 = String::new();
                            shown_9.push_str("DELETE FROM sessions WHERE id IN (");
                            shown_9 += &shown(world, &ph, ' ', "").await?;
                            shown_9.push_str(")");
                            Val::from(shown_9)
                        },
                        chunk.clone(),
                    ]),
                )
                .await?;
            world
                .call(&removed_ids.get(), "extend", Args::new([chunk.clone()]))
                .await?;
        }
        call(
            world,
            "persistence.sqlite.conversation._store.sessions:_delete_unreferenced_system_prompts",
            Args::new([conn.clone()]),
        )
        .await?;
        call(world, "builtins:len", Args::new([session_ids.clone()])).await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.sessions:_delegate_from_json",
        delegate_from_json
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_parse_model_config",
        parse_model_config
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_cwd_prefix_clause",
        cwd_prefix_clause
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_workspace_key_clause",
        workspace_key_clause
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_where_sql",
        where_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_voice_chat_sql",
        voice_chat_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_session_filter_where",
        session_filter_where
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_expand_compression_lineage_ids",
        expand_compression_lineage_ids
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_collect_delegate_child_ids",
        collect_delegate_child_ids
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_delete_delegate_children",
        delete_delegate_children
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:classify_session_status",
        classify_session_status
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_inherit_col_sql",
        inherit_col_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_HasDbPath.db_path",
        has_db_path_db_path
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_own_profile_name",
        own_profile_name
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_inherit_parent_session_metadata",
        inherit_parent_session_metadata
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_insert_session_row",
        insert_session_row
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_insert_session_row.<locals>.<lambda>",
        insert_session_row_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:create_session",
        create_session
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:end_session",
        end_session
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:end_session.<locals>.<lambda>",
        end_session_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_end_and_bump",
        end_and_bump
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_retire_undrained_queue_rows_conn",
        retire_undrained_queue_rows_conn
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:retire_undrained_queue_rows",
        retire_undrained_queue_rows
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:retire_undrained_queue_rows.<locals>.<lambda>",
        retire_undrained_queue_rows_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:reopen_session",
        reopen_session
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:reopen_session.<locals>._do",
        reopen_session_do
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:promote_to_session_reset",
        promote_to_session_reset
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:promote_to_session_reset.<locals>.<lambda>",
        promote_to_session_reset_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:update_session_cwd",
        update_session_cwd
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:update_session_cwd.<locals>._do",
        update_session_cwd_do
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:publish_session_git_metadata",
        publish_session_git_metadata
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:backfill_repo_roots",
        backfill_repo_roots
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:touch_session_activity",
        touch_session_activity
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:clear_session_activity_labels",
        clear_session_activity_labels
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:update_session_meta",
        update_session_meta
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:update_system_prompt",
        update_system_prompt
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:update_system_prompt.<locals>._do",
        update_system_prompt_do
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:update_session_tool_names",
        update_session_tool_names
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:update_session_tool_names.<locals>._do",
        update_session_tool_names_do
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:update_session_model",
        update_session_model
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:update_session_model.<locals>.<lambda>",
        update_session_model_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_write_model_config_patch",
        write_model_config_patch
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_write_model_config_patch.<locals>._do",
        write_model_config_patch_do
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_merge_model_config_json",
        merge_model_config_json
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:patch_session_model_config",
        patch_session_model_config
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:get_session_model_config_value",
        get_session_model_config_value
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:update_session_runtime_lock",
        update_session_runtime_lock
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:update_session_runtime_lock.<locals>.<lambda>",
        update_session_runtime_lock_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:set_session_yolo",
        set_session_yolo
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:session_yolo_enabled",
        session_yolo_enabled
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:get_session",
        get_session
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:get_session_list_row",
        get_session_list_row
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:get_recent_session_model_route",
        get_recent_session_model_route
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:resolve_session_id",
        resolve_session_id
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:backfill_null_session_profiles",
        backfill_null_session_profiles
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:backfill_acp_session_cwd",
        backfill_acp_session_cwd
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_set_lineage_column",
        set_lineage_column
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_set_lineage_column.<locals>.<lambda>",
        set_lineage_column_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_set_lineage_column_in_transaction",
        set_lineage_column_in_transaction
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:set_session_archived",
        set_session_archived
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:set_session_archived.<locals>._do",
        set_session_archived_do
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_auto_archive_lineage",
        auto_archive_lineage
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_unarchive_auto_archived_lineage",
        unarchive_auto_archived_lineage
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:unarchive_recoverable_session",
        unarchive_recoverable_session
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:set_session_pinned",
        set_session_pinned
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:set_session_hidden",
        set_session_hidden
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:set_session_read",
        set_session_read
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:session_unread",
        session_unread
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_chain_search_where",
        chain_search_where
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_chain_search_where.<locals>.like",
        chain_search_where_like
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:list_recent_sessions_bounded",
        list_recent_sessions_bounded
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:list_recent_sessions_bounded.<locals>._deadline_progress_handler",
        list_recent_sessions_bounded_deadline_progress_handler
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_list_row",
        list_row
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:list_sessions_rich",
        list_sessions_rich
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:session_previews_batch",
        session_previews_batch
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:session_lifecycle_statuses",
        session_lifecycle_statuses
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_is_explicit_branch_session",
        is_explicit_branch_session
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_session_lineage_root_to_tip",
        session_lineage_root_to_tip
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:delegate_descendant_ids",
        delegate_descendant_ids
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:search_sessions",
        search_sessions
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:session_count",
        session_count
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:session_count_ge",
        session_count_ge
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:session_count_by_source",
        session_count_by_source
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:declared_scope_identity",
        declared_scope_identity
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:get_session_delete_targets",
        get_session_delete_targets
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:_expand_compression_lineage",
        expand_compression_lineage
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:delete_session",
        delete_session
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:delete_session.<locals>._do",
        delete_session_do
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:discard_unadmitted_session",
        discard_unadmitted_session
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:discard_unadmitted_session.<locals>._do",
        discard_unadmitted_session_do
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:delete_session_if_empty",
        delete_session_if_empty
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:delete_session_if_empty.<locals>._do",
        delete_session_if_empty_do
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:delete_sessions",
        delete_sessions
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:delete_sessions.<locals>._do",
        delete_sessions_do
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:delete_sessions.<locals>._do.<locals>.expand",
        delete_sessions_do_expand
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:delete_sessions.<locals>._do.<locals>._guarded_or_busy",
        delete_sessions_do_guarded_or_busy
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:count_empty_sessions",
        count_empty_sessions
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:delete_empty_sessions",
        delete_empty_sessions
    ),
    code!(
        "persistence.sqlite.conversation._store.sessions:delete_empty_sessions.<locals>._do",
        delete_empty_sessions_do
    ),
];
