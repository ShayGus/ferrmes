//! `persistence.sqlite.authority._mutation` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.authority._mutation:authorize_write`
fn authorize_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let history = locals.take("history");
        let session_id = locals.take("session_id");
        let owner = locals.take("owner");
        let authorize_history = world
            .look_up("persistence.sqlite.authority._binding_history:authorize_history")
            .await?;
        let import_history_control = world
            .look_up("persistence.sqlite.authority._binding_history:import_history_control")
            .await?;
        if !(world
            .is_instance(
                &history,
                &world
                    .look_up("persistence.sqlite.authority._mutation:ClaimHistory")
                    .await?,
            )
            .await?)
        {
            world
                .call(
                    &import_history_control,
                    "__call__",
                    Args::new([
                        conn.clone(),
                        world.get(&history, "actor").await?,
                        world.get(&history, "session_ids").await?,
                    ]),
                )
                .await?;
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &authorize_history,
                        "__call__",
                        Args::new([
                            conn.clone(),
                            world.get(&history, "actor").await?,
                            session_id.clone(),
                        ])
                        .with("claim", Val::Bool(true))
                        .with("owner", owner.clone()),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._mutation:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._mutation:mutate_runtime_session`
fn mutate_runtime_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let epoch = locals.shared("epoch");
        let principal_id = locals.take("principal_id");
        let session_id = locals.shared("session_id");
        let request_id = locals.take("request_id");
        let expected_revision = locals.shared("expected_revision");
        let operation = locals.shared("operation");
        let payload = locals.shared("payload");
        let expected_generation = locals.shared("expected_generation");
        let live_guard = locals.shared("live_guard");
        let history = locals.shared("history");
        let prepare_only = locals.shared("prepare_only");
        let prepared = locals.shared("prepared");
        let media_root = locals.shared("media_root");
        let owner = locals.shared("owner");
        let profile_dir = locals.take("profile_dir");
        let mut each_1 = Each::of(
            world,
            &Val::tuple([principal_id.clone(), session_id.get(), request_id.clone()]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let value = thing_2;
            call(
                world,
                "persistence.sqlite.authority._mutation:_text",
                Args::new([value.clone()]),
            )
            .await?;
        }
        if (!is_same(
            &call(world, "builtins:type", Args::new([expected_revision.get()])).await?,
            &world.name("builtins:int")?,
        )) || (ordered(
            world,
            &expected_revision.get(),
            &Val::Int(0),
            std::cmp::Ordering::is_lt,
        )
        .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._mutation:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite.authority._mutation:parse_mutation",
            Args::new([operation.get(), payload.get()]),
        )
        .await?;
        if !expected_generation.get().is_none()
            && ((!is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([expected_generation.get()]),
                )
                .await?,
                &world.name("builtins:int")?,
            )) || (ordered(
                world,
                &expected_generation.get(),
                &Val::Int(0),
                std::cmp::Ordering::is_lt,
            )
            .await?))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._mutation:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        if (contains(
            world,
            &set(
                world,
                vec![
                    text("delete"),
                    text("rewind"),
                    text("reset"),
                    text("branch"),
                    text("model"),
                    text("compress"),
                ],
            )
            .await?,
            &operation.get(),
        )
        .await?)
            && expected_generation.get().is_none()
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._mutation:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        payload.set(
            call(
                world,
                "json:loads",
                Args::new([call(
                    world,
                    "persistence.sqlite.authority._mutation:_json",
                    Args::new([payload.get()]),
                )
                .await?]),
            )
            .await?,
        );
        let [part_3, part_4] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.authority._mutation:mutation_receipt_key",
                Args::new([principal_id.clone(), session_id.get(), request_id.clone()])
                    .with("operation", operation.get())
                    .with("payload", payload.get())
                    .with("expected_revision", expected_revision.get())
                    .with("expected_generation", expected_generation.get()),
            )
            .await?,
        )
        .await?;
        let key = Shared::of(part_3);
        let digest = Shared::of(part_4);
        let import_max_sessions = world
            .look_up("persistence.sqlite.conversation._store.core:_IMPORT_MAX_SESSIONS")
            .await?;
        let import_memberships = world
            .look_up("persistence.sqlite.housekeeping._portability:_import_memberships")
            .await?;
        let memberships = Shared::of(NewDict::default().done());
        if (equal(world, &operation.get(), &text("import")).await?)
            && !profile_dir.is_none()
            && (ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([item(world, &payload.get(), &text("sessions")).await?]),
                )
                .await?,
                &import_max_sessions,
                std::cmp::Ordering::is_le,
            )
            .await?)
        {
            memberships.set(
                world
                    .call(
                        &import_memberships,
                        "__call__",
                        Args::new([
                            item(world, &payload.get(), &text("sessions")).await?,
                            profile_dir.clone(),
                        ]),
                    )
                    .await?,
            );
        }
        let write = world.closure(
            "persistence.sqlite.authority._mutation:mutate_runtime_session.<locals>.write",
            &[],
            mutate_runtime_session_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("digest", &digest),
                ("epoch", &epoch),
                ("expected_generation", &expected_generation),
                ("expected_revision", &expected_revision),
                ("history", &history),
                ("holder", &holder),
                ("key", &key),
                ("live_guard", &live_guard),
                ("media_root", &media_root),
                ("memberships", &memberships),
                ("operation", &operation),
                ("owner", &owner),
                ("payload", &payload),
                ("prepare_only", &prepare_only),
                ("prepared", &prepared),
                ("session_id", &session_id),
            ],
        );
        world
            .call(&holder.get(), "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._mutation:mutate_runtime_session.<locals>.write`
fn mutate_runtime_session_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let digest = locals.shared("digest");
        let epoch = locals.shared("epoch");
        let expected_generation = locals.shared("expected_generation");
        let expected_revision = locals.shared("expected_revision");
        let history = locals.shared("history");
        let holder = locals.shared("holder");
        let key = locals.shared("key");
        let live_guard = locals.shared("live_guard");
        let media_root = locals.shared("media_root");
        let memberships = locals.shared("memberships");
        let operation = locals.shared("operation");
        let owner = locals.shared("owner");
        let payload = locals.shared("payload");
        let prepare_only = locals.shared("prepare_only");
        let prepared = locals.shared("prepared");
        let session_id = locals.shared("session_id");
        call(
            world,
            "persistence.sqlite.authority._mutation:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let replay = call(
            world,
            "persistence.sqlite.authority._mutation:replay_mutation_receipt",
            Args::new([conn.clone(), key.get(), digest.get()]),
        )
        .await?;
        if !replay.is_none() {
            return Ok(Val::tuple([replay.clone(), Val::None, Val::Bool(true)]));
        }
        let session = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM sessions WHERE id=?"),
                            Val::tuple([session_id.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if session.is_none() && (!equal(world, &operation.get(), &text("import")).await?) {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._mutation:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        let revision = if world.is_true(&session).await? {
            item(world, &session, &text("runtime_revision")).await?
        } else {
            Val::Int(0)
        };
        if !equal(world, &revision, &expected_revision.get()).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._mutation:AuthorityRefusal",
                    Args::new([text("revision_conflict")]),
                )
                .await?,
            )
            .await);
        }
        if !expected_generation.get().is_none()
            && (session.is_none()
                || (!equal(
                    world,
                    &item(world, &session, &text("runtime_generation")).await?,
                    &expected_generation.get(),
                )
                .await?))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._mutation:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        if !live_guard.get().is_none() {
            if equal(world, &operation.get(), &text("delete")).await? {
                let delete_targets = world
                    .look_up("persistence.sqlite.authority._runtime_guards:delete_targets")
                    .await?;
                world
                    .call(
                        &delete_targets,
                        "__call__",
                        Args::new([conn.clone(), session_id.get(), owner.get()]),
                    )
                    .await?;
            }
            return Err(raised(
                world,
                &world
                    .call(&live_guard.get(), "refusal", Args::default())
                    .await?,
            )
            .await);
        }
        if !history.get().is_none() {
            call(
                world,
                "persistence.sqlite.authority._mutation:authorize_write",
                Args::new([conn.clone(), history.get(), session_id.get(), owner.get()]),
            )
            .await?;
        }
        if world.is_true(&prepare_only.get()).await? {
            let local_snapshot = world
                .look_up("persistence.sqlite.authority._runtime_picks:local_snapshot")
                .await?;
            let snapshot = world
                .call(
                    &local_snapshot,
                    "__call__",
                    Args::new([holder.get(), conn.clone(), session_id.get()]).with(
                        "require_advanceable",
                        Val::Bool(!equal(world, &operation.get(), &text("branch")).await?),
                    ),
                )
                .await?;
            if equal(world, &operation.get(), &text("branch")).await? {
                let require_branchable = world
                    .look_up("persistence.sqlite.authority._runtime_guards:require_branchable")
                    .await?;
                world
                    .call(
                        &require_branchable,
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
            }
            return Ok(Val::tuple([
                {
                    let new_1 = NewDict::default();
                    new_1.put(text("snapshot"), snapshot.clone());
                    new_1.done()
                },
                Val::None,
                Val::Bool(false),
            ]));
        }
        let [part_2, part_3] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.authority._mutation:apply_action",
                Args::new([
                    holder.get(),
                    conn.clone(),
                    session_id.get(),
                    operation.get(),
                    payload.get(),
                ])
                .with("prepared", prepared.get())
                .with("media_root", media_root.get())
                .with("owner", owner.get())
                .with("memberships", memberships.get()),
            )
            .await?,
        )
        .await?;
        let affected = part_2;
        let projection = part_3;
        let mut gone = Val::None;
        if equal(world, &operation.get(), &text("delete")).await? {
            gone = call(
                world,
                "persistence.sqlite.authority._mutation:SessionGone",
                Args::new([
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([{
                            let first_4 = world
                                .call(&projection, "get", Args::new([text("deleted_ids")]))
                                .await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                Val::tuple([session_id.get()])
                            }
                        }]),
                    )
                    .await?,
                    text("delete"),
                ]),
            )
            .await?;
        } else if matches!(
            world
                .call(&payload.get(), "get", Args::new([text("archived")]))
                .await?,
            Val::Bool(true)
        ) && !session.is_none()
            && !(world
                .is_true(&item(world, &session, &text("archived")).await?)
                .await?)
        {
            gone = call(
                world,
                "persistence.sqlite.authority._mutation:SessionGone",
                Args::new([
                    {
                        let first_5 =
                            call(world, "builtins:tuple", Args::new([affected.clone()])).await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            Val::tuple([session_id.get()])
                        }
                    },
                    text("archive"),
                ]),
            )
            .await?;
        }
        world
            .call(
                &conn,
                "executemany",
                Args::new([
                    text("UPDATE sessions SET runtime_revision=runtime_revision+1 WHERE id=?"),
                    list({
                        let mut all_6 = Vec::new();
                        let mut each_7 = Each::of(world, &affected).await?;
                        while let Some(thing_8) = each_7.next(world).await? {
                            let target = thing_8;
                            all_6.push(Val::tuple([target.clone()]));
                        }
                        all_6
                    }),
                ]),
            )
            .await?;
        let updated = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM sessions WHERE id=?"),
                            Val::tuple([session_id.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        let result = {
            let new_9 = NewDict::default();
            new_9.put(text("session_id"), session_id.get());
            new_9.put(
                text("revision"),
                if world.is_true(&updated).await? {
                    item(world, &updated, &text("runtime_revision")).await?
                } else {
                    op(world, Op::Add, &expected_revision.get(), &Val::Int(1)).await?
                },
            );
            new_9.put(
                text("execution_generation"),
                if world.is_true(&updated).await? {
                    item(world, &updated, &text("runtime_generation")).await?
                } else {
                    expected_generation.get()
                },
            );
            new_9.put(text("operation"), operation.get());
            new_9.all(&projection, world).await?;
            new_9.done()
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
                            "persistence.sqlite.authority._mutation:_sqlite_text",
                            Args::new([call(
                                world,
                                "persistence.sqlite.authority._mutation:_json",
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
        Ok(Val::tuple([result.clone(), gone.clone(), Val::Bool(false)]))
    })
}

/// `persistence.sqlite.authority._mutation:apply_action`
fn apply_action(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let operation = locals.take("operation");
        let payload = locals.take("payload");
        let prepared = locals.take("prepared");
        let media_root = locals.take("media_root");
        let owner = locals.take("owner");
        let memberships = locals.take("memberships");
        if equal(world, &operation, &text("compress")).await? {
            let compress_in_transaction = world
                .look_up("persistence.sqlite.authority._mutation_publish:compress_in_transaction")
                .await?;
            return world
                .call(
                    &compress_in_transaction,
                    "__call__",
                    Args::new([
                        holder.clone(),
                        conn.clone(),
                        session_id.clone(),
                        payload.clone(),
                        prepared.clone(),
                    ]),
                )
                .await;
        }
        if contains(
            world,
            &set(
                world,
                vec![
                    text("model"),
                    text("reasoning"),
                    text("workspace"),
                    text("editor_mcp"),
                    text("edit_policy"),
                ],
            )
            .await?,
            &operation,
        )
        .await?
        {
            let policy_handlers = world
                .look_up("persistence.sqlite.authority._runtime_picks:POLICY_HANDLERS")
                .await?;
            return world
                .call(
                    &item(world, &policy_handlers, &operation).await?,
                    "__call__",
                    Args::new([
                        holder.clone(),
                        conn.clone(),
                        session_id.clone(),
                        payload.clone(),
                        prepared.clone(),
                    ]),
                )
                .await;
        }
        if equal(world, &operation, &text("branch")).await? {
            let branch_in_transaction = world
                .look_up("persistence.sqlite.authority._mutation_publish:branch_in_transaction")
                .await?;
            return world
                .call(
                    &branch_in_transaction,
                    "__call__",
                    Args::new([
                        holder.clone(),
                        conn.clone(),
                        session_id.clone(),
                        payload.clone(),
                        prepared.clone(),
                    ]),
                )
                .await;
        }
        let reset_in_transaction = world
            .look_up("persistence.sqlite.authority._mutation_publish:reset_in_transaction")
            .await?;
        let handlers = {
            let new_1 = NewDict::default();
            new_1.put(
                text("delete"),
                call(
                    world,
                    "persistence.sqlite.authority._mutation:partial",
                    Args::new([world
                        .look_up("persistence.sqlite.authority._mutation:_delete")
                        .await?])
                    .with("media_root", media_root.clone())
                    .with("owner", owner.clone()),
                )
                .await?,
            );
            new_1.put(
                text("import"),
                call(
                    world,
                    "persistence.sqlite.authority._mutation:partial",
                    Args::new([world
                        .look_up("persistence.sqlite.authority._mutation:_import")
                        .await?])
                    .with("owner", owner.clone())
                    .with("memberships", {
                        let first_2 = memberships.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            NewDict::default().done()
                        }
                    }),
                )
                .await?,
            );
            new_1.put(
                text("rewind"),
                world
                    .look_up("persistence.sqlite.authority._mutation:_rewind")
                    .await?,
            );
            new_1.put(text("reset"), reset_in_transaction.clone());
            new_1.done()
        };
        if contains(world, &handlers, &operation).await? {
            return world
                .call(
                    &item(world, &handlers, &operation).await?,
                    "__call__",
                    Args::new([
                        holder.clone(),
                        conn.clone(),
                        session_id.clone(),
                        payload.clone(),
                    ]),
                )
                .await;
        }
        let compression_tip_on = world
            .look_up("persistence.sqlite.conversation._store.compression:_compression_tip_on")
            .await?;
        let lineage_cte_sql = world
            .look_up("persistence.sqlite.conversation._store.sessions:_LINEAGE_CTE_SQL")
            .await?;
        let set_lineage_column_in_transaction = world.look_up("persistence.sqlite.conversation._store.sessions:_set_lineage_column_in_transaction").await?;
        let retire_canonical_bot_chat_in_transaction = world.look_up("persistence.sqlite.conversation._store.titles:_retire_canonical_bot_chat_in_transaction").await?;
        let set_session_title_in_transaction = world
            .look_up(
                "persistence.sqlite.conversation._store.titles:_set_session_title_in_transaction",
            )
            .await?;
        let sanitize_title = world
            .look_up("persistence.sqlite.conversation._store.titles:sanitize_title")
            .await?;
        let affected = call(world, "builtins:set", Args::default()).await?;
        let result = NewDict::default().done();
        let mut tip = Val::None;
        let mut written = Val::None;
        let mut lineage = Val::None;
        let mut sid = Val::None;
        let mut membership = Val::None;
        let mut stored = Val::None;
        let mut column = Val::None;
        let mut each_3 = Each::of(
            world,
            &world.call(&payload, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let key = part_5;
            let value = part_6;
            if equal(world, &key, &text("voice_chat")).await? {
                world
                    .call(
                        &affected,
                        "update",
                        Args::new([call(
                            world,
                            "persistence.sqlite.authority._mutation:_mark_voice_chat",
                            Args::new([
                                conn.clone(),
                                world
                                    .call(
                                        &compression_tip_on,
                                        "__call__",
                                        Args::new([
                                            holder.clone(),
                                            conn.clone(),
                                            session_id.clone(),
                                        ]),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?;
            } else if equal(world, &key, &text("title")).await? {
                tip = world
                    .call(
                        &compression_tip_on,
                        "__call__",
                        Args::new([holder.clone(), conn.clone(), session_id.clone()]),
                    )
                    .await?;
                written = if world
                    .is_true(
                        &world
                            .call(&payload, "get", Args::new([text("voice_chat")]))
                            .await?,
                    )
                    .await?
                {
                    call(
                        world,
                        "persistence.sqlite.authority._mutation:_title_voice_chat",
                        Args::new([holder.clone(), conn.clone(), tip.clone(), value.clone()]),
                    )
                    .await?
                } else {
                    world
                        .call(
                            &set_session_title_in_transaction,
                            "__call__",
                            Args::new([holder.clone(), conn.clone(), tip.clone(), value.clone()])
                                .with(
                                "source",
                                world
                                    .look_up(
                                        "persistence.sqlite.authority._mutation:TITLE_SOURCE_USER",
                                    )
                                    .await?,
                            ),
                        )
                        .await?
                };
                world
                    .call(&affected, "update", Args::new([written.clone()]))
                    .await?;
                if world.is_true(&written).await? {
                    lineage = list({
                        let mut all_7 = Vec::new();
                        let mut each_8 = Each::of(
                            world,
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([
                                        op(
                                            world,
                                            Op::Add,
                                            &lineage_cte_sql,
                                            &text("SELECT id FROM lineage"),
                                        )
                                        .await?,
                                        Val::tuple([session_id.clone(), session_id.clone()]),
                                    ]),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let row = thing_9;
                            all_7.push(item(world, &row, &Val::Int(0)).await?);
                        }
                        all_7
                    });
                    world
                        .call(&affected, "update", Args::new([lineage.clone()]))
                        .await?;
                    if !(world
                        .is_true(
                            &world
                                .call(&sanitize_title, "__call__", Args::new([value.clone()]))
                                .await?,
                        )
                        .await?)
                    {
                        let mut each_10 = Each::of(world, &lineage).await?;
                        while let Some(thing_11) = each_10.next(world).await? {
                            sid = thing_11;
                            world.call(&affected, "update", Args::new([world.call(&set_session_title_in_transaction, "__call__", Args::new([holder.clone(), conn.clone(), sid.clone(), value.clone()]).with("source", world.look_up("persistence.sqlite.authority._mutation:TITLE_SOURCE_USER").await?)).await?])).await?;
                        }
                    }
                }
                put_item(
                    world,
                    &result,
                    &key,
                    item(
                        world,
                        &world
                            .call(
                                &world
                                    .call(
                                        &conn,
                                        "execute",
                                        Args::new([
                                            text("SELECT title FROM sessions WHERE id=?"),
                                            Val::tuple([tip.clone()]),
                                        ]),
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
                .await?;
            } else if equal(world, &key, &text("project_membership")).await? {
                membership = call(
                    world,
                    "persistence.sqlite.authority._mutation:parse_project_membership",
                    Args::new([value.clone()]),
                )
                .await?;
                stored = world
                    .call(&membership, "stored_value", Args::default())
                    .await?;
                world
                    .call(
                        &affected,
                        "update",
                        Args::new([world
                            .call(
                                &set_lineage_column_in_transaction,
                                "__call__",
                                Args::new([
                                    holder.clone(),
                                    conn.clone(),
                                    text("project_id"),
                                    session_id.clone(),
                                    stored.clone(),
                                ]),
                            )
                            .await?]),
                    )
                    .await?;
                put_item(
                    world,
                    &result,
                    &text("project_membership"),
                    world.call(&membership, "to_wire", Args::default()).await?,
                )
                .await?;
                put_item(world, &result, &text("project_id"), stored.clone()).await?;
            } else {
                column = if equal(world, &key, &text("unread")).await? {
                    text("last_read_at")
                } else {
                    key.clone()
                };
                stored = if equal(world, &key, &text("unread")).await? {
                    if world.is_true(&value).await? {
                        Val::Float(0.0)
                    } else {
                        call(world, "time:time", Args::default()).await?
                    }
                } else {
                    call(world, "builtins:int", Args::new([value.clone()])).await?
                };
                world
                    .call(
                        &affected,
                        "update",
                        Args::new([world
                            .call(
                                &set_lineage_column_in_transaction,
                                "__call__",
                                Args::new([
                                    holder.clone(),
                                    conn.clone(),
                                    column.clone(),
                                    session_id.clone(),
                                    stored.clone(),
                                ]),
                            )
                            .await?]),
                    )
                    .await?;
                if (equal(world, &key, &text("archived")).await?) && world.is_true(&value).await? {
                    world
                        .call(
                            &affected,
                            "update",
                            Args::new([world
                                .call(
                                    &retire_canonical_bot_chat_in_transaction,
                                    "__call__",
                                    Args::new([holder.clone(), conn.clone(), session_id.clone()]),
                                )
                                .await?]),
                        )
                        .await?;
                }
                put_item(world, &result, &key, value.clone()).await?;
            }
        }
        Ok(Val::tuple([affected.clone(), result.clone()]))
    })
}

/// `persistence.sqlite.authority._mutation:_delete`
fn delete(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        let media_root = locals.take("media_root");
        let owner = locals.take("owner");
        let delete_in_transaction = world
            .look_up("persistence.sqlite.authority._runtime_retirement:delete_in_transaction")
            .await?;
        world
            .call(
                &delete_in_transaction,
                "__call__",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    payload.clone(),
                ])
                .with("media_root", media_root.clone())
                .with("owner", owner.clone()),
            )
            .await
    })
}

/// `persistence.sqlite.authority._mutation:_rewind`
fn rewind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        let require_idle = world
            .look_up("persistence.sqlite.authority._runtime_guards:require_idle")
            .await?;
        let row_to_message_dict = world
            .look_up("persistence.sqlite.conversation._store.messages:_row_to_message_dict")
            .await?;
        let rewind_in_transaction = world
            .look_up(
                "persistence.sqlite.conversation._store.mutation_transcript:rewind_in_transaction",
            )
            .await?;
        let local_physical_target = world
            .look_up("persistence.sqlite.authority._local:local_physical_target")
            .await?;
        let physical = world
            .call(
                &local_physical_target,
                "__call__",
                Args::new([conn.clone(), session_id.clone()]),
            )
            .await?;
        world
            .call(
                &require_idle,
                "__call__",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    call(
                        world,
                        "builtins:list",
                        Args::new([set(world, vec![session_id.clone(), physical.clone()]).await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT role FROM messages WHERE id=? AND session_id=? AND active=1"), Val::tuple([item(world, &payload, &text("target_message_id")).await?, physical.clone()])])).await?, "fetchone", Args::default()).await?;
        if row.is_none()
            || (!equal(
                world,
                &item(world, &row, &text("role")).await?,
                &text("user"),
            )
            .await?)
        {
            if world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.authority._mutation:_summarized_by_compaction",
                        Args::new([
                            conn.clone(),
                            physical.clone(),
                            item(world, &payload, &text("target_message_id")).await?,
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                return Err(raised(world, &call(world, "persistence.sqlite.authority._mutation:AuthorityRefusal", Args::new([text("invalid_params")]).with("field", text("target_message_id")).with("detail", world.look_up("persistence.sqlite.authority._mutation:COMPACTED_TARGET_DETAIL").await?)).await?).await);
            }
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._mutation:AuthorityRefusal",
                    Args::new([text("invalid_params")])
                        .with("field", text("target_message_id"))
                        .with(
                            "detail",
                            text("target user message is no longer in session history"),
                        ),
                )
                .await?,
            )
            .await);
        }
        let live = call(
            world,
            "persistence.sqlite.authority._mutation:_carrier_live_view",
            Args::new([
                holder.clone(),
                conn.clone(),
                physical.clone(),
                item(world, &payload, &text("target_message_id")).await?,
            ]),
        )
        .await?;
        let [part_2, part_3, part_4, part_5] = unpack(
            world,
            &world
                .call(
                    &rewind_in_transaction,
                    "__call__",
                    Args::new([
                        holder.clone(),
                        conn.clone(),
                        physical.clone(),
                        item(world, &payload, &text("target_message_id")).await?,
                    ])
                    .with("preserve_compaction_handoff", {
                        let first_1 = Val::Bool(!live.is_none());
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            world
                                .call(
                                    &payload,
                                    "get",
                                    Args::new([
                                        text("preserve_compaction_handoff"),
                                        Val::Bool(false),
                                    ]),
                                )
                                .await?
                        }
                    }),
                )
                .await?,
        )
        .await?;
        let mut target = part_2;
        let ids = part_3;
        let head = part_4;
        let replacement = part_5;
        target = world
            .call(
                &row_to_message_dict,
                "__call__",
                Args::new([holder.clone(), target.clone()])
                    .with("warn_context", text("rewind receipt"))
                    .with("summary_flag", Val::Bool(true)),
            )
            .await?;
        if !live.is_none() {
            put_item(
                world,
                &target,
                &text("content"),
                world
                    .call(&live, "get", Args::new([text("content")]))
                    .await?,
            )
            .await?;
        }
        put_item(
            world,
            &target,
            &text("content"),
            call(
                world,
                "persistence.sqlite.authority._mutation:typed_prompt_content",
                Args::new([
                    world
                        .call(&target, "get", Args::new([text("content")]))
                        .await?,
                    target.clone(),
                ]),
            )
            .await?,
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
        Ok(Val::tuple([
            set(world, vec![session_id.clone(), physical.clone()]).await?,
            {
                let new_6 = NewDict::default();
                new_6.put(
                    text("rewound_count"),
                    call(world, "builtins:len", Args::new([ids.clone()])).await?,
                );
                new_6.put(text("target_message"), target.clone());
                new_6.put(text("new_head_id"), head.clone());
                new_6.put(text("replacement_message_id"), replacement.clone());
                new_6.done()
            },
        ]))
    })
}

/// `persistence.sqlite.authority._mutation:_summarized_by_compaction`
fn summarized_by_compaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let physical = locals.take("physical");
        let message_id = locals.take("message_id");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT session_id, role, active, compacted FROM messages WHERE id=?"), Val::tuple([message_id.clone()])])).await?, "fetchone", Args::default()).await?;
        if row.is_none()
            || (!equal(
                world,
                &item(world, &row, &text("role")).await?,
                &text("user"),
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if equal(
            world,
            &item(world, &row, &text("session_id")).await?,
            &physical,
        )
        .await?
        {
            return Ok(Val::Bool(
                (equal(
                    world,
                    &item(world, &row, &text("active")).await?,
                    &Val::Int(0),
                )
                .await?)
                    && (equal(
                        world,
                        &item(world, &row, &text("compacted")).await?,
                        &Val::Int(1),
                    )
                    .await?),
            ));
        }
        if !((equal(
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
            .await?))
        {
            return Ok(Val::Bool(false));
        }
        let expand_compression_lineage_ids = world
            .look_up(
                "persistence.sqlite.conversation._store.sessions:_expand_compression_lineage_ids",
            )
            .await?;
        let chain_cap = world
            .look_up("persistence.sqlite.conversation._store.compression:_CHAIN_CAP")
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                set(world, vec![physical.clone()]).await?,
                list(vec![physical.clone()]),
            ]),
        )
        .await?;
        let lineage = part_1;
        let mut frontier = part_2;
        let mut each_3 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([chain_cap.clone()])).await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let _unused = thing_4;
            frontier = list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(
                    world,
                    &world
                        .call(
                            &expand_compression_lineage_ids,
                            "__call__",
                            Args::new([conn.clone(), frontier.clone()]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let sid = thing_7;
                    if !(!contains(world, &lineage, &sid).await?) {
                        continue;
                    }
                    all_5.push(sid.clone());
                }
                all_5
            });
            if !world.is_true(&frontier).await? {
                break;
            }
            world
                .call(&lineage, "update", Args::new([frontier.clone()]))
                .await?;
        }
        Ok(Val::Bool(
            contains(
                world,
                &lineage,
                &item(world, &row, &text("session_id")).await?,
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite.authority._mutation:_carrier_live_view`
fn carrier_live_view(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let message_id = locals.take("message_id");
        let split_user_originated_turn = world
            .look_up("session_rules.turns:split_user_originated_turn")
            .await?;
        let row_to_message_dict = world
            .look_up("persistence.sqlite.conversation._store.messages:_row_to_message_dict")
            .await?;
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM messages WHERE id=? AND session_id=? AND active=1"),
                            Val::tuple([message_id.clone(), session_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        let message = {
            let first_1 = row.clone();
            if world.is_true(&first_1).await? {
                world
                    .call(
                        &row_to_message_dict,
                        "__call__",
                        Args::new([holder.clone(), row.clone()])
                            .with("warn_context", text("rewind target"))
                            .with("summary_flag", Val::Bool(true)),
                    )
                    .await?
            } else {
                first_1
            }
        };
        let [part_2, part_3] = unpack(
            world,
            &if world.is_true(&message).await? {
                world
                    .call(
                        &split_user_originated_turn,
                        "__call__",
                        Args::new([message.clone()]),
                    )
                    .await?
            } else {
                Val::tuple([Val::None, Val::None])
            },
        )
        .await?;
        let handoff = part_2;
        let live = part_3;
        Ok(if !handoff.is_none() {
            live.clone()
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.authority._mutation:_import`
fn import(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        let owner = locals.take("owner");
        let memberships = locals.take("memberships");
        let import_max_sessions = world
            .look_up("persistence.sqlite.conversation._store.core:_IMPORT_MAX_SESSIONS")
            .await?;
        let attach_import_parents = world
            .look_up("persistence.sqlite.housekeeping._portability:_attach_import_parents")
            .await?;
        let import_session_row = world
            .look_up("persistence.sqlite.housekeeping._portability:_import_session_row")
            .await?;
        let validate_import_payload = world
            .look_up("persistence.sqlite.housekeeping._portability:_validate_import_payload")
            .await?;
        let rows = item(world, &payload, &text("sessions")).await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([rows.clone()])).await?,
            &import_max_sessions,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._mutation:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &validate_import_payload,
                    "__call__",
                    Args::new([rows.clone()]),
                )
                .await?,
        )
        .await?;
        let normalized = part_1;
        let errors = part_2;
        if world.is_true(&errors).await?
            || !world.is_true(&normalized).await?
            || (!equal(
                world,
                &session_id,
                &item(
                    world,
                    &item(
                        world,
                        &item(world, &normalized, &Val::Int(0)).await?,
                        &text("session"),
                    )
                    .await?,
                    &text("id"),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._mutation:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let [part_3, part_4, part_5] = unpack(
            world,
            &Val::tuple([list(vec![]), list(vec![]), list(vec![])]),
        )
        .await?;
        let imported = part_3;
        let skipped = part_4;
        let mut parents = part_5;
        let mut each_6 = Each::of(world, &normalized).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let item_ = thing_7;
            let raw = item(world, &item_, &text("session")).await?;
            let sid = item(world, &raw, &text("id")).await?;
            let retired_prefix = world
                .look_up("persistence.sqlite.conversation._store.retirement:RETIRED_PREFIX")
                .await?;
            if world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([
                                        text("SELECT 1 FROM state_meta WHERE key=?"),
                                        Val::tuple([
                                            op(world, Op::Add, &retired_prefix, &sid).await?
                                        ]),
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
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.authority._mutation:AuthorityRefusal",
                        Args::new([text("admission_conflict")])
                            .with("field", text("sessions"))
                            .with("detail", {
                                let mut shown_8 = String::new();
                                shown_8.push_str("session ");
                                shown_8 += &shown(world, &sid, ' ', "").await?;
                                shown_8.push_str(
                                    " was deleted here; a deleted session is not restored",
                                );
                                Val::from(shown_8)
                            }),
                    )
                    .await?,
                )
                .await);
            }
            if world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([
                                        text("SELECT 1 FROM sessions WHERE id=?"),
                                        Val::tuple([sid.clone()]),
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
                world
                    .call(&skipped, "append", Args::new([sid.clone()]))
                    .await?;
                continue;
            }
            world
                .call(
                    &import_session_row,
                    "__call__",
                    Args::new([
                        holder.clone(),
                        conn.clone(),
                        raw.clone(),
                        item(world, &item_, &text("messages")).await?,
                        sid.clone(),
                    ])
                    .with(
                        "project_id",
                        world
                            .call(&memberships, "get", Args::new([sid.clone()]))
                            .await?,
                    ),
                )
                .await?;
            if world
                .is_true(
                    &world
                        .call(&raw, "get", Args::new([text("parent_session_id")]))
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &parents,
                        "append",
                        Args::new([Val::tuple([
                            sid.clone(),
                            item(world, &raw, &text("parent_session_id")).await?,
                        ])]),
                    )
                    .await?;
            }
            world
                .call(&imported, "append", Args::new([sid.clone()]))
                .await?;
        }
        let history_binding = world
            .look_up("persistence.sqlite.authority._binding_history:history_binding")
            .await?;
        let fresh = call(world, "builtins:set", Args::new([imported.clone()])).await?;
        let foreign = list({
            let mut all_9 = Vec::new();
            let mut each_10 = Each::of(world, &parents).await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let [part_12, part_13] = unpack(world, &thing_11).await?;
                let sid_2 = part_12;
                let parent = part_13;
                if !((!contains(world, &fresh, &parent).await?)
                    && ((world
                        .call(
                            &history_binding,
                            "__call__",
                            Args::new([conn.clone(), parent.clone()]),
                        )
                        .await?
                        .is_none())
                        || !(world
                            .is_true(
                                &call(
                                    world,
                                    "persistence.sqlite.authority._mutation:bindings_agree",
                                    Args::new([
                                        world
                                            .call(
                                                &history_binding,
                                                "__call__",
                                                Args::new([conn.clone(), parent.clone()]),
                                            )
                                            .await?,
                                        world
                                            .call(
                                                &history_binding,
                                                "__call__",
                                                Args::new([conn.clone(), sid_2.clone()]),
                                            )
                                            .await?,
                                        owner.clone(),
                                    ]),
                                )
                                .await?,
                            )
                            .await?)))
                {
                    continue;
                }
                all_9.push(Val::tuple([sid_2.clone(), parent.clone()]));
            }
            all_9
        });
        parents = list({
            let mut all_14 = Vec::new();
            let mut each_15 = Each::of(world, &parents).await?;
            while let Some(thing_16) = each_15.next(world).await? {
                let link = thing_16;
                if !(!contains(world, &foreign, &link).await?) {
                    continue;
                }
                all_14.push(link.clone());
            }
            all_14
        });
        let detached = op(
            world,
            Op::Add,
            &world
                .call(
                    &attach_import_parents,
                    "__call__",
                    Args::new([conn.clone(), parents.clone()]),
                )
                .await?,
            &call(world, "builtins:len", Args::new([foreign.clone()])).await?,
        )
        .await?;
        Ok(Val::tuple([
            call(world, "builtins:set", Args::new([imported.clone()])).await?,
            {
                let new_17 = NewDict::default();
                new_17.put(text("ok"), Val::Bool(true));
                new_17.put(
                    text("imported"),
                    call(world, "builtins:len", Args::new([imported.clone()])).await?,
                );
                new_17.put(
                    text("skipped"),
                    call(world, "builtins:len", Args::new([skipped.clone()])).await?,
                );
                new_17.put(text("imported_ids"), imported.clone());
                new_17.put(text("skipped_ids"), skipped.clone());
                new_17.put(text("detached"), detached.clone());
                new_17.put(text("errors"), list(vec![]));
                new_17.done()
            },
        ]))
    })
}

/// `persistence.sqlite.authority._mutation:_mark_voice_chat`
fn mark_voice_chat(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let changed = world.get(&world.call(&conn, "execute", Args::new([text("UPDATE sessions SET model_config = json_set(CASE WHEN json_valid(model_config) THEN model_config ELSE '{}' END, '$._voice_chat', json('true')) WHERE id = ?"), Val::tuple([session_id.clone()])])).await?, "rowcount").await?;
        Ok(if world.is_true(&changed).await? {
            list(vec![session_id.clone()])
        } else {
            list(vec![])
        })
    })
}

/// `persistence.sqlite.authority._mutation:_title_voice_chat`
fn title_voice_chat(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let title = locals.take("title");
        let set_session_title_in_transaction = world
            .look_up(
                "persistence.sqlite.conversation._store.titles:_set_session_title_in_transaction",
            )
            .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &set_session_title_in_transaction,
                        "__call__",
                        Args::new([
                            holder.clone(),
                            conn.clone(),
                            session_id.clone(),
                            title.clone(),
                        ])
                        .with(
                            "source",
                            world
                                .look_up(
                                    "persistence.sqlite.authority._mutation:TITLE_SOURCE_DERIVED",
                                )
                                .await?,
                        ),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
return Ok(Flow::Return(world.call(&set_session_title_in_transaction, "__call__", Args::new([holder.clone(), conn.clone(), session_id.clone(), call(world, "persistence.sqlite.authority._mutation:next_title_in_lineage", Args::new([conn.clone(), title.clone()])).await?]).with("source", world.look_up("persistence.sqlite.authority._mutation:TITLE_SOURCE_DERIVED").await?)).await?));
}).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.authority._mutation:authorize_write",
        authorize_write
    ),
    code!(
        "persistence.sqlite.authority._mutation:mutate_runtime_session",
        mutate_runtime_session
    ),
    code!(
        "persistence.sqlite.authority._mutation:mutate_runtime_session.<locals>.write",
        mutate_runtime_session_write
    ),
    code!(
        "persistence.sqlite.authority._mutation:apply_action",
        apply_action
    ),
    code!("persistence.sqlite.authority._mutation:_delete", delete),
    code!("persistence.sqlite.authority._mutation:_rewind", rewind),
    code!(
        "persistence.sqlite.authority._mutation:_summarized_by_compaction",
        summarized_by_compaction
    ),
    code!(
        "persistence.sqlite.authority._mutation:_carrier_live_view",
        carrier_live_view
    ),
    code!("persistence.sqlite.authority._mutation:_import", import),
    code!(
        "persistence.sqlite.authority._mutation:_mark_voice_chat",
        mark_voice_chat
    ),
    code!(
        "persistence.sqlite.authority._mutation:_title_voice_chat",
        title_voice_chat
    ),
];
