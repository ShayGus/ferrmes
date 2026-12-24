//! `persistence.sqlite.conversation._store.compression` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.compression:_cooldown_row`
fn cooldown_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exists = locals.take("exists");
        let cooldown_until = locals.take("cooldown_until");
        let error = locals.take("error");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("session_exists"), exists.clone());
            new_1.put(
                text("cooldown_until"),
                if !cooldown_until.is_none() {
                    call(world, "builtins:float", Args::new([cooldown_until.clone()])).await?
                } else {
                    Val::None
                },
            );
            new_1.put(text("error"), error.clone());
            new_1.done()
        })
    })
}

/// `persistence.sqlite.conversation._store.compression:_walk_compression_chain`
fn walk_compression_chain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        let step = locals.take("step");
        let mut current = session_id.clone();
        let chain = if world.is_true(&current).await? {
            list(vec![current.clone()])
        } else {
            list(vec![])
        };
        let seen = call(world, "builtins:set", Args::new([chain.clone()])).await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([world
                    .look_up("persistence.sqlite.conversation._store.compression:_CHAIN_CAP")
                    .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _unused = thing_2;
            let row = world
                .call(&step, "__call__", Args::new([current.clone()]))
                .await?;
            let child_id = if !row.is_none() {
                item(world, &row, &text("id")).await?
            } else {
                Val::None
            };
            if !world.is_true(&child_id).await? || (contains(world, &seen, &child_id).await?) {
                return Ok(chain.clone());
            }
            world
                .call(&seen, "add", Args::new([child_id.clone()]))
                .await?;
            current = child_id.clone();
            world
                .call(&chain, "append", Args::new([child_id.clone()]))
                .await?;
        }
        Ok(chain.clone())
    })
}

/// `persistence.sqlite.conversation._store.compression:stamp_compression_ancestors`
fn stamp_compression_ancestors(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let row = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.compression:_CREATED_ROW_SQL").await?, Val::tuple([session_id.clone()])])).await?, "fetchone", Args::default()).await?;
        let surface = if world.is_true(&row).await? {
            item(world, &row, &text("created_source")).await?
        } else {
            Val::None
        };
        if contains(
            world,
            &world
                .look_up(
                    "persistence.sqlite.conversation._store.compression:_UNSET_CREATED_SOURCES",
                )
                .await?,
            &surface,
        )
        .await?
        {
            return Ok(Val::None);
        }
        if world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.compression:_UNSET_ANCESTOR_SQL").await?, Val::tuple([session_id.clone(), surface.clone(), world.look_up("persistence.sqlite.conversation._store.compression:_CHAIN_CAP").await?])])).await?, "fetchone", Args::default()).await?.is_none() {
return Ok(Val::None);
}
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                session_id.clone(),
                item(world, &row, &text("parent_session_id")).await?,
            ]),
        )
        .await?;
        let mut current = part_1;
        let mut parent_id = part_2;
        let mut each_3 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([world
                    .look_up("persistence.sqlite.conversation._store.compression:_CHAIN_CAP")
                    .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let _unused = thing_4;
            let parent = {
                let first_5 = parent_id.clone();
                if world.is_true(&first_5).await? {
                    world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.compression:_CREATED_ROW_SQL").await?, Val::tuple([parent_id.clone()])])).await?, "fetchone", Args::default()).await?
                } else {
                    first_5
                }
            };
            if !world.is_true(&parent).await? || (!contains(world, &Val::tuple({ let mut all_6 = Vec::new();
all_6.extend(world.items(&world.look_up("persistence.sqlite.conversation._store.compression:_UNSET_CREATED_SOURCES").await?).await?);
all_6.push(surface.clone());
all_6 }), &item(world, &parent, &text("created_source")).await?).await?) {
return Ok(Val::None);
}
            let step = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.compression:_CHAIN_STEP_SQL").await?, Val::tuple([parent_id.clone()])])).await?, "fetchone", Args::default()).await?;
            if step.is_none()
                || (!equal(world, &item(world, &step, &text("id")).await?, &current).await?)
            {
                return Ok(Val::None);
            }
            if !equal(
                world,
                &item(world, &parent, &text("created_source")).await?,
                &surface,
            )
            .await?
            {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("UPDATE sessions SET created_source = ? WHERE id = ?"),
                            Val::tuple([surface.clone(), parent_id.clone()]),
                        ]),
                    )
                    .await?;
            }
            let [part_7, part_8] = unpack(
                world,
                &Val::tuple([
                    parent_id.clone(),
                    item(world, &parent, &text("parent_session_id")).await?,
                ]),
            )
            .await?;
            current = part_7;
            parent_id = part_8;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.compression:reopen_if_explicitly_closed`
fn reopen_if_explicitly_closed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.shared("session_id");
        let provenance = locals.take("provenance");
        let patience_s = locals.take("patience_s");
        let non_continuation_child_filter_sql = Shared::of(world.look_up("persistence.sqlite.conversation._store.sessions:_NON_CONTINUATION_CHILD_FILTER_SQL").await?);
        if !world.is_true(&session_id.get()).await? {
            return Ok(Val::None);
        }
        let do_ = world.closure("persistence.sqlite.conversation._store.compression:reopen_if_explicitly_closed.<locals>._do", &[], reopen_if_explicitly_closed_do, vec![Param { name: "conn", kind: "", default: None }], &[("_NON_CONTINUATION_CHILD_FILTER_SQL", &non_continuation_child_filter_sql), ("session_id", &session_id)]);
        let reason = world
            .call(
                &holder,
                "_execute_write",
                Args::new([do_.clone()]).with("patience_s", patience_s.clone()),
            )
            .await?;
        if !reason.is_none() {
            world.call(&world.look_up("persistence.sqlite.conversation._store.compression:logger").await?, "warning", Args::new([text("Session %s carried a stale %r end stamp while %s; cleared so the conversation can compress and a later close is recorded (#106459)"), session_id.get(), reason.clone(), provenance.clone()])).await?;
        }
        Ok(reason.clone())
    })
}

/// `persistence.sqlite.conversation._store.compression:reopen_if_explicitly_closed.<locals>._do`
fn reopen_if_explicitly_closed_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let non_continuation_child_filter_sql = locals.shared("_NON_CONTINUATION_CHILD_FILTER_SQL");
        let session_id = locals.shared("session_id");
        let row = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.compression:_ENDED_ROW_SQL").await?, Val::tuple([session_id.get()])])).await?, "fetchone", Args::default()).await?;
        if row.is_none() || (item(world, &row, &text("ended_at")).await?.is_none()) {
            return Ok(Val::None);
        }
        let reason = item(world, &row, &text("end_reason")).await?;
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.conversation._store.compression:is_automatic_end_reason",
                    Args::new([reason.clone()]),
                )
                .await?,
            )
            .await?
            || (equal(world, &reason, &text("compression")).await?)
            || (contains(
                world,
                &world
                    .look_up(
                        "persistence.sqlite.conversation._store.compression:_BOUNDARY_END_REASONS",
                    )
                    .await?,
                &reason,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let superseded = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            op(
                                world,
                                Op::Add,
                                &op(
                                    world,
                                    Op::Add,
                                    &text("SELECT 1 FROM sessions WHERE parent_session_id = ?"),
                                    &world
                                        .call(
                                            &non_continuation_child_filter_sql.get(),
                                            "format",
                                            Args::default().with("alias", text("")),
                                        )
                                        .await?,
                                )
                                .await?,
                                &text(" LIMIT 1"),
                            )
                            .await?,
                            op(
                                world,
                                Op::Mul,
                                &Val::tuple([session_id.get()]),
                                &Val::Int(4),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if !superseded.is_none() {
            return Ok(Val::None);
        }
        world.call(&conn, "execute", Args::new([text("UPDATE sessions SET ended_at = NULL, end_reason = NULL WHERE id = ? AND ended_at = ? AND end_reason = ?"), Val::tuple([session_id.get(), item(world, &row, &text("ended_at")).await?, reason.clone()])])).await?;
        call(world, "builtins:str", Args::new([reason.clone()])).await
    })
}

/// `persistence.sqlite.conversation._store.compression:stamp_legacy_compression_chains`
fn stamp_legacy_compression_chains(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let do_ = world.closure("persistence.sqlite.conversation._store.compression:stamp_legacy_compression_chains.<locals>._do", &[], stamp_legacy_compression_chains_do, vec![Param { name: "conn", kind: "", default: None }], &[]);
        world
            .call(&holder, "_execute_write", Args::new([do_.clone()]))
            .await
    })
}

/// `persistence.sqlite.conversation._store.compression:stamp_legacy_compression_chains.<locals>._do`
fn stamp_legacy_compression_chains_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let before = world.get(&conn, "total_changes").await?;
        let mut each_1 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.compression:_UNSTAMPED_EDGE_CHILD_SQL").await?])).await?, "fetchall", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            call(
                world,
                "persistence.sqlite.conversation._store.compression:stamp_compression_ancestors",
                Args::new([conn.clone(), item(world, &row, &text("id")).await?]),
            )
            .await?;
        }
        op(
            world,
            Op::Sub,
            &world.get(&conn, "total_changes").await?,
            &before,
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.compression:find_live_compression_child`
fn find_live_compression_child(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let parent_session_id = locals.take("parent_session_id");
        let non_continuation_child_filter_sql = world.look_up("persistence.sqlite.conversation._store.sessions:_NON_CONTINUATION_CHILD_FILTER_SQL").await?;
        if !world.is_true(&parent_session_id).await? {
            return Ok(Val::None);
        }
        let mut rows = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
if !(world.is_true(&call(world, "persistence.sqlite.conversation._store.compression:_ended_by_compression", Args::new([world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.compression:_ENDED_ROW_SQL").await?, Val::tuple([parent_session_id.clone()])])).await?, "fetchone", Args::default()).await?])).await?).await?) {
return Ok(Flow::Return(Val::None));
}
rows = world.call(&world.call(&conn, "execute", Args::new([op(world, Op::Add, &op(world, Op::Add, &text("\n                SELECT s.*,\n                       COALESCE(sp.prompt, s.system_prompt)\n                           AS _system_prompt_resolved\n                FROM sessions s\n                LEFT JOIN system_prompts sp ON sp.hash = s.system_prompt_hash\n                WHERE s.parent_session_id = ?\n                  AND s.ended_at IS NULL\n                "), &world.call(&non_continuation_child_filter_sql, "format", Args::default().with("alias", text("s."))).await?).await?, &text("\n                ORDER BY s.started_at ASC\n                LIMIT 2\n                ")).await?, op(world, Op::Mul, &Val::tuple([parent_session_id.clone()]), &Val::Int(4)).await?])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(
            if equal(
                world,
                &call(world, "builtins:len", Args::new([rows.clone()])).await?,
                &Val::Int(1),
            )
            .await?
            {
                call(
                    world,
                    "persistence.sqlite.conversation._store.compression:_session_row_dict",
                    Args::new([item(world, &rows, &Val::Int(0)).await?]),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.conversation._store.compression:reopen_orphaned_compression_session`
fn reopen_orphaned_compression_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.shared("session_id");
        if !world.is_true(&session_id.get()).await? {
            return Ok(Val::Bool(false));
        }
        let do_ = world.closure("persistence.sqlite.conversation._store.compression:reopen_orphaned_compression_session.<locals>._do", &[], reopen_orphaned_compression_session_do, vec![Param { name: "conn", kind: "", default: None }], &[("session_id", &session_id)]);
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(&holder, "_execute_write", Args::new([do_.clone()]))
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.compression:reopen_orphaned_compression_session.<locals>._do`
fn reopen_orphaned_compression_session_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.shared("session_id");
        if !(world.is_true(&call(world, "persistence.sqlite.conversation._store.compression:_ended_by_compression", Args::new([world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.compression:_ENDED_ROW_SQL").await?, Val::tuple([session_id.get()])])).await?, "fetchone", Args::default()).await?])).await?).await?) {
return Ok(Val::Bool(false));
}
        let child = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.compression:_PUBLISHED_CONTINUATION_SQL").await?, Val::tuple([session_id.get()])])).await?, "fetchone", Args::default()).await?;
        if !child.is_none() {
            return Ok(Val::Bool(false));
        }
        let now = call(world, "time:time", Args::default()).await?;
        let lock_row = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.compression:_LOCK_ROW_SQL").await?, Val::tuple([session_id.get()])])).await?, "fetchone", Args::default()).await?;
        if !lock_row.is_none() {
            let expires_at = item(world, &lock_row, &text("expires_at")).await?;
            if expires_at.is_none()
                || (ordered(
                    world,
                    &call(world, "builtins:float", Args::new([expires_at.clone()])).await?,
                    &now,
                    std::cmp::Ordering::is_ge,
                )
                .await?)
            {
                return Ok(Val::Bool(false));
            }
            let deleted = world.call(&conn, "execute", Args::new([text("DELETE FROM compression_locks WHERE session_id = ? AND holder = ? AND expires_at = ?"), Val::tuple([session_id.get(), item(world, &lock_row, &text("holder")).await?, expires_at.clone()])])).await?;
            if !equal(world, &world.get(&deleted, "rowcount").await?, &Val::Int(1)).await? {
                return Ok(Val::Bool(false));
            }
        }
        let updated = world.call(&conn, "execute", Args::new([text("UPDATE sessions SET ended_at = NULL, end_reason = NULL WHERE id = ? AND ended_at IS NOT NULL AND end_reason = 'compression'"), Val::tuple([session_id.get()])])).await?;
        Ok(Val::Bool(
            equal(world, &world.get(&updated, "rowcount").await?, &Val::Int(1)).await?,
        ))
    })
}

/// `persistence.sqlite.conversation._store.compression:_publish_child_session_row`
fn publish_child_session_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let parent = locals.take("parent");
        let parent_session_id = locals.take("parent_session_id");
        let child_session_id = locals.take("child_session_id");
        let source = locals.take("source");
        let model = locals.take("model");
        let mut model_config = locals.take("model_config");
        let system_prompt = locals.take("system_prompt");
        let cwd = locals.take("cwd");
        let profile_name = locals.take("profile_name");
        let own_profile_name = world
            .look_up("persistence.sqlite.conversation._store.sessions:_own_profile_name")
            .await?;
        let parse_model_config = world
            .look_up("persistence.sqlite.conversation._store.sessions:_parse_model_config")
            .await?;
        let continuation = Val::Bool(
            !({
                let mut found_1 = false;
                let mut each_3 = Each::of(
                    world,
                    &Val::tuple([text("_branched_from"), text("_reset_from")]),
                )
                .await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let k = thing_4;
                    if contains(
                        world,
                        &{
                            let first_5 = model_config.clone();
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                NewDict::default().done()
                            }
                        },
                        &k,
                    )
                    .await?
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            }),
        );
        let carried = {
            let new_6 = NewDict::default();
            let mut each_7 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &parse_model_config,
                                "__call__",
                                Args::new([item(world, &parent, &text("model_config")).await?]),
                            )
                            .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                let key = part_9;
                let value = part_10;
                if !(world.is_true(&continuation).await? && (contains(world, &world.look_up("persistence.sqlite.conversation._store.compression:_CONVERSATION_MODEL_CONFIG_KEYS").await?, &key).await?)) { continue; }
                new_6.put(key.clone(), value.clone());
            }
            new_6.done()
        };
        model_config = {
            let new_11 = NewDict::default();
            new_11.all(&carried, world).await?;
            new_11
                .all(
                    &{
                        let first_12 = model_config.clone();
                        if world.is_true(&first_12).await? {
                            first_12
                        } else {
                            NewDict::default().done()
                        }
                    },
                    world,
                )
                .await?;
            new_11.done()
        };
        let system_prompt_hash = world
            .call(
                &holder,
                "_store_system_prompt",
                Args::new([conn.clone(), system_prompt.clone()]),
            )
            .await?;
        let created_surface = world
            .look_up("session_rules.surfaces:created_surface")
            .await?;
        let created_source = {
            let first_13 = world
                .call(
                    &created_surface,
                    "__call__",
                    Args::new([item(world, &parent, &text("created_source")).await?]),
                )
                .await?;
            if world.is_true(&first_13).await? {
                first_13
            } else {
                world
                    .call(&created_surface, "__call__", Args::new([source.clone()]))
                    .await?
            }
        };
        let inherit_project = Val::Bool(
            !contains(
                world,
                &{
                    let first_14 = model_config.clone();
                    if world.is_true(&first_14).await? {
                        first_14
                    } else {
                        NewDict::default().done()
                    }
                },
                &text("_reset_from"),
            )
            .await?,
        );
        world.call(&conn, "execute", Args::new([text("INSERT INTO sessions (\n                   id, source, created_source, model, model_config, system_prompt,\n                   system_prompt_hash, tool_names,\n                   parent_session_id, cwd, git_branch, git_repo_root,\n                   profile_name, user_id, session_key, chat_id, chat_type,\n                   thread_id, display_name, origin_json, pinned, started_at,\n                   archived, auto_archived, project_id\n                ) VALUES (?, ?, ?, ?, ?, NULL, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"), Val::tuple([child_session_id.clone(), source.clone(), created_source.clone(), model.clone(), if world.is_true(&model_config).await? { call(world, "json:dumps", Args::new([model_config.clone()])).await? } else { Val::None }, system_prompt_hash.clone(), item(world, &parent, &text("tool_names")).await?, parent_session_id.clone(), { let first_15 = cwd.clone();
if world.is_true(&first_15).await? { first_15 } else { item(world, &parent, &text("cwd")).await? } }, item(world, &parent, &text("git_branch")).await?, item(world, &parent, &text("git_repo_root")).await?, { let first_17 = profile_name.clone();
if world.is_true(&first_17).await? { first_17 } else { { let first_16 = item(world, &parent, &text("profile_name")).await?;
if world.is_true(&first_16).await? { first_16 } else { world.call(&own_profile_name, "__call__", Args::new([holder.clone()])).await? } } } }, item(world, &parent, &text("user_id")).await?, item(world, &parent, &text("session_key")).await?, item(world, &parent, &text("chat_id")).await?, item(world, &parent, &text("chat_type")).await?, item(world, &parent, &text("thread_id")).await?, item(world, &parent, &text("display_name")).await?, item(world, &parent, &text("origin_json")).await?, if world.is_true(&continuation).await? { call(world, "builtins:int", Args::new([{ let first_18 = item(world, &parent, &text("pinned")).await?;
if world.is_true(&first_18).await? { first_18 } else { Val::Int(0) } }])).await? } else { Val::Int(0) }, call(world, "time:time", Args::default()).await?, if world.is_true(&continuation).await? { { let first_19 = item(world, &parent, &text("archived")).await?;
if world.is_true(&first_19).await? { first_19 } else { Val::Int(0) } } } else { Val::Int(0) }, if world.is_true(&continuation).await? { { let first_20 = item(world, &parent, &text("auto_archived")).await?;
if world.is_true(&first_20).await? { first_20 } else { Val::Int(0) } } } else { Val::Int(0) }, if world.is_true(&inherit_project).await? { item(world, &parent, &text("project_id")).await? } else { Val::None }])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.compression:publish_compression_child`
fn publish_compression_child(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let parent_session_id = locals.shared("parent_session_id");
        let child_session_id = locals.shared("child_session_id");
        let source = locals.shared("source");
        let messages = locals.shared("messages");
        let model = locals.shared("model");
        let model_config = locals.shared("model_config");
        let system_prompt = locals.shared("system_prompt");
        let cwd = locals.shared("cwd");
        let profile_name = locals.shared("profile_name");
        let compression_lock_holder = locals.shared("compression_lock_holder");
        let require_compression_lease = locals.shared("require_compression_lease");
        let require_lease_refresh = locals.shared("require_lease_refresh");
        let lease_ttl_seconds = locals.shared("lease_ttl_seconds");
        let watermark = locals.shared("watermark");
        let watermark_ceiling = locals.shared("watermark_ceiling");
        call(world, "persistence.sqlite.conversation._store.compression:_execute_transcript_write", Args::new([holder.get(), world.closure("persistence.sqlite.conversation._store.compression:publish_compression_child.<locals>.<lambda>", &[], publish_compression_child_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("child_session_id", &child_session_id), ("compression_lock_holder", &compression_lock_holder), ("cwd", &cwd), ("holder", &holder), ("lease_ttl_seconds", &lease_ttl_seconds), ("messages", &messages), ("model", &model), ("model_config", &model_config), ("parent_session_id", &parent_session_id), ("profile_name", &profile_name), ("require_compression_lease", &require_compression_lease), ("require_lease_refresh", &require_lease_refresh), ("source", &source), ("system_prompt", &system_prompt), ("watermark", &watermark), ("watermark_ceiling", &watermark_ceiling)]), messages.get()])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.compression:publish_compression_child.<locals>.<lambda>`
fn publish_compression_child_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let child_session_id = locals.shared("child_session_id");
        let compression_lock_holder = locals.shared("compression_lock_holder");
        let cwd = locals.shared("cwd");
        let holder = locals.shared("holder");
        let lease_ttl_seconds = locals.shared("lease_ttl_seconds");
        let messages = locals.shared("messages");
        let model = locals.shared("model");
        let model_config = locals.shared("model_config");
        let parent_session_id = locals.shared("parent_session_id");
        let profile_name = locals.shared("profile_name");
        let require_compression_lease = locals.shared("require_compression_lease");
        let require_lease_refresh = locals.shared("require_lease_refresh");
        let source = locals.shared("source");
        let system_prompt = locals.shared("system_prompt");
        let watermark = locals.shared("watermark");
        let watermark_ceiling = locals.shared("watermark_ceiling");
        Ok(call(
            world,
            "persistence.sqlite.conversation._store.compression:_publish_compression_child_on_conn",
            Args::new([holder.get(), conn.clone()])
                .with("parent_session_id", parent_session_id.get())
                .with("child_session_id", child_session_id.get())
                .with("source", source.get())
                .with("messages", messages.get())
                .with("model", model.get())
                .with("model_config", model_config.get())
                .with("system_prompt", system_prompt.get())
                .with("cwd", cwd.get())
                .with("profile_name", profile_name.get())
                .with("compression_lock_holder", compression_lock_holder.get())
                .with("require_compression_lease", require_compression_lease.get())
                .with("require_lease_refresh", require_lease_refresh.get())
                .with("lease_ttl_seconds", lease_ttl_seconds.get())
                .with("watermark", watermark.get())
                .with("watermark_ceiling", watermark_ceiling.get()),
        )
        .await?)
    })
}

/// `persistence.sqlite.conversation._store.compression:_publish_compression_child_on_conn`
fn publish_compression_child_on_conn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let parent_session_id = locals.take("parent_session_id");
        let child_session_id = locals.take("child_session_id");
        let source = locals.take("source");
        let messages = locals.take("messages");
        let model = locals.take("model");
        let model_config = locals.take("model_config");
        let system_prompt = locals.take("system_prompt");
        let cwd = locals.take("cwd");
        let profile_name = locals.take("profile_name");
        let compression_lock_holder = locals.take("compression_lock_holder");
        let require_compression_lease = locals.take("require_compression_lease");
        let require_lease_refresh = locals.take("require_lease_refresh");
        let lease_ttl_seconds = locals.take("lease_ttl_seconds");
        let watermark = locals.take("watermark");
        let watermark_ceiling = locals.take("watermark_ceiling");
        let compressionsessionbusyerror = world
            .look_up("persistence.sqlite._state.errors:CompressionSessionBusyError")
            .await?;
        let unarchive_auto_archived_lineage = world
            .look_up(
                "persistence.sqlite.conversation._store.sessions:_unarchive_auto_archived_lineage",
            )
            .await?;
        if world.is_true(&require_lease_refresh).await?
            && world.is_true(&compression_lock_holder).await?
        {
            world.call(&conn, "execute", Args::new([text("UPDATE compression_locks SET expires_at = ? WHERE session_id = ? AND holder = ?"), Val::tuple([op(world, Op::Add, &call(world, "time:time", Args::default()).await?, &lease_ttl_seconds).await?, parent_session_id.clone(), compression_lock_holder.clone()])])).await?;
        }
        let lock_row = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.compression:_LOCK_ROW_SQL").await?, Val::tuple([parent_session_id.clone()])])).await?, "fetchone", Args::default()).await?;
        if world.is_true(&require_compression_lease).await?
            && (lock_row.is_none()
                || !world.is_true(&compression_lock_holder).await?
                || (!equal(
                    world,
                    &item(world, &lock_row, &text("holder")).await?,
                    &compression_lock_holder,
                )
                .await?)
                || (ordered(
                    world,
                    &call(
                        world,
                        "builtins:float",
                        Args::new([item(world, &lock_row, &text("expires_at")).await?]),
                    )
                    .await?,
                    &call(world, "time:time", Args::default()).await?,
                    std::cmp::Ordering::is_le,
                )
                .await?))
        {
            return Err(raised(
                world,
                &world
                    .call(
                        &compressionsessionbusyerror,
                        "__call__",
                        Args::new([{
                            let mut shown_1 = String::new();
                            shown_1.push_str("Compression lease lost before publication: ");
                            shown_1 += &shown(world, &parent_session_id, ' ', "").await?;
                            Val::from(shown_1)
                        }]),
                    )
                    .await?,
            )
            .await);
        }
        let parent = world.call(&world.call(&conn, "execute", Args::new([text("SELECT ended_at, end_reason, cwd, git_branch, git_repo_root,\n                      user_id, session_key, chat_id, chat_type,\n                      thread_id, display_name, origin_json, profile_name, tool_names,\n                      archived, auto_archived, pinned, model_config, created_source,\n                      project_id\n               FROM sessions WHERE id = ?"), Val::tuple([parent_session_id.clone()])])).await?, "fetchone", Args::default()).await?;
        if parent.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("Compression parent not found: ");
                        shown_2 += &shown(world, &parent_session_id, ' ', "").await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !item(world, &parent, &text("ended_at")).await?.is_none() {
            if !(world.is_true(&call(world, "persistence.sqlite.conversation._store.compression:is_automatic_end_reason", Args::new([item(world, &parent, &text("end_reason")).await?])).await?).await?) {
return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("Compression parent already ended: ");
shown_3 += &shown(world, &parent_session_id, ' ', "").await?;
Val::from(shown_3) }])).await?).await);
}
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("UPDATE sessions SET ended_at = NULL, end_reason = NULL WHERE id = ?"),
                        Val::tuple([parent_session_id.clone()]),
                    ]),
                )
                .await?;
        }
        if !world.is_true(&messages).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("Compression child handoff must not be empty")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite.conversation._store.compression:_publish_child_session_row",
            Args::new([holder.clone(), conn.clone(), parent.clone()])
                .with("parent_session_id", parent_session_id.clone())
                .with("child_session_id", child_session_id.clone())
                .with("source", source.clone())
                .with("model", model.clone())
                .with("model_config", model_config.clone())
                .with("system_prompt", system_prompt.clone())
                .with("cwd", cwd.clone())
                .with("profile_name", profile_name.clone()),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.compression:_carry_parent_timestamps",
            Args::new([
                holder.clone(),
                conn.clone(),
                parent_session_id.clone(),
                messages.clone(),
            ]),
        )
        .await?;
        let mut tail_ids = list(vec![]);
        let mut tail_tool_calls = Val::Int(0);
        if !watermark.is_none() {
            let bounded = Val::Bool(!watermark_ceiling.is_none());
            let [part_6, part_7] = unpack(world, &call(world, "persistence.sqlite.conversation._store.compression:_tail_rows_after_watermark", Args::new([holder.clone(), conn.clone(), { let mut shown_4 = String::new();
shown_4.push_str("SELECT id, tool_calls FROM messages WHERE session_id = ? AND active = 1 AND id > ?");
shown_4 += &shown(world, &if world.is_true(&bounded).await? { text(" AND id <= ?") } else { text("") }, ' ', "").await?;
shown_4.push_str(" ORDER BY id");
Val::from(shown_4) }, list({ let mut all_5 = Vec::new();
all_5.push(parent_session_id.clone());
all_5.push(call(world, "builtins:int", Args::new([watermark.clone()])).await?);
all_5.extend(world.items(&if world.is_true(&bounded).await? { list(vec![call(world, "builtins:int", Args::new([watermark_ceiling.clone()])).await?]) } else { list(vec![]) }).await?);
all_5 })])).await?).await?;
            tail_ids = part_6;
            tail_tool_calls = part_7;
        }
        call(world, "persistence.sqlite.conversation._store.compression:_stamp_compaction_summary_timestamps", Args::new([messages.clone()]).with("cloned_after_ts", call(world, "persistence.sqlite.conversation._store.compression:_min_timestamp", Args::new([conn.clone(), tail_ids.clone()])).await?)).await?;
        let [part_8, part_9] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.compression:_insert_message_rows",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    child_session_id.clone(),
                    messages.clone(),
                ])
                .with(
                    "originals",
                    call(
                        world,
                        "persistence.sqlite.conversation._store.compression:carried_text",
                        Args::new([conn.clone(), parent_session_id.clone(), messages.clone()]),
                    )
                    .await?,
                ),
            )
            .await?,
        )
        .await?;
        let mut total_messages = part_8;
        let mut total_tool_calls = part_9;
        if !watermark.is_none() {
            if world.is_true(&tail_ids).await? {
                call(
                    world,
                    "persistence.sqlite.conversation._store.compression:_clone_message_rows",
                    Args::new([holder.clone(), conn.clone(), tail_ids.clone()])
                        .with("session_id", child_session_id.clone()),
                )
                .await?;
                total_messages = change(
                    world,
                    Op::Add,
                    &total_messages,
                    &call(world, "builtins:len", Args::new([tail_ids.clone()])).await?,
                )
                .await?;
                total_tool_calls =
                    change(world, Op::Add, &total_tool_calls, &tail_tool_calls).await?;
            }
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET message_count = ?, tool_call_count = ? WHERE id = ?"),
                    Val::tuple([
                        total_messages.clone(),
                        total_tool_calls.clone(),
                        child_session_id.clone(),
                    ]),
                ]),
            )
            .await?;
        let updated = world.call(&conn, "execute", Args::new([text("UPDATE sessions SET ended_at = ?, end_reason = 'compression' WHERE id = ? AND ended_at IS NULL"), Val::tuple([call(world, "time:time", Args::default()).await?, parent_session_id.clone()])])).await?;
        if !equal(world, &world.get(&updated, "rowcount").await?, &Val::Int(1)).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let mut shown_10 = String::new();
                        shown_10.push_str("Compression parent changed during publication: ");
                        shown_10 += &shown(world, &parent_session_id, ' ', "").await?;
                        Val::from(shown_10)
                    }]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite.conversation._store.compression:stamp_compression_ancestors",
            Args::new([conn.clone(), child_session_id.clone()]),
        )
        .await?;
        let advance_local_target = world
            .look_up("persistence.sqlite.conversation._store.local_lineage:advance_local_target")
            .await?;
        world
            .call(
                &advance_local_target,
                "__call__",
                Args::new([
                    conn.clone(),
                    parent_session_id.clone(),
                    child_session_id.clone(),
                ]),
            )
            .await?;
        if world
            .is_true(&item(world, &parent, &text("archived")).await?)
            .await?
        {
            world
                .call(
                    &unarchive_auto_archived_lineage,
                    "__call__",
                    Args::new([conn.clone(), child_session_id.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.compression:_write_sql_logged`
fn write_sql_logged(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let op_ = locals.take("op");
        let session_id = locals.take("session_id");
        let sql = locals.take("sql");
        let params = locals.take("params");
        let mut done_1 = block(async {
            world
                .call(
                    &holder,
                    "_write_sql",
                    Args::new([sql.clone(), params.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.look_up("sqlite3:Error").await?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up(
                                    "persistence.sqlite.conversation._store.compression:logger",
                                )
                                .await?,
                            "warning",
                            Args::new([
                                text("%s(%s) failed: %s"),
                                op_.clone(),
                                session_id.clone(),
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

/// `persistence.sqlite.conversation._store.compression:record_compression_failure_cooldown`
fn record_compression_failure_cooldown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let cooldown_until = locals.take("cooldown_until");
        let error = locals.take("error");
        if !world.is_true(&session_id).await? {
            return Ok(Val::None);
        }
        call(world, "persistence.sqlite.conversation._store.compression:_write_sql_logged", Args::new([holder.clone(), text("record_compression_failure_cooldown"), session_id.clone(), text("UPDATE sessions SET compression_failure_cooldown_until = CASE WHEN compression_failure_cooldown_until IS NOT NULL  AND compression_failure_cooldown_until > ? THEN compression_failure_cooldown_until ELSE ? END, compression_failure_error = ? WHERE id = ?"), Val::tuple([cooldown_until.clone(), cooldown_until.clone(), error.clone(), session_id.clone()])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.compression:get_compression_failure_cooldown`
fn get_compression_failure_cooldown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let now = call(world, "time:time", Args::default()).await?;
        let row = if world.is_true(&session_id).await? {
            world.call(&holder, "_read_one", Args::new([world.look_up("persistence.sqlite.conversation._store.compression:_COOLDOWN_ROW_SQL").await?, Val::tuple([session_id.clone()])])).await?
        } else {
            Val::None
        };
        if row.is_none()
            || (item(world, &row, &Val::Int(0)).await?.is_none())
            || (ordered(
                world,
                &call(
                    world,
                    "builtins:float",
                    Args::new([item(world, &row, &Val::Int(0)).await?]),
                )
                .await?,
                &now,
                std::cmp::Ordering::is_le,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("cooldown_until"),
                call(
                    world,
                    "builtins:float",
                    Args::new([item(world, &row, &Val::Int(0)).await?]),
                )
                .await?,
            );
            new_1.put(
                text("remaining_seconds"),
                op(
                    world,
                    Op::Sub,
                    &call(
                        world,
                        "builtins:float",
                        Args::new([item(world, &row, &Val::Int(0)).await?]),
                    )
                    .await?,
                    &now,
                )
                .await?,
            );
            new_1.put(text("error"), item(world, &row, &Val::Int(1)).await?);
            new_1.done()
        })
    })
}

/// `persistence.sqlite.conversation._store.compression:get_compression_failure_cooldown_row`
fn get_compression_failure_cooldown_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let row = if world.is_true(&session_id).await? {
            world.call(&holder, "_read_one", Args::new([world.look_up("persistence.sqlite.conversation._store.compression:_COOLDOWN_ROW_SQL").await?, Val::tuple([session_id.clone()])])).await?
        } else {
            Val::None
        };
        Ok(if row.is_none() {
            call(
                world,
                "persistence.sqlite.conversation._store.compression:_cooldown_row",
                Args::new([Val::Bool(false), Val::None, Val::None]),
            )
            .await?
        } else {
            call(
                world,
                "persistence.sqlite.conversation._store.compression:_cooldown_row",
                Args::new([
                    Val::Bool(true),
                    item(world, &row, &Val::Int(0)).await?,
                    item(world, &row, &Val::Int(1)).await?,
                ]),
            )
            .await?
        })
    })
}

/// `persistence.sqlite.conversation._store.compression:restore_compression_failure_cooldown_row`
fn restore_compression_failure_cooldown_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.shared("session_id");
        let snapshot = locals.take("snapshot");
        if !(world
            .is_true(
                &world
                    .call(
                        &snapshot,
                        "get",
                        Args::new([text("session_exists"), Val::Bool(false)]),
                    )
                    .await?,
            )
            .await?)
        {
            if world.is_true(&world.call(&call(world, "persistence.sqlite.conversation._store.compression:get_compression_failure_cooldown_row", Args::new([holder.clone(), session_id.get()])).await?, "get", Args::new([text("session_exists"), Val::Bool(false)])).await?).await? {
return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([text("cannot restore absent compression cooldown row: session now exists")])).await?).await);
}
            return Ok(Val::None);
        }
        let deadline = Shared::of(
            world
                .call(&snapshot, "get", Args::new([text("cooldown_until")]))
                .await?,
        );
        let error = Shared::of(
            world
                .call(&snapshot, "get", Args::new([text("error")]))
                .await?,
        );
        let do_ = world.closure("persistence.sqlite.conversation._store.compression:restore_compression_failure_cooldown_row.<locals>._do", &[], restore_compression_failure_cooldown_row_do, vec![Param { name: "conn", kind: "", default: None }], &[("deadline", &deadline), ("error", &error), ("session_id", &session_id)]);
        if !(world
            .is_true(
                &world
                    .call(&holder, "_execute_write", Args::new([do_.clone()]))
                    .await?,
            )
            .await?)
        {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite.conversation._store.compression:logger")
                        .await?,
                    "warning",
                    Args::new([
                        text("compression cooldown rollback session missing: %s"),
                        session_id.get(),
                    ]),
                )
                .await?;
            return Ok(Val::None);
        }
        let actual = call(world, "persistence.sqlite.conversation._store.compression:get_compression_failure_cooldown_row", Args::new([holder.clone(), session_id.get()])).await?;
        let expected = call(
            world,
            "persistence.sqlite.conversation._store.compression:_cooldown_row",
            Args::new([Val::Bool(true), deadline.get(), error.get()]),
        )
        .await?;
        if !equal(world, &actual, &expected).await? {
            if !(world
                .is_true(
                    &world
                        .call(
                            &actual,
                            "get",
                            Args::new([text("session_exists"), Val::Bool(false)]),
                        )
                        .await?,
                )
                .await?)
            {
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.conversation._store.compression:logger")
                            .await?,
                        "warning",
                        Args::new([
                            text("compression cooldown rollback session missing after restore: %s"),
                            session_id.get(),
                        ]),
                    )
                    .await?;
                return Ok(Val::None);
            }
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str(
                            "compression cooldown rollback verification failed: expected=",
                        );
                        shown_1 += &shown(world, &expected, 'r', "").await?;
                        shown_1.push_str(", actual=");
                        shown_1 += &shown(world, &actual, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.compression:restore_compression_failure_cooldown_row.<locals>._do`
fn restore_compression_failure_cooldown_row_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let deadline = locals.shared("deadline");
        let error = locals.shared("error");
        let session_id = locals.shared("session_id");
        let cursor = world.call(&conn, "execute", Args::new([text("UPDATE sessions SET compression_failure_cooldown_until = ?, compression_failure_error = ? WHERE id = ?"), Val::tuple([deadline.get(), error.get(), session_id.get()])])).await?;
        Ok(Val::Bool(
            equal(world, &world.get(&cursor, "rowcount").await?, &Val::Int(1)).await?,
        ))
    })
}

/// `persistence.sqlite.conversation._store.compression:clear_compression_failure_cooldown`
fn clear_compression_failure_cooldown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        if !world.is_true(&session_id).await? {
            return Ok(Val::None);
        }
        call(world, "persistence.sqlite.conversation._store.compression:_write_sql_logged", Args::new([holder.clone(), text("clear_compression_failure_cooldown"), session_id.clone(), text("UPDATE sessions SET compression_failure_cooldown_until = NULL, compression_failure_error = NULL WHERE id = ?"), Val::tuple([session_id.clone()])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.compression:_read_session_number`
fn read_session_number(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let column = locals.take("column");
        let session_id = locals.take("session_id");
        let cast = locals.take("cast");
        let zero = locals.take("zero");
        let row = if world.is_true(&session_id).await? {
            world
                .call(
                    &holder,
                    "_read_one",
                    Args::new([
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("SELECT ");
                            shown_1 += &shown(world, &column, ' ', "").await?;
                            shown_1.push_str(" FROM sessions WHERE id = ?");
                            Val::from(shown_1)
                        },
                        Val::tuple([session_id.clone()]),
                    ]),
                )
                .await?
        } else {
            Val::None
        };
        let mut done_2 = block(async {
            return Ok(Flow::Return(if row.is_none() {
                zero.clone()
            } else {
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        zero.clone(),
                        world
                            .call(
                                &cast,
                                "__call__",
                                Args::new([{
                                    let first_3 = item(world, &row, &Val::Int(0)).await?;
                                    if world.is_true(&first_3).await? {
                                        first_3
                                    } else {
                                        zero.clone()
                                    }
                                }]),
                            )
                            .await?,
                    ]),
                )
                .await?
            }));
        })
        .await;
        if let Err(error_4) = &done_2 {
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
                done_2 = block(async {
                    return Ok(Flow::Return(zero.clone()));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.compression:_write_session_column`
fn write_session_column(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let column = locals.take("column");
        let session_id = locals.take("session_id");
        let value = locals.take("value");
        world
            .call(
                &holder,
                "_write_sql",
                Args::new([
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("UPDATE sessions SET ");
                        shown_1 += &shown(world, &column, ' ', "").await?;
                        shown_1.push_str(" = ? WHERE id = ?");
                        Val::from(shown_1)
                    },
                    Val::tuple([value.clone(), session_id.clone()]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.compression:get_compression_fallback_streak`
fn get_compression_fallback_streak(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        call(
            world,
            "persistence.sqlite.conversation._store.compression:_read_session_number",
            Args::new([
                holder.clone(),
                text("compression_fallback_streak"),
                session_id.clone(),
                world.name("builtins:int")?,
                Val::Int(0),
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.compression:set_compression_fallback_streak`
fn set_compression_fallback_streak(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let streak = locals.take("streak");
        if world.is_true(&session_id).await? {
            call(
                world,
                "persistence.sqlite.conversation._store.compression:_write_session_column",
                Args::new([
                    holder.clone(),
                    text("compression_fallback_streak"),
                    session_id.clone(),
                    call(
                        world,
                        "builtins:max",
                        Args::new([
                            Val::Int(0),
                            call(world, "builtins:int", Args::new([streak.clone()])).await?,
                        ]),
                    )
                    .await?,
                ]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.compression:get_compression_ineffective_count`
fn get_compression_ineffective_count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        call(
            world,
            "persistence.sqlite.conversation._store.compression:_read_session_number",
            Args::new([
                holder.clone(),
                text("compression_ineffective_count"),
                session_id.clone(),
                world.name("builtins:int")?,
                Val::Int(0),
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.compression:set_compression_ineffective_count`
fn set_compression_ineffective_count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let count = locals.take("count");
        if world.is_true(&session_id).await? {
            call(
                world,
                "persistence.sqlite.conversation._store.compression:_write_session_column",
                Args::new([
                    holder.clone(),
                    text("compression_ineffective_count"),
                    session_id.clone(),
                    call(
                        world,
                        "builtins:max",
                        Args::new([
                            Val::Int(0),
                            call(world, "builtins:int", Args::new([count.clone()])).await?,
                        ]),
                    )
                    .await?,
                ]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.compression:get_compression_recovery_deadline`
fn get_compression_recovery_deadline(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        call(
            world,
            "persistence.sqlite.conversation._store.compression:_read_session_number",
            Args::new([
                holder.clone(),
                text("compression_recovery_deadline"),
                session_id.clone(),
                world.name("builtins:float")?,
                Val::Float(0.0),
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.compression:set_compression_recovery_deadline`
fn set_compression_recovery_deadline(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let deadline = locals.take("deadline");
        if !world.is_true(&session_id).await? {
            return Ok(Val::None);
        }
        let mut normalized = Val::None;
        let mut done_1 = block(async {
            normalized = call(
                world,
                "builtins:max",
                Args::new([
                    Val::Float(0.0),
                    call(
                        world,
                        "builtins:float",
                        Args::new([{
                            let first_2 = deadline.clone();
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                Val::Float(0.0)
                            }
                        }]),
                    )
                    .await?,
                ]),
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
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    normalized = Val::Float(0.0);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        call(
            world,
            "persistence.sqlite.conversation._store.compression:_write_session_column",
            Args::new([
                holder.clone(),
                text("compression_recovery_deadline"),
                session_id.clone(),
                {
                    let first_4 = normalized.clone();
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        Val::None
                    }
                },
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.compression:get_compression_overload_streak`
fn get_compression_overload_streak(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        call(
            world,
            "persistence.sqlite.conversation._store.compression:_read_session_number",
            Args::new([
                holder.clone(),
                text("compression_overload_streak"),
                session_id.clone(),
                world.name("builtins:int")?,
                Val::Int(0),
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.compression:set_compression_overload_streak`
fn set_compression_overload_streak(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let streak = locals.take("streak");
        if world.is_true(&session_id).await? {
            call(
                world,
                "persistence.sqlite.conversation._store.compression:_write_session_column",
                Args::new([
                    holder.clone(),
                    text("compression_overload_streak"),
                    session_id.clone(),
                    call(
                        world,
                        "builtins:max",
                        Args::new([
                            Val::Int(0),
                            call(world, "builtins:int", Args::new([streak.clone()])).await?,
                        ]),
                    )
                    .await?,
                ]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.compression:increment_compression_overload_streak`
fn increment_compression_overload_streak(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.shared("session_id");
        if !world.is_true(&session_id.get()).await? {
            return Ok(Val::None);
        }
        let do_ = world.closure("persistence.sqlite.conversation._store.compression:increment_compression_overload_streak.<locals>._do", &[], increment_compression_overload_streak_do, vec![Param { name: "conn", kind: "", default: None }], &[("session_id", &session_id)]);
        world
            .call(&holder, "_execute_write", Args::new([do_.clone()]))
            .await
    })
}

/// `persistence.sqlite.conversation._store.compression:increment_compression_overload_streak.<locals>._do`
fn increment_compression_overload_streak_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.shared("session_id");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("UPDATE sessions SET compression_overload_streak = compression_overload_streak + 1 WHERE id = ? RETURNING compression_overload_streak"), Val::tuple([session_id.get()])])).await?, "fetchone", Args::default()).await?;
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

/// `persistence.sqlite.conversation._store.compression:_session_turn_lease_key_on_conn`
fn session_turn_lease_key_on_conn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.shared("conn");
        let session_id = locals.take("session_id");
        if !world.is_true(&session_id).await? {
            return Ok(session_id.clone());
        }
        let row = world.closure("persistence.sqlite.conversation._store.compression:_session_turn_lease_key_on_conn.<locals>._row", &[], session_turn_lease_key_on_conn_row, vec![Param { name: "sid", kind: "", default: None }], &[("conn", &conn)]);
        let mut current = world
            .call(&row, "__call__", Args::new([session_id.clone()]))
            .await?;
        let seen = set(world, vec![session_id.clone()]).await?;
        while world.is_true(&current).await? {
            let parent_id = world
                .call(&current, "get", Args::new([text("parent_session_id")]))
                .await?;
            if !world.is_true(&parent_id).await? || (contains(world, &seen, &parent_id).await?) || world.is_true(&call(world, "persistence.sqlite.conversation._store.compression:_is_explicit_fork_child_row", Args::new([holder.clone(), current.clone()]).with("include_reset", Val::Bool(true))).await?).await? {
break;
}
            let parent = world
                .call(&row, "__call__", Args::new([parent_id.clone()]))
                .await?;
            if !world.is_true(&parent).await?
                || (!equal(
                    world,
                    &world
                        .call(&parent, "get", Args::new([text("end_reason")]))
                        .await?,
                    &text("compression"),
                )
                .await?)
            {
                break;
            }
            world
                .call(&seen, "add", Args::new([parent_id.clone()]))
                .await?;
            current = parent.clone();
        }
        Ok(if world.is_true(&current).await? {
            call(
                world,
                "builtins:str",
                Args::new([{
                    let first_1 = world.call(&current, "get", Args::new([text("id")])).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        session_id.clone()
                    }
                }]),
            )
            .await?
        } else {
            session_id.clone()
        })
    })
}

/// `persistence.sqlite.conversation._store.compression:_session_turn_lease_key_on_conn.<locals>._row`
fn session_turn_lease_key_on_conn_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sid = locals.take("sid");
        let conn = locals.shared("conn");
        let row = world.call(&world.call(&conn.get(), "execute", Args::new([text("SELECT id, parent_session_id, source, model_config, end_reason FROM sessions WHERE id = ?"), Val::tuple([sid.clone()])])).await?, "fetchone", Args::default()).await?;
        Ok(if world.is_true(&row).await? {
            call(world, "builtins:dict", Args::new([row.clone()])).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation._store.compression:finalize_orphaned_compression_sessions`
fn finalize_orphaned_compression_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let cutoff = op(
            world,
            Op::Sub,
            &call(world, "time:time", Args::default()).await?,
            &Val::Int(604_800),
        )
        .await?;
        Ok({
            let first_1 = world.call(&holder, "_write_rowcount", Args::new([text("\n                UPDATE sessions\n                SET ended_at = ?,\n                    end_reason = 'orphaned_compression'\n                WHERE api_call_count = 0\n                  AND end_reason IS NULL\n                  AND ended_at IS NULL\n                  AND started_at < ?\n                  AND parent_session_id IS NOT NULL\n                  AND EXISTS (\n                      SELECT 1 FROM sessions p\n                      WHERE p.id = sessions.parent_session_id\n                        AND p.end_reason = 'compression'\n                        AND p.ended_at IS NOT NULL\n                  )\n                  AND EXISTS (\n                      SELECT 1 FROM messages m\n                      WHERE m.session_id = sessions.id\n                  )\n                "), Val::tuple([call(world, "time:time", Args::default()).await?, cutoff.clone()])])).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Int(0)
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.compression:get_compression_chain`
fn get_compression_chain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.take("session_id");
        let sql = Shared::of(list(vec![
            world
                .look_up("persistence.sqlite.conversation._store.compression:_CHAIN_STEP_SQL")
                .await?,
        ]));
        let step = world.closure("persistence.sqlite.conversation._store.compression:get_compression_chain.<locals>.step", &[], get_compression_chain_step, vec![Param { name: "current", kind: "", default: None }], &[("holder", &holder), ("sql", &sql)]);
        call(
            world,
            "persistence.sqlite.conversation._store.compression:_walk_compression_chain",
            Args::new([session_id.clone(), step.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.compression:get_compression_chain.<locals>.step`
fn get_compression_chain_step(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current = locals.take("current");
        let holder = locals.shared("holder");
        let sql = locals.shared("sql");
        let scope_1 = world
            .call(&holder.get(), "_read_ctx", Args::default())
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
let mut done_4 = block(async {
return Ok(Flow::Return(world.call(&world.call(&conn, "execute", Args::new([item(world, &sql.get(), &Val::Int(0)).await?, Val::tuple([current.clone()])])).await?, "fetchone", Args::default()).await?));
}).await;
if let Err(error_5) = &done_4 {
let error_5 = error_5.clone();
if takes(world, &error_5, &world.look_up("sqlite3:OperationalError").await?).await? {
let exc = Val::from(error_5.clone());
done_4 = block(async {
if !contains(world, &call(world, "builtins:str", Args::new([exc.clone()])).await?, &text("created_source")).await? {
return Err(error_5.clone());
}
let new_6 = world.look_up("persistence.sqlite.conversation._store.compression:_CHAIN_STEP_SQL_WITHOUT_CREATED").await?;
put_item(world, &sql.get(), &Val::Int(0), new_6).await?;
return Ok(Flow::Return(world.call(&world.call(&conn, "execute", Args::new([item(world, &sql.get(), &Val::Int(0)).await?, Val::tuple([current.clone()])])).await?, "fetchone", Args::default()).await?));
}).await;
}
}
match done_4? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.compression:get_compression_tip`
fn get_compression_tip(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let chain = call(
            world,
            "persistence.sqlite.conversation._store.compression:get_compression_chain",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        Ok(if world.is_true(&chain).await? {
            item(world, &chain, &Val::Int(-1)).await?
        } else {
            session_id.clone()
        })
    })
}

/// `persistence.sqlite.conversation._store.compression:_compression_tip_on`
fn compression_tip_on(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.shared("conn");
        let session_id = locals.take("session_id");
        item(world, &call(world, "persistence.sqlite.conversation._store.compression:_walk_compression_chain", Args::new([session_id.clone(), world.closure("persistence.sqlite.conversation._store.compression:_compression_tip_on.<locals>.<lambda>", &[], compression_tip_on_lambda, vec![Param { name: "current", kind: "", default: None }], &[("conn", &conn)])])).await?, &Val::Int(-1)).await
    })
}

/// `persistence.sqlite.conversation._store.compression:_compression_tip_on.<locals>.<lambda>`
fn compression_tip_on_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current = locals.take("current");
        let conn = locals.shared("conn");
        Ok(world.call(&world.call(&conn.get(), "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.compression:_CHAIN_STEP_SQL").await?, Val::tuple([current.clone()])])).await?, "fetchone", Args::default()).await?)
    })
}

/// `persistence.sqlite.conversation._store.compression:_is_compression_child_row`
fn is_compression_child_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let child = locals.take("child");
        let get_session = world
            .look_up("persistence.sqlite.conversation._store.sessions:get_session")
            .await?;
        let parent_id = world
            .call(&child, "get", Args::new([text("parent_session_id")]))
            .await?;
        if !world.is_true(&parent_id).await? || world.is_true(&call(world, "persistence.sqlite.conversation._store.compression:_is_explicit_fork_child_row", Args::new([holder.clone(), child.clone()]).with("include_reset", Val::Bool(true))).await?).await? {
return Ok(Val::Bool(false));
}
        let parent = world
            .call(
                &get_session,
                "__call__",
                Args::new([holder.clone(), parent_id.clone()]),
            )
            .await?;
        call(
            world,
            "builtins:bool",
            Args::new([{
                let first_1 = parent.clone();
                if world.is_true(&first_1).await? {
                    Val::Bool(
                        equal(
                            world,
                            &world
                                .call(&parent, "get", Args::new([text("end_reason")]))
                                .await?,
                            &text("compression"),
                        )
                        .await?,
                    )
                } else {
                    first_1
                }
            }]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.compression:get_compression_lineage`
fn get_compression_lineage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let get_session = world
            .look_up("persistence.sqlite.conversation._store.sessions:get_session")
            .await?;
        let session = world
            .call(
                &get_session,
                "__call__",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
        if !world.is_true(&session).await? || world.is_true(&call(world, "persistence.sqlite.conversation._store.compression:_is_explicit_fork_child_row", Args::new([holder.clone(), session.clone()])).await?).await? {
return Ok(if world.is_true(&session).await? { list(vec![session_id.clone()]) } else { list(vec![]) });
}
        let mut root = session.clone();
        let ancestors = set(world, vec![item(world, &root, &text("id")).await?]).await?;
        while world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.conversation._store.compression:_is_compression_child_row",
                    Args::new([holder.clone(), root.clone()]),
                )
                .await?,
            )
            .await?
        {
            let parent = world
                .call(
                    &get_session,
                    "__call__",
                    Args::new([
                        holder.clone(),
                        item(world, &root, &text("parent_session_id")).await?,
                    ]),
                )
                .await?;
            if !world.is_true(&parent).await?
                || (contains(world, &ancestors, &item(world, &parent, &text("id")).await?).await?)
            {
                break;
            }
            root = parent.clone();
            world
                .call(
                    &ancestors,
                    "add",
                    Args::new([item(world, &root, &text("id")).await?]),
                )
                .await?;
        }
        let lineage = list(vec![item(world, &root, &text("id")).await?]);
        let seen = set(world, vec![item(world, &root, &text("id")).await?]).await?;
        let mut current = root.clone();
        while equal(
            world,
            &world
                .call(&current, "get", Args::new([text("end_reason")]))
                .await?,
            &text("compression"),
        )
        .await?
        {
            let rows = world.call(&holder, "_read_all", Args::new([text("\n                SELECT * FROM sessions\n                WHERE parent_session_id = ?\n                ORDER BY started_at ASC\n                "), Val::tuple([item(world, &current, &text("id")).await?])])).await?;
            let next_child = {
                let mut found_1 = None;
                let mut each_3 = Each::of(world, &rows).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let row = thing_4;
                    if !(world.is_true(&call(world, "persistence.sqlite.conversation._store.compression:_is_compression_child_row", Args::new([holder.clone(), call(world, "builtins:dict", Args::new([row.clone()])).await?])).await?).await?) { continue; }
                    found_1 = Some(call(world, "builtins:dict", Args::new([row.clone()])).await?);
                    break 'search_2;
                }
                match found_1 {
                    Some(found_1) => found_1,
                    None => Val::None,
                }
            };
            if !world.is_true(&next_child).await?
                || (contains(world, &seen, &item(world, &next_child, &text("id")).await?).await?)
            {
                break;
            }
            world
                .call(
                    &lineage,
                    "append",
                    Args::new([item(world, &next_child, &text("id")).await?]),
                )
                .await?;
            world
                .call(
                    &seen,
                    "add",
                    Args::new([item(world, &next_child, &text("id")).await?]),
                )
                .await?;
            current = next_child.clone();
        }
        Ok(if contains(world, &lineage, &session_id).await? {
            lineage.clone()
        } else {
            list(vec![session_id.clone()])
        })
    })
}

/// `persistence.sqlite.conversation._store.compression:get_tool_rotation_root`
fn get_tool_rotation_root(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let get_session = world
            .look_up("persistence.sqlite.conversation._store.sessions:get_session")
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(
                        &get_session,
                        "__call__",
                        Args::new([holder.clone(), session_id.clone()]),
                    )
                    .await?,
                set(world, vec![session_id.clone()]).await?,
            ]),
        )
        .await?;
        let mut row = part_1;
        let seen = part_2;
        let mut parent_id = Val::None;
        while world.is_true(&row).await?
            && (equal(
                world,
                &world.call(&row, "get", Args::new([text("source")])).await?,
                &text("tool"),
            )
            .await?)
            && world
                .is_true(&{
                    parent_id = world
                        .call(&row, "get", Args::new([text("parent_session_id")]))
                        .await?;
                    parent_id.clone()
                })
                .await?
            && (!contains(world, &seen, &parent_id).await?)
        {
            let parent = world
                .call(
                    &get_session,
                    "__call__",
                    Args::new([holder.clone(), parent_id.clone()]),
                )
                .await?;
            if !world.is_true(&parent).await? || (!equal(world, &world.call(&parent, "get", Args::new([text("source")])).await?, &text("tool")).await?) || !(world.is_true(&call(world, "persistence.sqlite.conversation._store.compression:_is_compression_child_row", Args::new([holder.clone(), { let new_3 = NewDict::default();
new_3.all(&row, world).await?;
new_3.put(text("source"), Val::None);
new_3.done() }])).await?).await?) {
break;
}
            world
                .call(&seen, "add", Args::new([parent_id.clone()]))
                .await?;
            row = parent.clone();
        }
        Ok(if world.is_true(&row).await? {
            item(world, &row, &text("id")).await?
        } else {
            session_id.clone()
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.compression:_cooldown_row",
        cooldown_row
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:_walk_compression_chain",
        walk_compression_chain
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:stamp_compression_ancestors",
        stamp_compression_ancestors
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:reopen_if_explicitly_closed",
        reopen_if_explicitly_closed
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:reopen_if_explicitly_closed.<locals>._do",
        reopen_if_explicitly_closed_do
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:stamp_legacy_compression_chains",
        stamp_legacy_compression_chains
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:stamp_legacy_compression_chains.<locals>._do",
        stamp_legacy_compression_chains_do
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:find_live_compression_child",
        find_live_compression_child
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:reopen_orphaned_compression_session",
        reopen_orphaned_compression_session
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:reopen_orphaned_compression_session.<locals>._do",
        reopen_orphaned_compression_session_do
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:_publish_child_session_row",
        publish_child_session_row
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:publish_compression_child",
        publish_compression_child
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:publish_compression_child.<locals>.<lambda>",
        publish_compression_child_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:_publish_compression_child_on_conn",
        publish_compression_child_on_conn
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:_write_sql_logged",
        write_sql_logged
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:record_compression_failure_cooldown",
        record_compression_failure_cooldown
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:get_compression_failure_cooldown",
        get_compression_failure_cooldown
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:get_compression_failure_cooldown_row",
        get_compression_failure_cooldown_row
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:restore_compression_failure_cooldown_row",
        restore_compression_failure_cooldown_row
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:restore_compression_failure_cooldown_row.<locals>._do",
        restore_compression_failure_cooldown_row_do
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:clear_compression_failure_cooldown",
        clear_compression_failure_cooldown
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:_read_session_number",
        read_session_number
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:_write_session_column",
        write_session_column
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:get_compression_fallback_streak",
        get_compression_fallback_streak
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:set_compression_fallback_streak",
        set_compression_fallback_streak
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:get_compression_ineffective_count",
        get_compression_ineffective_count
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:set_compression_ineffective_count",
        set_compression_ineffective_count
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:get_compression_recovery_deadline",
        get_compression_recovery_deadline
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:set_compression_recovery_deadline",
        set_compression_recovery_deadline
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:get_compression_overload_streak",
        get_compression_overload_streak
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:set_compression_overload_streak",
        set_compression_overload_streak
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:increment_compression_overload_streak",
        increment_compression_overload_streak
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:increment_compression_overload_streak.<locals>._do",
        increment_compression_overload_streak_do
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:_session_turn_lease_key_on_conn",
        session_turn_lease_key_on_conn
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:_session_turn_lease_key_on_conn.<locals>._row",
        session_turn_lease_key_on_conn_row
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:finalize_orphaned_compression_sessions",
        finalize_orphaned_compression_sessions
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:get_compression_chain",
        get_compression_chain
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:get_compression_chain.<locals>.step",
        get_compression_chain_step
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:get_compression_tip",
        get_compression_tip
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:_compression_tip_on",
        compression_tip_on
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:_compression_tip_on.<locals>.<lambda>",
        compression_tip_on_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:_is_compression_child_row",
        is_compression_child_row
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:get_compression_lineage",
        get_compression_lineage
    ),
    code!(
        "persistence.sqlite.conversation._store.compression:get_tool_rotation_root",
        get_tool_rotation_root
    ),
];
