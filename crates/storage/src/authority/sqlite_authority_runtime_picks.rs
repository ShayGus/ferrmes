//! `persistence.sqlite.authority._runtime_picks` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.authority._runtime_picks:local_snapshot`
fn local_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let require_advanceable = locals.take("require_advanceable");
        let policy_prefix = world
            .look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX")
            .await?;
        let validate_local_lineage = world
            .look_up("persistence.sqlite.conversation._store.local_lineage:validate_local_lineage")
            .await?;
        let require_target_advanceable = world
            .look_up("persistence.sqlite.authority._runtime_guards:require_target_advanceable")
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
                    "persistence.sqlite.authority._runtime_picks:AuthorityRefusal",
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
        if world.is_true(&require_advanceable).await? {
            world
                .call(
                    &require_target_advanceable,
                    "__call__",
                    Args::new([
                        holder.clone(),
                        conn.clone(),
                        call(
                            world,
                            "builtins:list",
                            Args::new(
                                [set(world, vec![session_id.clone(), target.clone()]).await?],
                            ),
                        )
                        .await?,
                    ]),
                )
                .await?;
        }
        let revision = item(
            world,
            &world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT runtime_revision FROM sessions WHERE id=?"),
                                Val::tuple([target.clone()]),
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
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("receipt"), saved.clone());
            new_1.put(text("target"), target.clone());
            new_1.put(text("target_revision"), revision.clone());
            new_1.done()
        })
    })
}

/// `persistence.sqlite.authority._runtime_picks:validate_prepared`
fn validate_prepared(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let prepared = locals.take("prepared");
        if !(world
            .is_instance(&prepared, &world.name("builtins:dict")?)
            .await?)
            || (!contains(world, &prepared, &text("snapshot")).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._runtime_picks:AuthorityRefusal",
                    Args::new([text("runtime_coordination_required")]),
                )
                .await?,
            )
            .await);
        }
        let current = call(
            world,
            "persistence.sqlite.authority._runtime_picks:local_snapshot",
            Args::new([holder.clone(), conn.clone(), session_id.clone()]),
        )
        .await?;
        if !equal(
            world,
            &current,
            &item(world, &prepared, &text("snapshot")).await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._runtime_picks:AuthorityRefusal",
                    Args::new([text("revision_conflict")]),
                )
                .await?,
            )
            .await);
        }
        Ok(current.clone())
    })
}

/// `persistence.sqlite.authority._runtime_picks:_commit_policy`
fn commit_policy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let prepared = locals.take("prepared");
        let policy_prefix = world
            .look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX")
            .await?;
        let snapshot = call(
            world,
            "persistence.sqlite.authority._runtime_picks:validate_prepared",
            Args::new([
                holder.clone(),
                conn.clone(),
                session_id.clone(),
                prepared.clone(),
            ]),
        )
        .await?;
        let saved = item(world, &snapshot, &text("receipt")).await?;
        put_item(
            world,
            &saved,
            &text("policy"),
            item(world, &prepared, &text("policy")).await?,
        )
        .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE state_meta SET value=? WHERE key=?"),
                    Val::tuple([
                        call(
                            world,
                            "persistence.sqlite.authority._runtime_picks:_json",
                            Args::new([saved.clone()]),
                        )
                        .await?,
                        op(world, Op::Add, &policy_prefix, &session_id).await?,
                    ]),
                ]),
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
        Ok(Val::tuple([snapshot.clone(), generation.clone()]))
    })
}

/// `persistence.sqlite.authority._runtime_picks:model_in_transaction`
fn model_in_transaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        let prepared = locals.take("prepared");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.authority._runtime_picks:_commit_policy",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    prepared.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        let snapshot = part_1;
        let generation = part_2;
        let model = item(
            world,
            &item(world, &prepared, &text("policy")).await?,
            &text("model"),
        )
        .await?;
        let config = item(
            world,
            &call(
                world,
                "json:loads",
                Args::new([item(
                    world,
                    &item(world, &prepared, &text("policy")).await?,
                    &text("config_json"),
                )
                .await?]),
            )
            .await?,
            &text("model"),
        )
        .await?;
        let target = item(world, &snapshot, &text("target")).await?;
        let mut row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT model_config FROM sessions WHERE id=?"),
                            Val::tuple([target.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        let model_config = call(
            world,
            "json:loads",
            Args::new([{
                let first_3 = item(world, &row, &Val::Int(0)).await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    text("{}")
                }
            }]),
        )
        .await?;
        put_item(
            world,
            &model_config,
            &text("provider"),
            item(world, &config, &text("provider")).await?,
        )
        .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET model=?,model_config=? WHERE id=?"),
                    Val::tuple([
                        model.clone(),
                        call(
                            world,
                            "persistence.sqlite.authority._runtime_picks:_json",
                            Args::new([model_config.clone()]),
                        )
                        .await?,
                        target.clone(),
                    ]),
                ]),
            )
            .await?;
        let key = op(
            world,
            Op::Add,
            &world
                .look_up("persistence.sqlite.authority._runtime_picks:DEFERRED_PICK_PREFIX")
                .await?,
            &session_id,
        )
        .await?;
        row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([key.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        let level = if !row.is_none() && (!contains(world, &payload, &text("reasoning")).await?) {
            world
                .call(
                    &call(
                        world,
                        "json:loads",
                        Args::new([item(world, &row, &Val::Int(0)).await?]),
                    )
                    .await?,
                    "get",
                    Args::new([text("reasoning")]),
                )
                .await?
        } else {
            Val::None
        };
        if level.is_none() {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("DELETE FROM state_meta WHERE key=?"),
                        Val::tuple([key.clone()]),
                    ]),
                )
                .await?;
        } else {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("UPDATE state_meta SET value=? WHERE key=?"),
                        Val::tuple([
                            call(
                                world,
                                "persistence.sqlite.authority._runtime_picks:_sqlite_payload_json",
                                Args::new([{
                                    let new_4 = NewDict::default();
                                    new_4.put(text("reasoning"), level.clone());
                                    new_4.done()
                                }]),
                            )
                            .await?,
                            key.clone(),
                        ]),
                    ]),
                )
                .await?;
        }
        Ok(Val::tuple([
            set(world, vec![session_id.clone(), target.clone()]).await?,
            {
                let new_5 = NewDict::default();
                new_5.put(text("model"), model.clone());
                new_5.put(
                    text("provider"),
                    item(world, &config, &text("provider")).await?,
                );
                new_5.put(text("execution_generation"), generation.clone());
                new_5
                    .all(
                        &if contains(world, &payload, &text("reasoning")).await? {
                            {
                                let new_6 = NewDict::default();
                                new_6.put(
                                    text("effort"),
                                    item(world, &payload, &text("reasoning")).await?,
                                );
                                new_6.done()
                            }
                        } else {
                            NewDict::default().done()
                        },
                        world,
                    )
                    .await?;
                new_5.done()
            },
        ]))
    })
}

/// `persistence.sqlite.authority._runtime_picks:reasoning_in_transaction`
fn reasoning_in_transaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        let prepared = locals.take("prepared");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.authority._runtime_picks:_commit_policy",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    prepared.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        let snapshot = part_1;
        let generation = part_2;
        let key = op(
            world,
            Op::Add,
            &world
                .look_up("persistence.sqlite.authority._runtime_picks:DEFERRED_PICK_PREFIX")
                .await?,
            &session_id,
        )
        .await?;
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([key.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if !row.is_none() {
            let pick = call(
                world,
                "json:loads",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?;
            world
                .call(&pick, "pop", Args::new([text("reasoning"), Val::None]))
                .await?;
            world
                .call(
                    &world
                        .call(
                            &pick,
                            "get",
                            Args::new([text("payload"), NewDict::default().done()]),
                        )
                        .await?,
                    "pop",
                    Args::new([text("reasoning"), Val::None]),
                )
                .await?;
            if contains(world, &pick, &text("application_id")).await? {
                world.call(&conn, "execute", Args::new([text("UPDATE state_meta SET value=? WHERE key=?"), Val::tuple([call(world, "persistence.sqlite.authority._runtime_picks:_sqlite_payload_json", Args::new([pick.clone()])).await?, key.clone()])])).await?;
            } else {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("DELETE FROM state_meta WHERE key=?"),
                            Val::tuple([key.clone()]),
                        ]),
                    )
                    .await?;
            }
        }
        Ok(Val::tuple([
            set(
                world,
                vec![
                    session_id.clone(),
                    item(world, &snapshot, &text("target")).await?,
                ],
            )
            .await?,
            {
                let new_3 = NewDict::default();
                new_3.put(
                    text("effort"),
                    item(world, &payload, &text("effort")).await?,
                );
                new_3.put(text("execution_generation"), generation.clone());
                new_3.done()
            },
        ]))
    })
}

/// `persistence.sqlite.authority._runtime_picks:workspace_in_transaction`
fn workspace_in_transaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let prepared = locals.take("prepared");
        let local_conversation_ids = world
            .look_up("persistence.sqlite.conversation._store.local:local_conversation_ids")
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.authority._runtime_picks:_commit_policy",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    prepared.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        let snapshot = part_1;
        let generation = part_2;
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                item(
                    world,
                    &item(world, &prepared, &text("policy")).await?,
                    &text("cwd"),
                )
                .await?,
                item(world, &prepared, &text("git")).await?,
            ]),
        )
        .await?;
        let cwd = part_3;
        let git = part_4;
        let rows = call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([list({
                        let mut all_5 = Vec::new();
                        all_5.extend(
                            world
                                .items(
                                    &world
                                        .call(
                                            &local_conversation_ids,
                                            "__call__",
                                            Args::new([conn.clone(), session_id.clone()]),
                                        )
                                        .await?,
                                )
                                .await?,
                        );
                        all_5.push(item(world, &snapshot, &text("target")).await?);
                        all_5
                    })]),
                )
                .await?]),
        )
        .await?;
        world.call(&conn, "executemany", Args::new([text("UPDATE sessions SET cwd=?, git_branch=?, git_repo_root=?, git_metadata_generation=COALESCE(git_metadata_generation, 0)+1 WHERE id=?"), list({ let mut all_6 = Vec::new();
let mut each_7 = Each::of(world, &rows).await?;
while let Some(thing_8) = each_7.next(world).await? {
let sid = thing_8;
all_6.push(Val::tuple([cwd.clone(), { let first_9 = item(world, &git, &text("branch")).await?;
if world.is_true(&first_9).await? { first_9 } else { Val::None } }, { let first_10 = item(world, &git, &text("root")).await?;
if world.is_true(&first_10).await? { first_10 } else { Val::None } }, sid.clone()]));
}
all_6 })])).await?;
        Ok(Val::tuple([
            set(
                world,
                vec![
                    session_id.clone(),
                    item(world, &snapshot, &text("target")).await?,
                ],
            )
            .await?,
            {
                let new_11 = NewDict::default();
                new_11.put(text("cwd"), cwd.clone());
                new_11.put(text("branch"), {
                    let first_12 = item(world, &git, &text("branch")).await?;
                    if world.is_true(&first_12).await? {
                        first_12
                    } else {
                        Val::None
                    }
                });
                new_11.put(text("git_repo_root"), {
                    let first_13 = item(world, &git, &text("root")).await?;
                    if world.is_true(&first_13).await? {
                        first_13
                    } else {
                        Val::None
                    }
                });
                new_11.put(text("execution_generation"), generation.clone());
                new_11.done()
            },
        ]))
    })
}

/// `persistence.sqlite.authority._runtime_picks:editor_mcp_in_transaction`
fn editor_mcp_in_transaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let prepared = locals.take("prepared");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.authority._runtime_picks:_commit_policy",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    prepared.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        let snapshot = part_1;
        let generation = part_2;
        Ok(Val::tuple([
            set(
                world,
                vec![
                    session_id.clone(),
                    item(world, &snapshot, &text("target")).await?,
                ],
            )
            .await?,
            {
                let new_3 = NewDict::default();
                new_3.put(
                    text("tools_changed"),
                    item(world, &prepared, &text("tools_changed")).await?,
                );
                new_3.put(
                    text("mcp_servers"),
                    item(world, &prepared, &text("mcp_servers")).await?,
                );
                new_3.put(text("execution_generation"), generation.clone());
                new_3.done()
            },
        ]))
    })
}

/// `persistence.sqlite.authority._runtime_picks:edit_policy_in_transaction`
fn edit_policy_in_transaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        let prepared = locals.take("prepared");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.authority._runtime_picks:_commit_policy",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    prepared.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        let snapshot = part_1;
        let generation = part_2;
        Ok(Val::tuple([
            set(
                world,
                vec![
                    session_id.clone(),
                    item(world, &snapshot, &text("target")).await?,
                ],
            )
            .await?,
            {
                let new_3 = NewDict::default();
                new_3.put(
                    text("edit_approval_policy"),
                    item(world, &payload, &text("policy")).await?,
                );
                new_3.put(text("execution_generation"), generation.clone());
                new_3.done()
            },
        ]))
    })
}

/// `persistence.sqlite.authority._runtime_picks:picks_on`
fn picks_on(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let before = locals.take("before");
        let policy_prefix = world
            .look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX")
            .await?;
        let bound = if before.is_none() {
            text("")
        } else {
            text(" AND json_extract(value, '$.result.revision')<?")
        };
        let picked = set(world, { let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.call(&conn, "execute", Args::new([op(world, Op::Add, &op(world, Op::Add, &op(world, Op::Add, &text("SELECT DISTINCT json_extract(value, '$.result.operation') "), &world.look_up("persistence.sqlite.authority._runtime_picks:_RECEIPTS").await?).await?, &text("AND json_extract(value, '$.result.operation') IN ('model', 'reasoning', 'workspace') AND COALESCE(json_extract(value, '$.result.status'), '') != 'deferred' AND json_extract(value, '$.result.session_id')=?")).await?, &bound).await?, Val::tuple({ let mut all_4 = Vec::new();
all_4.push(session_id.clone());
all_4.extend(world.items(&if before.is_none() { Val::tuple([]) } else { Val::tuple([before.clone()]) }).await?);
all_4 })])).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let row = thing_3;
all_1.push(item(world, &row, &Val::Int(0)).await?);
}
all_1 }).await?;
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
            return Ok(picked.clone());
        }
        let mut receipt = Val::None;
        if contains(
            world,
            &{
                receipt = call(
                    world,
                    "json:loads",
                    Args::new([item(world, &saved, &Val::Int(0)).await?]),
                )
                .await?;
                receipt.clone()
            },
            &text("picks"),
        )
        .await?
        {
            return op(
                world,
                Op::Or,
                &picked,
                &call(
                    world,
                    "builtins:set",
                    Args::new([item(world, &receipt, &text("picks")).await?]),
                )
                .await?,
            )
            .await;
        }
        let branched = world.call(&world.call(&conn, "execute", Args::new([op(world, Op::Add, &op(world, Op::Add, &text("SELECT json_extract(value, '$.result.session_id'), json_extract(value, '$.result.revision') "), &world.look_up("persistence.sqlite.authority._runtime_picks:_RECEIPTS").await?).await?, &text("AND json_extract(value, '$.result.operation')='branch' AND json_extract(value, '$.result.branched_session_id')=?")).await?, Val::tuple([session_id.clone()])])).await?, "fetchone", Args::default()).await?;
        Ok(if world.is_true(&branched).await? {
            op(
                world,
                Op::Or,
                &picked,
                &call(
                    world,
                    "persistence.sqlite.authority._runtime_picks:picks_on",
                    Args::new([conn.clone()]).all(&branched, world).await?,
                )
                .await?,
            )
            .await?
        } else {
            picked.clone()
        })
    })
}

/// `persistence.sqlite.authority._runtime_picks:policy_picks`
fn policy_picks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.authority._runtime_picks:picks_on",
                    Args::new([conn.clone(), session_id.clone()]),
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

/// `persistence.sqlite.authority._runtime_picks:commit_refreshed_policy`
fn commit_refreshed_policy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let epoch = locals.shared("epoch");
        let session_id = locals.shared("session_id");
        let old = locals.shared("old");
        let new = locals.shared("new");
        let generation = locals.shared("generation");
        let require_idle = Shared::of(
            world
                .look_up("persistence.sqlite.authority._runtime_guards:require_idle")
                .await?,
        );
        let write = world.closure(
            "persistence.sqlite.authority._runtime_picks:commit_refreshed_policy.<locals>.write",
            &[],
            commit_refreshed_policy_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("epoch", &epoch),
                ("generation", &generation),
                ("holder", &holder),
                ("new", &new),
                ("old", &old),
                ("require_idle", &require_idle),
                ("session_id", &session_id),
            ],
        );
        world
            .call(&holder.get(), "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._runtime_picks:commit_refreshed_policy.<locals>.write`
fn commit_refreshed_policy_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.shared("epoch");
        let generation = locals.shared("generation");
        let holder = locals.shared("holder");
        let new = locals.shared("new");
        let old = locals.shared("old");
        let require_idle = locals.shared("require_idle");
        let session_id = locals.shared("session_id");
        call(
            world,
            "persistence.sqlite.authority._runtime_picks:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let snapshot = call(
            world,
            "persistence.sqlite.authority._runtime_picks:local_snapshot",
            Args::new([holder.get(), conn.clone(), session_id.get()]),
        )
        .await?;
        world
            .call(
                &require_idle.get(),
                "__call__",
                Args::new([
                    holder.get(),
                    conn.clone(),
                    call(
                        world,
                        "builtins:list",
                        Args::new([set(
                            world,
                            vec![
                                session_id.get(),
                                item(world, &snapshot, &text("target")).await?,
                            ],
                        )
                        .await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
        let current = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT runtime_generation FROM sessions WHERE id=?"),
                            Val::tuple([session_id.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if (!equal(
            world,
            &item(
                world,
                &item(world, &snapshot, &text("receipt")).await?,
                &text("policy"),
            )
            .await?,
            &old.get(),
        )
        .await?)
            || current.is_none()
            || (!equal(
                world,
                &item(world, &current, &Val::Int(0)).await?,
                &generation.get(),
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._runtime_picks:AuthorityRefusal",
                    Args::new([text("revision_conflict")]),
                )
                .await?,
            )
            .await);
        }
        item(
            world,
            &call(
                world,
                "persistence.sqlite.authority._runtime_picks:_commit_policy",
                Args::new([holder.get(), conn.clone(), session_id.get(), {
                    let new_1 = NewDict::default();
                    new_1.put(text("snapshot"), snapshot.clone());
                    new_1.put(text("policy"), new.get());
                    new_1.done()
                }]),
            )
            .await?,
            &Val::Int(1),
        )
        .await
    })
}

/// `persistence.sqlite.authority._runtime_picks:_fenced_row`
fn fenced_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let params = locals.take("params");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM sessions WHERE id=?"),
                            Val::tuple([session_id.clone()]),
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
                    "persistence.sqlite.authority._runtime_picks:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        if !equal(
            world,
            &item(world, &row, &text("runtime_revision")).await?,
            &item(world, &params, &text("expected_revision")).await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._runtime_picks:AuthorityRefusal",
                    Args::new([text("revision_conflict")]),
                )
                .await?,
            )
            .await);
        }
        if !equal(
            world,
            &item(world, &row, &text("runtime_generation")).await?,
            &item(world, &params, &text("expected_generation")).await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._runtime_picks:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        Ok(row.clone())
    })
}

/// `persistence.sqlite.authority._runtime_picks:prepare_chat_pick`
fn prepare_chat_pick(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.take("epoch");
        let key = locals.take("key");
        let digest = locals.take("digest");
        let session_id = locals.take("session_id");
        let params = locals.take("params");
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            call(
                world,
                "persistence.sqlite.authority._runtime_picks:_epoch",
                Args::new([conn.clone(), epoch.clone()]),
            )
            .await?;
            let replay = call(
                world,
                "persistence.sqlite.authority._runtime_picks:replay_mutation_receipt",
                Args::new([conn.clone(), key.clone(), digest.clone()]),
            )
            .await?;
            if !replay.is_none() {
                return Ok(Flow::Return({
                    let new_4 = NewDict::default();
                    new_4.put(text("receipt"), replay.clone());
                    new_4.done()
                }));
            }
            return Ok(Flow::Return({
                let new_5 = NewDict::default();
                new_5.put(
                    text("row"),
                    call(
                        world,
                        "builtins:dict",
                        Args::new([call(
                            world,
                            "persistence.sqlite.authority._runtime_picks:_fenced_row",
                            Args::new([conn.clone(), session_id.clone(), params.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                );
                new_5.done()
            }));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._runtime_picks:commit_chat_pick`
fn commit_chat_pick(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let key = locals.shared("key");
        let digest = locals.shared("digest");
        let session_id = locals.shared("session_id");
        let params = locals.shared("params");
        let result = locals.shared("result");
        let write = world.closure(
            "persistence.sqlite.authority._runtime_picks:commit_chat_pick.<locals>.write",
            &[],
            commit_chat_pick_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("digest", &digest),
                ("epoch", &epoch),
                ("key", &key),
                ("params", &params),
                ("result", &result),
                ("session_id", &session_id),
            ],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._runtime_picks:commit_chat_pick.<locals>.write`
fn commit_chat_pick_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let digest = locals.shared("digest");
        let epoch = locals.shared("epoch");
        let key = locals.shared("key");
        let params = locals.shared("params");
        let result = locals.shared("result");
        let session_id = locals.shared("session_id");
        call(
            world,
            "persistence.sqlite.authority._runtime_picks:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let replay = call(
            world,
            "persistence.sqlite.authority._runtime_picks:replay_mutation_receipt",
            Args::new([conn.clone(), key.get(), digest.get()]),
        )
        .await?;
        if !replay.is_none() {
            return Ok(replay.clone());
        }
        call(
            world,
            "persistence.sqlite.authority._runtime_picks:_fenced_row",
            Args::new([conn.clone(), session_id.get(), params.get()]),
        )
        .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET runtime_revision=runtime_revision+1 WHERE id=?"),
                    Val::tuple([session_id.get()]),
                ]),
            )
            .await?;
        let revision = item(
            world,
            &world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT runtime_revision FROM sessions WHERE id=?"),
                                Val::tuple([session_id.get()]),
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
        let committed = {
            let new_1 = NewDict::default();
            new_1.all(&result.get(), world).await?;
            new_1.put(text("revision"), revision.clone());
            new_1.done()
        };
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("INSERT INTO state_meta(key,value) VALUES(?,?)"),
                    Val::tuple([
                        key.get(),
                        call(
                            world,
                            "persistence.sqlite.authority._runtime_picks:_sqlite_text",
                            Args::new([call(
                                world,
                                "persistence.sqlite.authority._runtime_picks:_json",
                                Args::new([{
                                    let new_2 = NewDict::default();
                                    new_2.put(text("digest"), digest.get());
                                    new_2.put(text("result"), committed.clone());
                                    new_2.done()
                                }]),
                            )
                            .await?]),
                        )
                        .await?,
                    ]),
                ]),
            )
            .await?;
        Ok(committed.clone())
    })
}

/// `persistence.sqlite.authority._runtime_picks:defer_pick`
fn defer_pick(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let key = locals.shared("key");
        let digest = locals.shared("digest");
        let session_id = locals.shared("session_id");
        let operation = locals.shared("operation");
        let principal_id = locals.take("principal_id");
        let request_id = locals.take("request_id");
        let payload = locals.shared("payload");
        let shown_ = locals.shared("shown");
        call(
            world,
            "persistence.sqlite.authority._runtime_picks:parse_mutation",
            Args::new([operation.get(), payload.get()]),
        )
        .await?;
        let pick = Shared::of({
            let new_1 = NewDict::default();
            new_1.put(text("principal_id"), principal_id.clone());
            new_1.put(text("request_id"), request_id.clone());
            new_1.put(text("payload"), payload.get());
            new_1.put(
                text("application_id"),
                op(world, Op::Add, &text("deferred-pick:"), &request_id).await?,
            );
            new_1.done()
        });
        let write = world.closure(
            "persistence.sqlite.authority._runtime_picks:defer_pick.<locals>.write",
            &[],
            defer_pick_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("digest", &digest),
                ("epoch", &epoch),
                ("key", &key),
                ("operation", &operation),
                ("payload", &payload),
                ("pick", &pick),
                ("session_id", &session_id),
                ("shown", &shown_),
            ],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._runtime_picks:defer_pick.<locals>.write`
fn defer_pick_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let digest = locals.shared("digest");
        let epoch = locals.shared("epoch");
        let key = locals.shared("key");
        let operation = locals.shared("operation");
        let payload = locals.shared("payload");
        let pick = locals.shared("pick");
        let session_id = locals.shared("session_id");
        let shown_ = locals.shared("shown");
        call(
            world,
            "persistence.sqlite.authority._runtime_picks:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let replay = call(
            world,
            "persistence.sqlite.authority._runtime_picks:replay_mutation_receipt",
            Args::new([conn.clone(), key.get(), digest.get()]),
        )
        .await?;
        if !replay.is_none() {
            return Ok(replay.clone());
        }
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT runtime_revision, runtime_generation FROM sessions WHERE id=?"), Val::tuple([session_id.get()])])).await?, "fetchone", Args::default()).await?;
        if row.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._runtime_picks:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        let stored = world.call(&world.call(&conn, "execute", Args::new([text("SELECT value FROM state_meta WHERE key=?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.authority._runtime_picks:DEFERRED_PICK_PREFIX").await?, &session_id.get()).await?])])).await?, "fetchone", Args::default()).await?;
        let current = if world.is_true(&stored).await? {
            call(
                world,
                "json:loads",
                Args::new([item(world, &stored, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            NewDict::default().done()
        };
        let mut value = Val::None;
        let mut picked = Val::None;
        if equal(world, &operation.get(), &text("reasoning")).await? {
            world
                .call(
                    &world
                        .call(
                            &current,
                            "get",
                            Args::new([text("payload"), NewDict::default().done()]),
                        )
                        .await?,
                    "pop",
                    Args::new([text("reasoning"), Val::None]),
                )
                .await?;
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    {
                        let new_1 = NewDict::default();
                        new_1.all(&current, world).await?;
                        new_1.put(text("reasoning"), pick.get());
                        new_1.done()
                    },
                    {
                        let new_2 = NewDict::default();
                        new_2.put(
                            text("effort"),
                            item(world, &payload.get(), &text("effort")).await?,
                        );
                        new_2.done()
                    },
                ]),
            )
            .await?;
            value = part_3;
            picked = part_4;
        } else {
            let older = Val::Bool(
                (contains(world, &current, &text("reasoning")).await?)
                    && (!contains(world, &payload.get(), &text("reasoning")).await?),
            );
            value = {
                let new_5 = NewDict::default();
                new_5.all(&pick.get(), world).await?;
                new_5
                    .all(
                        &if world.is_true(&older).await? {
                            {
                                let new_6 = NewDict::default();
                                new_6.put(
                                    text("reasoning"),
                                    item(world, &current, &text("reasoning")).await?,
                                );
                                new_6.done()
                            }
                        } else {
                            NewDict::default().done()
                        },
                        world,
                    )
                    .await?;
                new_5.done()
            };
            picked = {
                let new_7 = NewDict::default();
                new_7.put(text("model"), {
                    let first_8 = shown_.get();
                    if world.is_true(&first_8).await? {
                        first_8
                    } else {
                        item(world, &payload.get(), &text("model")).await?
                    }
                });
                new_7.done()
            };
        }
        let result = {
            let new_9 = NewDict::default();
            new_9.put(text("session_id"), session_id.get());
            new_9.put(text("operation"), operation.get());
            new_9.put(text("status"), text("deferred"));
            new_9.all(&picked, world).await?;
            new_9.put(text("revision"), item(world, &row, &Val::Int(0)).await?);
            new_9.put(
                text("execution_generation"),
                item(world, &row, &Val::Int(1)).await?,
            );
            new_9.done()
        };
        world.call(&conn, "execute", Args::new([text("INSERT INTO state_meta(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.authority._runtime_picks:DEFERRED_PICK_PREFIX").await?, &session_id.get()).await?, call(world, "persistence.sqlite.authority._runtime_picks:_sqlite_payload_json", Args::new([value.clone()])).await?])])).await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("INSERT INTO state_meta(key,value) VALUES(?,?)"),
                    Val::tuple([
                        key.get(),
                        call(
                            world,
                            "persistence.sqlite.authority._runtime_picks:_sqlite_text",
                            Args::new([call(
                                world,
                                "persistence.sqlite.authority._runtime_picks:_json",
                                Args::new([{
                                    let new_10 = NewDict::default();
                                    new_10.put(text("digest"), digest.get());
                                    new_10.put(text("result"), result.clone());
                                    new_10.done()
                                }]),
                            )
                            .await?]),
                        )
                        .await?,
                    ]),
                ]),
            )
            .await?;
        Ok(result.clone())
    })
}

/// `persistence.sqlite.authority._runtime_picks:deferred_pick`
fn deferred_pick(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let mut row = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT value FROM state_meta WHERE key=?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.authority._runtime_picks:DEFERRED_PICK_PREFIX").await?, &session_id).await?])])).await?, "fetchone", Args::default()).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(if world.is_true(&row).await? {
            item(world, &row, &Val::Int(0)).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.authority._runtime_picks:forget_deferred_pick`
fn forget_deferred_pick(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.shared("session_id");
        let stored = locals.shared("stored");
        world.call(&holder, "_execute_write", Args::new([world.closure("persistence.sqlite.authority._runtime_picks:forget_deferred_pick.<locals>.<lambda>", &[], forget_deferred_pick_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("session_id", &session_id), ("stored", &stored)])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._runtime_picks:forget_deferred_pick.<locals>.<lambda>`
fn forget_deferred_pick_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.shared("session_id");
        let stored = locals.shared("stored");
        Ok(world.call(&conn, "execute", Args::new([text("DELETE FROM state_meta WHERE key=? AND value=?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.authority._runtime_picks:DEFERRED_PICK_PREFIX").await?, &session_id.get()).await?, stored.get()])])).await?)
    })
}

/// `persistence.sqlite.authority._runtime_picks:replace_deferred_pick`
fn replace_deferred_pick(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.shared("session_id");
        let stored = locals.shared("stored");
        let pick = locals.take("pick");
        let rest = Shared::of(
            call(
                world,
                "persistence.sqlite.authority._runtime_picks:_sqlite_payload_json",
                Args::new([pick.clone()]),
            )
            .await?,
        );
        world.call(&holder, "_execute_write", Args::new([world.closure("persistence.sqlite.authority._runtime_picks:replace_deferred_pick.<locals>.<lambda>", &[], replace_deferred_pick_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("rest", &rest), ("session_id", &session_id), ("stored", &stored)])])).await?;
        Ok(rest.get())
    })
}

/// `persistence.sqlite.authority._runtime_picks:replace_deferred_pick.<locals>.<lambda>`
fn replace_deferred_pick_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let rest = locals.shared("rest");
        let session_id = locals.shared("session_id");
        let stored = locals.shared("stored");
        Ok(world.call(&conn, "execute", Args::new([text("UPDATE state_meta SET value=? WHERE key=? AND value=?"), Val::tuple([rest.get(), op(world, Op::Add, &world.look_up("persistence.sqlite.authority._runtime_picks:DEFERRED_PICK_PREFIX").await?, &session_id.get()).await?, stored.get()])])).await?)
    })
}

/// `persistence.sqlite.authority._runtime_picks:mark_deferred_pick_asked`
fn mark_deferred_pick_asked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.shared("session_id");
        let stored = locals.shared("stored");
        let confirm = locals.take("confirm");
        let mut pick = Val::None;
        let mut done_1 = block(async {
            pick = call(world, "json:loads", Args::new([stored.get()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.authority._runtime_picks:AuthorityRefusal",
                            Args::new([text("invalid_params")]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        done_1?;
        if !(world
            .is_instance(&pick, &world.name("builtins:dict")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._runtime_picks:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let value = Shared::of(
            call(
                world,
                "persistence.sqlite.authority._runtime_picks:_sqlite_payload_json",
                Args::new([{
                    let new_3 = NewDict::default();
                    new_3.all(&pick, world).await?;
                    new_3.put(text("awaiting_confirm"), confirm.clone());
                    new_3.done()
                }]),
            )
            .await?,
        );
        world.call(&holder, "_execute_write", Args::new([world.closure("persistence.sqlite.authority._runtime_picks:mark_deferred_pick_asked.<locals>.<lambda>", &[], mark_deferred_pick_asked_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("session_id", &session_id), ("stored", &stored), ("value", &value)])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._runtime_picks:mark_deferred_pick_asked.<locals>.<lambda>`
fn mark_deferred_pick_asked_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.shared("session_id");
        let stored = locals.shared("stored");
        let value = locals.shared("value");
        Ok(world.call(&conn, "execute", Args::new([text("UPDATE state_meta SET value=? WHERE key=? AND value=?"), Val::tuple([value.get(), op(world, Op::Add, &world.look_up("persistence.sqlite.authority._runtime_picks:DEFERRED_PICK_PREFIX").await?, &session_id.get()).await?, stored.get()])])).await?)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.authority._runtime_picks:local_snapshot",
        local_snapshot
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:validate_prepared",
        validate_prepared
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:_commit_policy",
        commit_policy
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:model_in_transaction",
        model_in_transaction
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:reasoning_in_transaction",
        reasoning_in_transaction
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:workspace_in_transaction",
        workspace_in_transaction
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:editor_mcp_in_transaction",
        editor_mcp_in_transaction
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:edit_policy_in_transaction",
        edit_policy_in_transaction
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:picks_on",
        picks_on
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:policy_picks",
        policy_picks
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:commit_refreshed_policy",
        commit_refreshed_policy
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:commit_refreshed_policy.<locals>.write",
        commit_refreshed_policy_write
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:_fenced_row",
        fenced_row
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:prepare_chat_pick",
        prepare_chat_pick
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:commit_chat_pick",
        commit_chat_pick
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:commit_chat_pick.<locals>.write",
        commit_chat_pick_write
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:defer_pick",
        defer_pick
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:defer_pick.<locals>.write",
        defer_pick_write
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:deferred_pick",
        deferred_pick
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:forget_deferred_pick",
        forget_deferred_pick
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:forget_deferred_pick.<locals>.<lambda>",
        forget_deferred_pick_lambda
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:replace_deferred_pick",
        replace_deferred_pick
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:replace_deferred_pick.<locals>.<lambda>",
        replace_deferred_pick_lambda
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:mark_deferred_pick_asked",
        mark_deferred_pick_asked
    ),
    code!(
        "persistence.sqlite.authority._runtime_picks:mark_deferred_pick_asked.<locals>.<lambda>",
        mark_deferred_pick_asked_lambda
    ),
];
