//! `persistence.sqlite.authority._mutation_publish` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.authority._mutation_publish:_profile_from_session_key`
fn profile_from_session_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_key = locals.take("session_key");
        if !world.is_true(&session_key).await? {
            return Ok(Val::None);
        }
        let parts = world
            .call(
                &call(world, "builtins:str", Args::new([session_key.clone()])).await?,
                "split",
                Args::new([text(":")]),
            )
            .await?;
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(2),
            std::cmp::Ordering::is_lt,
        )
        .await?)
            || (!equal(
                world,
                &item(world, &parts, &Val::Int(0)).await?,
                &text("agent"),
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let namespace = {
            let first_1 = item(world, &parts, &Val::Int(1)).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("main")
            }
        };
        if equal(world, &namespace, &text("main")).await? {
            return Ok(text("default"));
        }
        Ok(if equal(world, &namespace, &text("main~")).await? {
            text("main")
        } else {
            namespace.clone()
        })
    })
}

/// `persistence.sqlite.authority._mutation_publish:compress_in_transaction`
fn compress_in_transaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let prepared = locals.take("prepared");
        let snapshot = call(
            world,
            "persistence.sqlite.authority._mutation_publish:validate_prepared",
            Args::new([
                holder.clone(),
                conn.clone(),
                session_id.clone(),
                prepared.clone(),
            ]),
        )
        .await?;
        let policy = item(
            world,
            &item(world, &snapshot, &text("receipt")).await?,
            &text("policy"),
        )
        .await?;
        let target = item(world, &snapshot, &text("target")).await?;
        let archive_on_connection = world
            .look_up("persistence.sqlite.workers._compression:archive_on_connection")
            .await?;
        let publish_on_connection = world
            .look_up("persistence.sqlite.workers._compression:publish_on_connection")
            .await?;
        let mut child = Val::None;
        let mut affected = Val::None;
        if world
            .is_true(&item(world, &prepared, &text("in_place")).await?)
            .await?
        {
            child = target.clone();
            world
                .call(
                    &archive_on_connection,
                    "__call__",
                    Args::new([
                        holder.clone(),
                        conn.clone(),
                        target.clone(),
                        item(world, &prepared, &text("messages")).await?,
                    ]),
                )
                .await?;
            affected = set(world, vec![session_id.clone(), target.clone()]).await?;
        } else {
            child = world
                .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                .await?;
            world
                .call(
                    &publish_on_connection,
                    "__call__",
                    Args::new([holder.clone(), conn.clone()])
                        .with("parent_session_id", target.clone())
                        .with("child_session_id", child.clone())
                        .with("source", item(world, &policy, &text("source")).await?)
                        .with("model", item(world, &policy, &text("model")).await?)
                        .with("messages", item(world, &prepared, &text("messages")).await?)
                        .with("model_config", {
                            let new_1 = NewDict::default();
                            new_1.put(text("_compressed_from"), target.clone());
                            new_1.done()
                        })
                        .with("cwd", item(world, &policy, &text("cwd")).await?)
                        .with("require_compression_lease", Val::Bool(false)),
                )
                .await?;
            let title_follows_head = world
                .look_up("persistence.sqlite.gateway._local_lineage:_title_follows_head")
                .await?;
            world
                .call(
                    &title_follows_head,
                    "__call__",
                    Args::new([conn.clone(), target.clone(), child.clone()]),
                )
                .await?;
            affected = call(world, "builtins:set", Args::default()).await?;
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET runtime_generation=runtime_generation+1 WHERE id=?"),
                    Val::tuple([session_id.clone()]),
                ]),
            )
            .await?;
        let generation = item(
            world,
            &world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT runtime_generation FROM sessions WHERE id=?"),
                                Val::tuple([session_id.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?,
            &Val::Int(0),
        )
        .await?;
        Ok(Val::tuple([affected.clone(), {
            let new_2 = NewDict::default();
            new_2.put(text("target_session_id"), child.clone());
            new_2.put(text("previous_target_session_id"), target.clone());
            new_2.put(text("execution_generation"), generation.clone());
            new_2.put(
                text("message_count"),
                call(
                    world,
                    "builtins:len",
                    Args::new([item(world, &prepared, &text("messages")).await?]),
                )
                .await?,
            );
            new_2.put(
                text("summary"),
                world
                    .call(&prepared, "get", Args::new([text("summary")]))
                    .await?,
            );
            new_2.done()
        }]))
    })
}

/// `persistence.sqlite.authority._mutation_publish:_active_turn_ceiling`
fn active_turn_ceiling(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let target = locals.take("target");
        let watermark = locals.take("watermark");
        if watermark.is_none() {
            return item(world, &world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.authority._mutation_publish:_ROLLBACK_BOUNDARY_SQL").await?, Val::tuple([target.clone()])])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await;
        }
        let row = item(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT COALESCE(MAX(id), 0) FROM messages WHERE session_id=? AND active=1 AND id<=?"), Val::tuple([target.clone(), watermark.clone()])])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?;
        if ordered(world, &row, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
            return Ok(row.clone());
        }
        let mut moved = world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM sessions child JOIN sessions parent ON parent.id=child.parent_session_id WHERE child.id=? AND parent.end_reason='compression' LIMIT 1"), Val::tuple([target.clone()])])).await?, "fetchone", Args::default()).await?;
        if moved.is_none() {
            moved = world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM messages WHERE session_id=? AND compacted=1 AND id<=? LIMIT 1"), Val::tuple([target.clone(), watermark.clone()])])).await?, "fetchone", Args::default()).await?;
        }
        Ok(if !moved.is_none() {
            item(world, &world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.authority._mutation_publish:_ROLLBACK_BOUNDARY_SQL").await?, Val::tuple([target.clone()])])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?
        } else {
            Val::Int(0)
        })
    })
}

/// `persistence.sqlite.authority._mutation_publish:_branch_boundary`
fn branch_boundary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let target = locals.take("target");
        let mut through = locals.take("through");
        let rollback_active_turn = locals.take("rollback_active_turn");
        let watermark = locals.take("watermark");
        if through.is_none() {
            if !world.is_true(&rollback_active_turn).await? {
                return item(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT COALESCE(MAX(id), 0) FROM messages WHERE session_id=? AND active=1"), Val::tuple([target.clone()])])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await;
            }
            return call(
                world,
                "persistence.sqlite.authority._mutation_publish:_active_turn_ceiling",
                Args::new([conn.clone(), target.clone(), watermark.clone()]),
            )
            .await;
        }
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT role FROM messages WHERE id=? AND session_id=? AND active=1"), Val::tuple([through.clone(), target.clone()])])).await?, "fetchone", Args::default()).await?;
        if row.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._mutation_publish:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let ceiling = if world.is_true(&rollback_active_turn).await? {
            call(
                world,
                "persistence.sqlite.authority._mutation_publish:_active_turn_ceiling",
                Args::new([conn.clone(), target.clone(), watermark.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        if !ceiling.is_none()
            && (ordered(world, &through, &ceiling, std::cmp::Ordering::is_gt).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._mutation_publish:AuthorityRefusal",
                    Args::new([text("session_busy")]),
                )
                .await?,
            )
            .await);
        }
        if equal(
            world,
            &item(world, &row, &text("role")).await?,
            &text("assistant"),
        )
        .await?
        {
            let following = world.call(&conn, "execute", Args::new([op(world, Op::Add, &op(world, Op::Add, &text("SELECT id, role FROM messages WHERE session_id=? AND active=1 AND id>? "), &if ceiling.is_none() { text("") } else { text("AND id<=? ") }).await?, &text("ORDER BY id")).await?, if ceiling.is_none() { Val::tuple([target.clone(), through.clone()]) } else { Val::tuple([target.clone(), through.clone(), ceiling.clone()]) }])).await?;
            let mut each_1 = Each::of(world, &following).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let later = thing_2;
                if !equal(
                    world,
                    &item(world, &later, &text("role")).await?,
                    &text("tool"),
                )
                .await?
                {
                    break;
                }
                through = item(world, &later, &text("id")).await?;
            }
        }
        Ok(through.clone())
    })
}

/// `persistence.sqlite.authority._mutation_publish:_child_policy`
fn child_policy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut policy = locals.take("policy");
        let child = locals.take("child");
        let prepared = locals.take("prepared");
        if contains(world, &policy, &text("edit_approval_policy")).await? {
            policy = {
                let new_1 = NewDict::default();
                new_1.all(&policy, world).await?;
                new_1.put(text("edit_approval_policy"), text("ask"));
                new_1.done()
            };
        }
        if prepared.is_none() {
            if world
                .is_true(
                    &world
                        .call(&policy, "get", Args::new([text("editor_mcp_json")]))
                        .await?,
                )
                .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.authority._mutation_publish:AuthorityRefusal",
                        Args::new([text("runtime_coordination_required")]),
                    )
                    .await?,
                )
                .await);
            }
            return Ok(policy.clone());
        }
        if (!equal(
            world,
            &child,
            &item(world, &prepared, &text("child")).await?,
        )
        .await?)
            || (!equal(
                world,
                &world
                    .call(&policy, "get", Args::new([text("editor_mcp_json")]))
                    .await?,
                &item(world, &prepared, &text("parent_editor_mcp_json")).await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._mutation_publish:AuthorityRefusal",
                    Args::new([text("revision_conflict")]),
                )
                .await?,
            )
            .await);
        }
        Ok({
            let new_2 = NewDict::default();
            new_2.all(&policy, world).await?;
            new_2.put(
                text("editor_mcp_json"),
                item(world, &prepared, &text("editor_mcp_json")).await?,
            );
            new_2.put(
                text("toolsets"),
                item(world, &prepared, &text("toolsets")).await?,
            );
            new_2.put(
                text("config_secret_ref"),
                item(world, &prepared, &text("config_secret_ref")).await?,
            );
            new_2.done()
        })
    })
}

/// `persistence.sqlite.authority._mutation_publish:branch_in_transaction`
fn branch_in_transaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        let prepared = locals.take("prepared");
        let policy_prefix = world
            .look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX")
            .await?;
        let validate_local_lineage = world
            .look_up("persistence.sqlite.conversation._store.local_lineage:validate_local_lineage")
            .await?;
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([op(world, Op::Add, &policy_prefix, &session_id).await?]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._mutation_publish:AuthorityRefusal",
                    Args::new([text("runtime_coordination_required")]),
                )
                .await?,
            )
            .await);
        }
        let saved = call(
            world,
            "json:loads",
            Args::new([item(world, &row, &Val::Int(0)).await?]),
        )
        .await?;
        let target = world
            .call(
                &validate_local_lineage,
                "__call__",
                Args::new([conn.clone(), saved.clone()]),
            )
            .await?;
        let session_ids = call(
            world,
            "builtins:list",
            Args::new([set(world, vec![session_id.clone(), target.clone()]).await?]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.authority._mutation_publish:require_branchable",
            Args::new([holder.clone(), conn.clone(), session_ids.clone()]),
        )
        .await?;
        let rollback_active_turn = call(
            world,
            "persistence.sqlite.authority._mutation_publish:has_active_branch_turn",
            Args::new([holder.clone(), conn.clone(), session_ids.clone()]),
        )
        .await?;
        let watermark = if world.is_true(&rollback_active_turn).await? {
            call(
                world,
                "persistence.sqlite.authority._mutation_publish:active_turn_transcript_mark",
                Args::new([conn.clone(), session_ids.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        let request_id = if world.is_true(&prepared).await? {
            item(world, &prepared, &text("request_id")).await?
        } else {
            op(
                world,
                Op::Add,
                &text("branch:"),
                &world
                    .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                    .await?,
            )
            .await?
        };
        let child = call(
            world,
            "persistence.sqlite.authority._mutation_publish:local_session_id",
            Args::new([
                item(world, &saved, &text("profile_id")).await?,
                item(world, &saved, &text("principal_id")).await?,
                request_id.clone(),
            ]),
        )
        .await?;
        let policy = call(
            world,
            "persistence.sqlite.authority._mutation_publish:_child_policy",
            Args::new([
                item(world, &saved, &text("policy")).await?,
                child.clone(),
                prepared.clone(),
            ]),
        )
        .await?;
        let source = call(
            world,
            "persistence.sqlite.authority._mutation_publish:SessionSource",
            Args::new([
                world
                    .get(
                        &world
                            .look_up("persistence.sqlite.authority._mutation_publish:Platform")
                            .await?,
                        "LOCAL",
                    )
                    .await?,
                child.clone(),
            ])
            .with("user_id", item(world, &saved, &text("principal_id")).await?)
            .with("chat_type", text("dm"))
            .with(
                "profile",
                world
                    .call(
                        &item(
                            world,
                            &item(world, &saved, &text("entry")).await?,
                            &text("origin"),
                        )
                        .await?,
                        "get",
                        Args::new([text("profile")]),
                    )
                    .await?,
            ),
        )
        .await?;
        let route = call(
            world,
            "persistence.sqlite.authority._mutation_publish:build_session_key",
            Args::new([source.clone()]).with(
                "profile",
                call(
                    world,
                    "persistence.sqlite.authority._mutation_publish:_profile_from_session_key",
                    Args::new([item(world, &saved, &text("route")).await?]),
                )
                .await?,
            ),
        )
        .await?;
        let now = call(
            world,
            "persistence.sqlite.authority._mutation_publish:_now",
            Args::default(),
        )
        .await?;
        let entry = call(
            world,
            "persistence.sqlite.authority._mutation_publish:SessionEntry",
            Args::new([route.clone(), child.clone(), now.clone(), now.clone()])
                .with("origin", source.clone())
                .with(
                    "platform",
                    world
                        .get(
                            &world
                                .look_up("persistence.sqlite.authority._mutation_publish:Platform")
                                .await?,
                            "LOCAL",
                        )
                        .await?,
                ),
        )
        .await?;
        let parent = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM sessions WHERE id=?"),
                            Val::tuple([target.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        let publish_child_session_row = world
            .look_up(
                "persistence.sqlite.conversation._store.compression:_publish_child_session_row",
            )
            .await?;
        world
            .call(
                &publish_child_session_row,
                "__call__",
                Args::new([holder.clone(), conn.clone(), parent.clone()])
                    .with("parent_session_id", target.clone())
                    .with("child_session_id", child.clone())
                    .with("source", item(world, &policy, &text("source")).await?)
                    .with("model", item(world, &policy, &text("model")).await?)
                    .with("model_config", {
                        let new_1 = NewDict::default();
                        new_1.put(text("_branched_from"), target.clone());
                        new_1.done()
                    })
                    .with("system_prompt", Val::None)
                    .with("cwd", item(world, &policy, &text("cwd")).await?)
                    .with(
                        "profile_name",
                        item(world, &parent, &text("profile_name")).await?,
                    ),
            )
            .await?;
        world.call(&conn, "execute", Args::new([text("UPDATE sessions SET session_key=?,chat_id=?,origin_json=?,system_prompt_hash=? WHERE id=?"), Val::tuple([route.clone(), child.clone(), call(world, "persistence.sqlite.authority._mutation_publish:_json", Args::new([world.call(&source, "to_dict", Args::default()).await?])).await?, item(world, &parent, &text("system_prompt_hash")).await?, child.clone()])])).await?;
        let clone_message_rows = world
            .look_up("persistence.sqlite.conversation._store.messages:_clone_message_rows")
            .await?;
        let tail_rows_after_watermark = world
            .look_up("persistence.sqlite.conversation._store.messages:_tail_rows_after_watermark")
            .await?;
        let [part_2, part_3] = unpack(world, &world.call(&tail_rows_after_watermark, "__call__", Args::new([holder.clone(), conn.clone(), text("SELECT id,tool_calls FROM messages WHERE session_id=? AND active=1 AND id<=? ORDER BY id"), list(vec![target.clone(), call(world, "persistence.sqlite.authority._mutation_publish:_branch_boundary", Args::new([conn.clone(), target.clone(), world.call(&payload, "get", Args::new([text("through_message_id")])).await?]).with("rollback_active_turn", rollback_active_turn.clone()).with("watermark", watermark.clone())).await?])])).await?).await?;
        let ids = part_2;
        let tools = part_3;
        world
            .call(
                &clone_message_rows,
                "__call__",
                Args::new([holder.clone(), conn.clone(), ids.clone()])
                    .with("session_id", child.clone()),
            )
            .await?;
        let max_copied = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT MAX(id) FROM messages WHERE session_id=?"),
                            Val::tuple([child.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        let fork_after_row_id = if world.is_true(&max_copied).await?
            && (!item(world, &max_copied, &Val::Int(0)).await?.is_none())
        {
            call(
                world,
                "builtins:int",
                Args::new([item(world, &max_copied, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::Int(0)
        };
        world.call(&conn, "execute", Args::new([text("UPDATE sessions SET message_count=?,tool_call_count=?,model_config=? WHERE id=?"), Val::tuple([call(world, "builtins:len", Args::new([ids.clone()])).await?, tools.clone(), call(world, "persistence.sqlite.authority._mutation_publish:_json", Args::new([{ let new_4 = NewDict::default();
new_4.put(text("_branched_from"), target.clone());
new_4.put(text("_fork_after_row_id"), fork_after_row_id.clone());
new_4.done() }])).await?, child.clone()])])).await?;
        let set_session_title_in_transaction = world
            .look_up(
                "persistence.sqlite.conversation._store.titles:_set_session_title_in_transaction",
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(&payload, "get", Args::new([text("title")]))
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &set_session_title_in_transaction,
                    "__call__",
                    Args::new([
                        holder.clone(),
                        conn.clone(),
                        child.clone(),
                        item(world, &payload, &text("title")).await?,
                    ])
                    .with(
                        "source",
                        world
                            .look_up(
                                "persistence.sqlite.authority._mutation_publish:TITLE_SOURCE_USER",
                            )
                            .await?,
                    ),
                )
                .await?;
        } else {
            let next_title_in_lineage = world
                .look_up("persistence.sqlite._schema:next_title_in_lineage")
                .await?;
            world.call(&set_session_title_in_transaction, "__call__", Args::new([holder.clone(), conn.clone(), child.clone(), world.call(&next_title_in_lineage, "__call__", Args::new([conn.clone(), { let first_5 = item(world, &parent, &text("title")).await?;
if world.is_true(&first_5).await? { first_5 } else { text("branch") } }])).await?]).with("source", world.look_up("persistence.sqlite.authority._mutation_publish:TITLE_SOURCE_DERIVED").await?)).await?;
        }
        let receipt = call(
            world,
            "builtins:dict",
            Args::default()
                .with(
                    "profile_id",
                    item(world, &saved, &text("profile_id")).await?,
                )
                .with(
                    "principal_id",
                    item(world, &saved, &text("principal_id")).await?,
                )
                .with("request_id", request_id.clone())
                .with("session_id", child.clone())
                .with("route", route.clone())
                .with(
                    "entry",
                    world.call(&entry, "to_dict", Args::default()).await?,
                )
                .with("policy", policy.clone()),
        )
        .await?;
        let picks_on = world
            .look_up("persistence.sqlite.authority._runtime_picks:picks_on")
            .await?;
        put_item(
            world,
            &receipt,
            &text("picks"),
            call(
                world,
                "builtins:sorted",
                Args::new([world
                    .call(
                        &picks_on,
                        "__call__",
                        Args::new([conn.clone(), session_id.clone()]),
                    )
                    .await?]),
            )
            .await?,
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("INSERT INTO gateway_routing(scope,session_key,entry_json,updated_at) VALUES('',?,?,?)"), Val::tuple([route.clone(), call(world, "persistence.sqlite.authority._mutation_publish:_json", Args::new([world.call(&entry, "to_dict", Args::default()).await?])).await?, world.call(&now, "timestamp", Args::default()).await?])])).await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("INSERT INTO state_meta(key,value) VALUES(?,?)"),
                    Val::tuple([
                        op(world, Op::Add, &policy_prefix, &child).await?,
                        call(
                            world,
                            "persistence.sqlite.authority._mutation_publish:_json",
                            Args::new([receipt.clone()]),
                        )
                        .await?,
                    ]),
                ]),
            )
            .await?;
        Ok(Val::tuple([set(world, vec![session_id.clone()]).await?, {
            let new_6 = NewDict::default();
            new_6.put(text("branched_session_id"), child.clone());
            new_6.put(
                text("copied_messages"),
                call(world, "builtins:len", Args::new([ids.clone()])).await?,
            );
            new_6.done()
        }]))
    })
}

/// `persistence.sqlite.authority._mutation_publish:reset_in_transaction`
fn reset_in_transaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let policy_prefix = world
            .look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX")
            .await?;
        let advance_local_target = world
            .look_up("persistence.sqlite.conversation._store.local_lineage:advance_local_target")
            .await?;
        let validate_local_lineage = world
            .look_up("persistence.sqlite.conversation._store.local_lineage:validate_local_lineage")
            .await?;
        let saved = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([op(world, Op::Add, &policy_prefix, &session_id).await?]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if saved.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._mutation_publish:AuthorityRefusal",
                    Args::new([text("runtime_coordination_required")]),
                )
                .await?,
            )
            .await);
        }
        let receipt = call(
            world,
            "json:loads",
            Args::new([item(world, &saved, &Val::Int(0)).await?]),
        )
        .await?;
        let target = world
            .call(
                &validate_local_lineage,
                "__call__",
                Args::new([conn.clone(), receipt.clone()]),
            )
            .await?;
        let discard_orphan_workers_on_reset = world
            .look_up("persistence.sqlite.workers._runtime_workers:discard_orphan_workers_on_reset")
            .await?;
        let runtime_lineage = world
            .look_up("persistence.sqlite.workers._runtime_workers:runtime_lineage")
            .await?;
        world
            .call(
                &discard_orphan_workers_on_reset,
                "__call__",
                Args::new([
                    conn.clone(),
                    world
                        .call(
                            &runtime_lineage,
                            "__call__",
                            Args::new([conn.clone(), session_id.clone()]),
                        )
                        .await?,
                ]),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.authority._mutation_publish:require_target_advanceable",
            Args::new([
                holder.clone(),
                conn.clone(),
                call(
                    world,
                    "builtins:list",
                    Args::new([set(world, vec![session_id.clone(), target.clone()]).await?]),
                )
                .await?,
            ]),
        )
        .await?;
        let parent = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM sessions WHERE id=?"),
                            Val::tuple([target.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        let policy = item(world, &receipt, &text("policy")).await?;
        let previous = world
            .call(
                &world
                    .look_up("persistence.sqlite.authority._mutation_publish:SessionEntry")
                    .await?,
                "from_dict",
                Args::new([item(world, &receipt, &text("entry")).await?]),
            )
            .await?;
        let now = call(
            world,
            "persistence.sqlite.authority._mutation_publish:_now",
            Args::default(),
        )
        .await?;
        let child_id = world
            .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
            .await?;
        let entry = call(
            world,
            "persistence.sqlite.authority._mutation_publish:SessionEntry",
            Args::new([
                world.get(&previous, "session_key").await?,
                child_id.clone(),
                now.clone(),
                now.clone(),
            ])
            .with("origin", world.get(&previous, "origin").await?)
            .with("platform", world.get(&previous, "platform").await?)
            .with("chat_type", world.get(&previous, "chat_type").await?)
            .with("display_name", world.get(&previous, "display_name").await?)
            .with("is_fresh_reset", Val::Bool(true)),
        )
        .await?;
        let publish_child_session_row = world
            .look_up(
                "persistence.sqlite.conversation._store.compression:_publish_child_session_row",
            )
            .await?;
        let bump_conversation_generation = world
            .look_up(
                "persistence.sqlite.conversation._store.messages:_bump_conversation_generation",
            )
            .await?;
        world
            .call(
                &publish_child_session_row,
                "__call__",
                Args::new([holder.clone(), conn.clone(), parent.clone()])
                    .with("parent_session_id", target.clone())
                    .with("child_session_id", child_id.clone())
                    .with("source", item(world, &policy, &text("source")).await?)
                    .with("model", item(world, &policy, &text("model")).await?)
                    .with("model_config", {
                        let new_1 = NewDict::default();
                        new_1.put(text("_reset_from"), target.clone());
                        new_1.done()
                    })
                    .with("system_prompt", Val::None)
                    .with("cwd", item(world, &policy, &text("cwd")).await?)
                    .with(
                        "profile_name",
                        item(world, &parent, &text("profile_name")).await?,
                    ),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET ended_at=?,end_reason='session_reset' WHERE id=?"),
                    Val::tuple([
                        call(world, "time:time", Args::default()).await?,
                        target.clone(),
                    ]),
                ]),
            )
            .await?;
        world
            .call(
                &bump_conversation_generation,
                "__call__",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    target.clone(),
                    text("session_reset"),
                ]),
            )
            .await?;
        world
            .call(
                &advance_local_target,
                "__call__",
                Args::new([conn.clone(), target.clone(), child_id.clone()]).with(
                    "entry",
                    world.call(&entry, "to_dict", Args::default()).await?,
                ),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET runtime_generation=runtime_generation+1 WHERE id=?"),
                    Val::tuple([session_id.clone()]),
                ]),
            )
            .await?;
        let generation = item(
            world,
            &world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT runtime_generation FROM sessions WHERE id=?"),
                                Val::tuple([session_id.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?,
            &Val::Int(0),
        )
        .await?;
        Ok(Val::tuple([
            call(world, "builtins:set", Args::default()).await?,
            {
                let new_2 = NewDict::default();
                new_2.put(text("target_session_id"), child_id.clone());
                new_2.put(text("previous_target_session_id"), target.clone());
                new_2.put(text("execution_generation"), generation.clone());
                new_2.done()
            },
        ]))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.authority._mutation_publish:_profile_from_session_key",
        profile_from_session_key
    ),
    code!(
        "persistence.sqlite.authority._mutation_publish:compress_in_transaction",
        compress_in_transaction
    ),
    code!(
        "persistence.sqlite.authority._mutation_publish:_active_turn_ceiling",
        active_turn_ceiling
    ),
    code!(
        "persistence.sqlite.authority._mutation_publish:_branch_boundary",
        branch_boundary
    ),
    code!(
        "persistence.sqlite.authority._mutation_publish:_child_policy",
        child_policy
    ),
    code!(
        "persistence.sqlite.authority._mutation_publish:branch_in_transaction",
        branch_in_transaction
    ),
    code!(
        "persistence.sqlite.authority._mutation_publish:reset_in_transaction",
        reset_in_transaction
    ),
];
