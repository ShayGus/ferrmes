//! `persistence.sqlite.conversation._store.titles` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.titles:bot_chat_title_released`
fn bot_chat_title_released(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let archived = locals.take("archived");
        let auto_archived = locals.take("auto_archived");
        let tip_end_reason = locals.take("tip_end_reason");
        Ok({
            let first_3 = call(world, "builtins:bool", Args::new([archived.clone()])).await?;
            if world.is_true(&first_3).await? {
                {
                    let first_2 = Val::Bool(!world.is_true(&auto_archived).await?);
                    if world.is_true(&first_2).await? {
                        Val::Bool(!contains(world, &world.look_up("persistence.sqlite.conversation._store.titles:_RECOVERABLE_END_REASONS").await?, &{ let first_1 = tip_end_reason.clone();
if world.is_true(&first_1).await? { first_1 } else { text("") } }).await?)
                    } else {
                        first_2
                    }
                }
            } else {
                first_3
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.titles:sanitize_title`
fn sanitize_title(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let title = locals.take("title");
        if !world.is_true(&title).await? {
            return Ok(Val::None);
        }
        let mut cleaned = world.call(&world.look_up("persistence.sqlite.conversation._store.titles:_TITLE_INVISIBLE_RE").await?, "sub", Args::new([text(""), world.call(&world.look_up("persistence.sqlite.conversation._store.titles:_TITLE_CONTROL_RE").await?, "sub", Args::new([text(""), call(world, "persistence.sqlite.conversation._store.titles:_sanitize_surrogates", Args::new([title.clone()])).await?])).await?])).await?;
        cleaned = world
            .call(
                &call(
                    world,
                    "re:sub",
                    Args::new([text("\\s+"), text(" "), cleaned.clone()]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&cleaned).await? {
            return Ok(Val::None);
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([cleaned.clone()])).await?,
            &world
                .look_up("persistence.sqlite.conversation._store.titles:MAX_TITLE_LENGTH")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("Title too long (");
shown_1 += &shown(world, &call(world, "builtins:len", Args::new([cleaned.clone()])).await?, ' ', "").await?;
shown_1.push_str(" chars, max ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.titles:MAX_TITLE_LENGTH").await?, ' ', "").await?;
shown_1.push_str(")");
Val::from(shown_1) }])).await?).await);
        }
        Ok(cleaned.clone())
    })
}

/// `persistence.sqlite.conversation._store.titles:_is_compression_ancestor`
fn is_compression_ancestor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let ancestor_id = locals.take("ancestor_id");
        let descendant_id = locals.take("descendant_id");
        if !world.is_true(&ancestor_id).await?
            || !world.is_true(&descendant_id).await?
            || (equal(world, &ancestor_id, &descendant_id).await?)
        {
            return Ok(Val::Bool(false));
        }
        let edge = op(
            world,
            Op::Add,
            &world
                .call(
                    &world
                        .look_up(
                            "persistence.sqlite.conversation._store.titles:_COMPRESSION_CHILD_SQL",
                        )
                        .await?,
                    "format",
                    Args::default().with("a", text("child")),
                )
                .await?,
            &call(
                world,
                "persistence.sqlite.conversation._store.titles:_non_continuation_child_sql",
                Args::new([text("child."), text("parent.id")]),
            )
            .await?,
        )
        .await?;
        Ok(Val::Bool(!world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("\n            WITH RECURSIVE ancestors(id) AS (\n                SELECT ?\n                UNION\n                SELECT parent.id\n                FROM ancestors a\n                JOIN sessions child ON child.id = a.id\n                JOIN sessions parent ON parent.id = child.parent_session_id\n                WHERE ");
shown_1 += &shown(world, &edge, ' ', "").await?;
shown_1.push_str("\n            )\n            SELECT 1 FROM ancestors WHERE id = ? AND id != ? LIMIT 1\n            ");
Val::from(shown_1) }, Val::tuple([descendant_id.clone(), ancestor_id.clone(), descendant_id.clone()])])).await?, "fetchone", Args::default()).await?.is_none()))
    })
}

/// `persistence.sqlite.conversation._store.titles:_set_session_title`
fn set_session_title(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let title = locals.shared("title");
        let source = locals.shared("source");
        call(world, "builtins:bool", Args::new([world.call(&holder.get(), "_execute_write", Args::new([world.closure("persistence.sqlite.conversation._store.titles:_set_session_title.<locals>.<lambda>", &[], set_session_title_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("holder", &holder), ("session_id", &session_id), ("source", &source), ("title", &title)])])).await?])).await
    })
}

/// `persistence.sqlite.conversation._store.titles:_set_session_title.<locals>.<lambda>`
fn set_session_title_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let source = locals.shared("source");
        let title = locals.shared("title");
        Ok(call(
            world,
            "persistence.sqlite.conversation._store.titles:_set_session_title_in_transaction",
            Args::new([holder.get(), conn.clone(), session_id.get(), title.get()])
                .with("source", source.get()),
        )
        .await?)
    })
}

/// `persistence.sqlite.conversation._store.titles:_set_session_title_in_transaction`
fn set_session_title_in_transaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let mut title = locals.take("title");
        let source = locals.take("source");
        title = call(
            world,
            "persistence.sqlite.conversation._store.titles:sanitize_title",
            Args::new([title.clone()]),
        )
        .await?;
        let is_user = Val::Bool(
            equal(
                world,
                &source,
                &world
                    .look_up("persistence.sqlite.conversation._store.titles:TITLE_SOURCE_USER")
                    .await?,
            )
            .await?,
        );
        let new_rank = if !world.is_true(&is_user).await? {
            call(
                world,
                "persistence.sqlite.conversation._store.titles:_title_rank",
                Args::new([source.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        let affected = list(vec![]);
        let current = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT title, title_source, hidden FROM sessions WHERE id = ?"),
                            Val::tuple([session_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if current.is_none() {
            return Ok(list(vec![]));
        }
        if (equal(
            world,
            &{
                let first_1 = item(world, &current, &text("title")).await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            },
            &world
                .look_up("persistence.sqlite.conversation._store.titles:CANONICAL_BOT_CHAT_TITLE")
                .await?,
        )
        .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:bool",
                        Args::new([item(world, &current, &text("hidden")).await?]),
                    )
                    .await?,
                )
                .await?
            && (!equal(
                world,
                &title,
                &world
                    .look_up(
                        "persistence.sqlite.conversation._store.titles:CANONICAL_BOT_CHAT_TITLE",
                    )
                    .await?,
            )
            .await?)
        {
            if world.is_true(&is_user).await? {
                return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("This is the bot's canonical Bot Chat — its name is its identity, and renaming it would orphan the conversation. To start fresh, create a new bot instead.")])).await?).await);
            }
            return Ok(list(vec![]));
        }
        if !new_rank.is_none()
            && (!item(world, &current, &text("title")).await?.is_none())
            && (ordered(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.titles:_title_rank",
                    Args::new([item(world, &current, &text("title_source")).await?]),
                )
                .await?,
                &new_rank,
                std::cmp::Ordering::is_ge,
            )
            .await?)
        {
            return Ok(list(vec![]));
        }
        if world.is_true(&title).await? {
            let cleared = call(
                world,
                "persistence.sqlite.conversation._store.titles:_resolve_title_conflict",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    title.clone(),
                ]),
            )
            .await?;
            if world.is_true(&cleared).await? {
                world
                    .call(&affected, "append", Args::new([cleared.clone()]))
                    .await?;
            }
        }
        let changed = world.get(&world.call(&conn, "execute", Args::new([text("UPDATE sessions SET title = ?, title_source = ? WHERE id = ? AND title IS ? AND title_source IS ?"), Val::tuple([title.clone(), if world.is_true(&title).await? { source.clone() } else { Val::None }, session_id.clone(), item(world, &current, &text("title")).await?, item(world, &current, &text("title_source")).await?])])).await?, "rowcount").await?;
        Ok(if world.is_true(&changed).await? {
            list({
                let mut all_2 = Vec::new();
                all_2.extend(world.items(&affected).await?);
                all_2.push(session_id.clone());
                all_2
            })
        } else {
            affected.clone()
        })
    })
}

/// `persistence.sqlite.conversation._store.titles:_resolve_title_conflict`
fn resolve_title_conflict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let title = locals.take("title");
        let conflict = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT id, archived, auto_archived, hidden, ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.titles:_EMPTY_SESSION_WHERE").await?, ' ', "").await?;
shown_1.push_str(" AS ghost FROM sessions WHERE title = ? AND id != ?");
Val::from(shown_1) }, Val::tuple([title.clone(), session_id.clone()])])).await?, "fetchone", Args::default()).await?;
        if !world.is_true(&conflict).await? {
            return Ok(Val::None);
        }
        let conflict_id = item(world, &conflict, &text("id")).await?;
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.conversation._store.titles:_is_compression_ancestor",
                    Args::new([holder.clone(), conn.clone()])
                        .with("ancestor_id", conflict_id.clone())
                        .with("descendant_id", session_id.clone()),
                )
                .await?,
            )
            .await?
        {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("UPDATE sessions SET title = NULL WHERE id = ?"),
                        Val::tuple([conflict_id.clone()]),
                    ]),
                )
                .await?;
            return Ok(conflict_id.clone());
        }
        let retired = {
            let first_2 = Val::Bool(equal(world, &title, &world.look_up("persistence.sqlite.conversation._store.titles:CANONICAL_BOT_CHAT_TITLE").await?).await?);
            if world.is_true(&first_2).await? {
                call(world, "persistence.sqlite.conversation._store.titles:bot_chat_title_released", Args::new([item(world, &conflict, &text("archived")).await?, item(world, &conflict, &text("auto_archived")).await?, item(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT end_reason FROM sessions WHERE id = ?"), Val::tuple([call(world, "persistence.sqlite.conversation._store.titles:_compression_tip_on", Args::new([holder.clone(), conn.clone(), conflict_id.clone()])).await?])])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?])).await?
            } else {
                first_2
            }
        };
        if world.is_true(&retired).await?
            || (world
                .is_true(&item(world, &conflict, &text("ghost")).await?)
                .await?
                && !(world
                    .is_true(&item(world, &conflict, &text("hidden")).await?)
                    .await?))
        {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("UPDATE sessions SET title = NULL, title_source = NULL WHERE id = ?"),
                        Val::tuple([conflict_id.clone()]),
                    ]),
                )
                .await?;
            return Ok(conflict_id.clone());
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:ValueError",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("Title '");
                    shown_3 += &shown(world, &title, ' ', "").await?;
                    shown_3.push_str("' is already in use by session ");
                    shown_3 += &shown(world, &conflict_id, ' ', "").await?;
                    Val::from(shown_3)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `persistence.sqlite.conversation._store.titles:set_session_title`
fn set_session_title_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let title = locals.take("title");
        call(
            world,
            "persistence.sqlite.conversation._store.titles:_set_session_title",
            Args::new([holder.clone(), session_id.clone(), title.clone()]).with(
                "source",
                world
                    .look_up("persistence.sqlite.conversation._store.titles:TITLE_SOURCE_USER")
                    .await?,
            ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.titles:set_auto_title`
fn set_auto_title(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let title = locals.take("title");
        let source = locals.take("source");
        if !contains(
            world,
            &Val::tuple([
                world
                    .look_up("persistence.sqlite.conversation._store.titles:TITLE_SOURCE_DERIVED")
                    .await?,
                world
                    .look_up("persistence.sqlite.conversation._store.titles:TITLE_SOURCE_LLM")
                    .await?,
            ]),
            &source,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("invalid automatic title source: ");
                        shown_1 += &shown(world, &source, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite.conversation._store.titles:_set_session_title",
            Args::new([holder.clone(), session_id.clone(), title.clone()])
                .with("source", source.clone()),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.titles:get_session_title`
fn get_session_title(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let row = world
            .call(
                &holder,
                "_read_one",
                Args::new([
                    text("SELECT title FROM sessions WHERE id = ?"),
                    Val::tuple([session_id.clone()]),
                ]),
            )
            .await?;
        Ok(if world.is_true(&row).await? {
            item(world, &row, &text("title")).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation._store.titles:get_session_title_source`
fn get_session_title_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let row = world
            .call(
                &holder,
                "_read_one",
                Args::new([
                    text("SELECT title, title_source FROM sessions WHERE id = ?"),
                    Val::tuple([session_id.clone()]),
                ]),
            )
            .await?;
        Ok(
            if world.is_true(&row).await? && (!item(world, &row, &text("title")).await?.is_none()) {
                item(world, &row, &text("title_source")).await?
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.conversation._store.titles:set_session_title_source`
fn set_session_title_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let source = locals.take("source");
        if !contains(
            world,
            &world
                .look_up("persistence.sqlite.conversation._store.titles:_TITLE_SOURCE_RANK")
                .await?,
            &source,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("invalid title source: ");
                        shown_1 += &shown(world, &source, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::Bool(ordered(world, &world.call(&holder, "_write_rowcount", Args::new([text("UPDATE sessions SET title_source = ? WHERE id = ? AND title IS NOT NULL"), Val::tuple([source.clone(), session_id.clone()])])).await?, &Val::Int(0), std::cmp::Ordering::is_gt).await?))
    })
}

/// `persistence.sqlite.conversation._store.titles:_retire_canonical_bot_chat_in_transaction`
fn retire_canonical_bot_chat_in_transaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let lineage = Val::tuple([session_id.clone(), session_id.clone()]);
        let held = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([op(world, Op::Add, &world.look_up("persistence.sqlite.conversation._store.titles:_LINEAGE_CTE_SQL").await?, &text("SELECT id FROM sessions WHERE id IN (SELECT id FROM lineage) AND title = ?")).await?, Val::tuple({ let mut all_4 = Vec::new();
all_4.extend(world.items(&lineage).await?);
all_4.push(world.look_up("persistence.sqlite.conversation._store.titles:CANONICAL_BOT_CHAT_TITLE").await?);
all_4 })])).await?, "fetchall", Args::default()).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_5] = unpack(world, &thing_3).await?;
                let sid = part_5;
                all_1.push(sid.clone());
            }
            all_1
        });
        if !world.is_true(&held).await? {
            return Ok(list(vec![]));
        }
        world.call(&conn, "execute", Args::new([op(world, Op::Add, &world.look_up("persistence.sqlite.conversation._store.titles:_LINEAGE_CTE_SQL").await?, &{ let mut shown_6 = String::new();
shown_6.push_str("UPDATE sessions SET end_reason = CASE WHEN end_reason IN (");
shown_6 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.titles:_RECOVERABLE_END_REASONS_SQL").await?, ' ', "").await?;
shown_6.push_str(") THEN NULL ELSE end_reason END, hidden = 0 WHERE id IN (SELECT id FROM lineage)");
Val::from(shown_6) }).await?, lineage.clone()])).await?;
        world
            .call(
                &conn,
                "executemany",
                Args::new([
                    text("UPDATE sessions SET title = NULL, title_source = NULL WHERE id = ?"),
                    list({
                        let mut all_7 = Vec::new();
                        let mut each_8 = Each::of(world, &held).await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let sid = thing_9;
                            all_7.push(Val::tuple([sid.clone()]));
                        }
                        all_7
                    }),
                ]),
            )
            .await?;
        Ok(held.clone())
    })
}

/// `persistence.sqlite.conversation._store.titles:get_session_by_title`
fn get_session_by_title(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let title = locals.take("title");
        let row = world.call(&holder, "_read_one", Args::new([text("SELECT s.*, COALESCE(sp.prompt, s.system_prompt) AS _system_prompt_resolved FROM sessions s LEFT JOIN system_prompts sp ON sp.hash = s.system_prompt_hash WHERE s.title = ?"), Val::tuple([title.clone()])])).await?;
        if !world.is_true(&row).await? {
            return Ok(Val::None);
        }
        let session = call(
            world,
            "persistence.sqlite.conversation._store.titles:_session_row_dict",
            Args::new([row.clone()]),
        )
        .await?;
        if (!equal(
            world,
            &title,
            &world
                .look_up("persistence.sqlite.conversation._store.titles:CANONICAL_BOT_CHAT_TITLE")
                .await?,
        )
        .await?)
            || !(world
                .is_true(
                    &world
                        .call(&session, "get", Args::new([text("archived")]))
                        .await?,
                )
                .await?)
        {
            return Ok(session.clone());
        }
        let tip_id = {
            let first_1 = call(
                world,
                "persistence.sqlite.conversation._store.titles:get_compression_tip",
                Args::new([holder.clone(), item(world, &session, &text("id")).await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                item(world, &session, &text("id")).await?
            }
        };
        let tip = if !equal(world, &tip_id, &item(world, &session, &text("id")).await?).await? {
            {
                let first_2 = call(
                    world,
                    "persistence.sqlite.conversation._store.titles:get_session",
                    Args::new([holder.clone(), tip_id.clone()]),
                )
                .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    session.clone()
                }
            }
        } else {
            session.clone()
        };
        let released = call(
            world,
            "persistence.sqlite.conversation._store.titles:bot_chat_title_released",
            Args::new([
                item(world, &session, &text("archived")).await?,
                world
                    .call(&session, "get", Args::new([text("auto_archived")]))
                    .await?,
                world
                    .call(&tip, "get", Args::new([text("end_reason")]))
                    .await?,
            ]),
        )
        .await?;
        Ok(if world.is_true(&released).await? {
            Val::None
        } else {
            session.clone()
        })
    })
}

/// `persistence.sqlite.conversation._store.titles:resolve_session_by_title`
fn resolve_session_by_title(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let title = locals.take("title");
        let exact = call(
            world,
            "persistence.sqlite.conversation._store.titles:get_session_by_title",
            Args::new([holder.clone(), title.clone()]),
        )
        .await?;
        if equal(
            world,
            &title,
            &world
                .look_up("persistence.sqlite.conversation._store.titles:CANONICAL_BOT_CHAT_TITLE")
                .await?,
        )
        .await?
        {
            return Ok(if !exact.is_none() {
                item(world, &exact, &text("id")).await?
            } else {
                Val::None
            });
        }
        let numbered = world.call(&holder, "_read_all", Args::new([text("SELECT id, title, started_at FROM sessions WHERE title LIKE ? ESCAPE '\\' ORDER BY started_at DESC"), Val::tuple([{ let mut shown_1 = String::new();
shown_1 += &shown(world, &call(world, "persistence.sqlite.conversation._store.titles:_escape_like", Args::new([title.clone()])).await?, ' ', "").await?;
shown_1.push_str(" #%");
Val::from(shown_1) }])])).await?;
        Ok(if world.is_true(&numbered).await? {
            item(
                world,
                &item(world, &numbered, &Val::Int(0)).await?,
                &text("id"),
            )
            .await?
        } else {
            if world.is_true(&exact).await? {
                item(world, &exact, &text("id")).await?
            } else {
                Val::None
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.titles:get_next_title_in_lineage`
fn get_next_title_in_lineage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let base_title = locals.shared("base_title");
        world.call(&holder, "_read_retrying_ioerr", Args::new([world.closure("persistence.sqlite.conversation._store.titles:get_next_title_in_lineage.<locals>.<lambda>", &[], get_next_title_in_lineage_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("base_title", &base_title)])])).await
    })
}

/// `persistence.sqlite.conversation._store.titles:get_next_title_in_lineage.<locals>.<lambda>`
fn get_next_title_in_lineage_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let base_title = locals.shared("base_title");
        Ok(call(
            world,
            "persistence.sqlite.conversation._store.titles:next_title_in_lineage",
            Args::new([conn.clone(), base_title.get()]),
        )
        .await?)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.titles:bot_chat_title_released",
        bot_chat_title_released
    ),
    code!(
        "persistence.sqlite.conversation._store.titles:sanitize_title",
        sanitize_title
    ),
    code!(
        "persistence.sqlite.conversation._store.titles:_is_compression_ancestor",
        is_compression_ancestor
    ),
    code!(
        "persistence.sqlite.conversation._store.titles:_set_session_title",
        set_session_title
    ),
    code!(
        "persistence.sqlite.conversation._store.titles:_set_session_title.<locals>.<lambda>",
        set_session_title_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.titles:_set_session_title_in_transaction",
        set_session_title_in_transaction
    ),
    code!(
        "persistence.sqlite.conversation._store.titles:_resolve_title_conflict",
        resolve_title_conflict
    ),
    code!(
        "persistence.sqlite.conversation._store.titles:set_session_title",
        set_session_title_2
    ),
    code!(
        "persistence.sqlite.conversation._store.titles:set_auto_title",
        set_auto_title
    ),
    code!(
        "persistence.sqlite.conversation._store.titles:get_session_title",
        get_session_title
    ),
    code!(
        "persistence.sqlite.conversation._store.titles:get_session_title_source",
        get_session_title_source
    ),
    code!(
        "persistence.sqlite.conversation._store.titles:set_session_title_source",
        set_session_title_source
    ),
    code!(
        "persistence.sqlite.conversation._store.titles:_retire_canonical_bot_chat_in_transaction",
        retire_canonical_bot_chat_in_transaction
    ),
    code!(
        "persistence.sqlite.conversation._store.titles:get_session_by_title",
        get_session_by_title
    ),
    code!(
        "persistence.sqlite.conversation._store.titles:resolve_session_by_title",
        resolve_session_by_title
    ),
    code!(
        "persistence.sqlite.conversation._store.titles:get_next_title_in_lineage",
        get_next_title_in_lineage
    ),
    code!(
        "persistence.sqlite.conversation._store.titles:get_next_title_in_lineage.<locals>.<lambda>",
        get_next_title_in_lineage_lambda
    ),
];
