//! `persistence.sqlite.workers._compression` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.workers._compression:_fields`
fn fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let required = locals.take("required");
        let optional = locals.take("optional");
        if !(world
            .is_instance(&payload, &world.name("builtins:dict")?)
            .await?)
            || world
                .is_true(
                    &op(
                        world,
                        Op::Sub,
                        &op(
                            world,
                            Op::Sub,
                            &call(world, "builtins:set", Args::new([payload.clone()])).await?,
                            &call(world, "builtins:set", Args::new([required.clone()])).await?,
                        )
                        .await?,
                        &call(world, "builtins:set", Args::new([optional.clone()])).await?,
                    )
                    .await?,
                )
                .await?
            || world
                .is_true(
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:set", Args::new([required.clone()])).await?,
                        &call(world, "builtins:set", Args::new([payload.clone()])).await?,
                    )
                    .await?,
                )
                .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._compression:_number`
fn number(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if (!contains(
            world,
            &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
            &call(world, "builtins:type", Args::new([value.clone()])).await?,
        )
        .await?)
            || !(world
                .is_true(&call(world, "math:isfinite", Args::new([value.clone()])).await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        Ok(value.clone())
    })
}

/// `persistence.sqlite.workers._compression:worker_compression_lock`
fn worker_compression_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let payload = locals.take("payload");
        let action = locals.take("action");
        if equal(world, &action, &text("holder")).await? {
            call(
                world,
                "persistence.sqlite.workers._compression:_fields",
                Args::new([payload.clone(), Val::tuple([])]),
            )
            .await?;
            let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT holder FROM compression_locks WHERE session_id=? AND expires_at>?"), Val::tuple([sid.clone(), call(world, "time:time", Args::default()).await?])])).await?, "fetchone", Args::default()).await?;
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(
                    text("value"),
                    if world.is_true(&row).await? {
                        item(world, &row, &Val::Int(0)).await?
                    } else {
                        Val::None
                    },
                );
                new_1.done()
            });
        }
        call(
            world,
            "persistence.sqlite.workers._compression:_fields",
            Args::new([
                payload.clone(),
                Val::tuple([text("holder")]),
                Val::tuple([text("ttl_seconds")]),
            ]),
        )
        .await?;
        let lease_holder = call(
            world,
            "persistence.sqlite.workers._compression:_text",
            Args::new([item(world, &payload, &text("holder")).await?]),
        )
        .await?;
        let now = Shared::of(call(world, "time:time", Args::default()).await?);
        let ttl = call(
            world,
            "persistence.sqlite.workers._compression:_number",
            Args::new([world
                .call(
                    &payload,
                    "get",
                    Args::new([text("ttl_seconds"), Val::Float(300.0)]),
                )
                .await?]),
        )
        .await?;
        if !('compare: {
            let side_4 = Val::Float(0.1);
            let side_2 = ttl.clone();
            if !(ordered(world, &side_4, &side_2, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_3 = Val::Int(3600);
            if !(ordered(world, &side_2, &side_3, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }) {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let mut value = Val::None;
        if equal(world, &action, &text("acquire")).await? {
            let claim_lease_row = world
                .look_up("persistence.sqlite.authority.coordination:_claim_lease_row")
                .await?;
            let holder_process_is_dead = Shared::of(
                world
                    .look_up("process_identity:holder_process_is_dead")
                    .await?,
            );
            value = item(world, &world.call(&claim_lease_row, "__call__", Args::new([conn.clone(), text("compression_locks"), text("session_id"), sid.clone(), lease_holder.clone(), now.get(), op(world, Op::Add, &now.get(), &ttl).await?, world.closure("persistence.sqlite.workers._compression:worker_compression_lock.<locals>.<lambda>", &[], worker_compression_lock_lambda, vec![Param { name: "h", kind: "", default: None }, Param { name: "e", kind: "", default: None }], &[("holder_process_is_dead", &holder_process_is_dead), ("now", &now)])])).await?, &Val::Int(0)).await?;
        } else {
            value = Val::Bool(ordered(world, &world.get(&world.call(&conn, "execute", Args::new([text("UPDATE compression_locks SET expires_at=? WHERE session_id=? AND holder=?"), Val::tuple([op(world, Op::Add, &now.get(), &ttl).await?, sid.clone(), lease_holder.clone()])])).await?, "rowcount").await?, &Val::Int(0), std::cmp::Ordering::is_gt).await?);
        }
        Ok({
            let new_5 = NewDict::default();
            new_5.put(text("value"), value.clone());
            new_5.done()
        })
    })
}

/// `persistence.sqlite.workers._compression:worker_compression_lock.<locals>.<lambda>`
fn worker_compression_lock_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let h = locals.take("h");
        let e = locals.take("e");
        let holder_process_is_dead = locals.shared("holder_process_is_dead");
        let now = locals.shared("now");
        Ok({
            let first_1 =
                Val::Bool(ordered(world, &e, &now.get(), std::cmp::Ordering::is_lt).await?);
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &holder_process_is_dead.get(),
                        "__call__",
                        Args::new([h.clone()]),
                    )
                    .await?
            }
        })
    })
}

/// `persistence.sqlite.workers._compression:worker_cooldown_record`
fn worker_cooldown_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let payload = locals.take("payload");
        call(
            world,
            "persistence.sqlite.workers._compression:_fields",
            Args::new([
                payload.clone(),
                Val::tuple([text("cooldown_until"), text("error")]),
            ]),
        )
        .await?;
        let deadline = call(
            world,
            "persistence.sqlite.workers._compression:_number",
            Args::new([item(world, &payload, &text("cooldown_until")).await?]),
        )
        .await?;
        let error = item(world, &payload, &text("error")).await?;
        if !error.is_none()
            && !(world
                .is_instance(&error, &world.name("builtins:str")?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        world.call(&conn, "execute", Args::new([text("UPDATE sessions SET compression_failure_cooldown_until = CASE WHEN compression_failure_cooldown_until IS NOT NULL AND compression_failure_cooldown_until > ? THEN compression_failure_cooldown_until ELSE ? END, compression_failure_error=? WHERE id=?"), Val::tuple([deadline.clone(), deadline.clone(), error.clone(), sid.clone()])])).await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("value"), Val::None);
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._compression:worker_cooldown_restore`
fn worker_cooldown_restore(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let payload = locals.take("payload");
        call(
            world,
            "persistence.sqlite.workers._compression:_fields",
            Args::new([payload.clone(), Val::tuple([text("snapshot")])]),
        )
        .await?;
        let snapshot = item(world, &payload, &text("snapshot")).await?;
        call(
            world,
            "persistence.sqlite.workers._compression:_fields",
            Args::new([
                snapshot.clone(),
                Val::tuple([
                    text("session_exists"),
                    text("cooldown_until"),
                    text("error"),
                ]),
            ]),
        )
        .await?;
        if !is_same(
            &call(
                world,
                "builtins:type",
                Args::new([item(world, &snapshot, &text("session_exists")).await?]),
            )
            .await?,
            &world.name("builtins:bool")?,
        ) {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_true(&item(world, &snapshot, &text("session_exists")).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:CooldownRestoreRefused",
                    Args::new([
                        sid.clone(),
                        text("cannot restore absent compression cooldown row: session now exists"),
                    ]),
                )
                .await?,
            )
            .await);
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                item(world, &snapshot, &text("cooldown_until")).await?,
                item(world, &snapshot, &text("error")).await?,
            ]),
        )
        .await?;
        let deadline = part_1;
        let error = part_2;
        if !deadline.is_none() {
            call(
                world,
                "persistence.sqlite.workers._compression:_number",
                Args::new([deadline.clone()]),
            )
            .await?;
        }
        if !error.is_none()
            && !(world
                .is_instance(&error, &world.name("builtins:str")?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        world.call(&conn, "execute", Args::new([text("UPDATE sessions SET compression_failure_cooldown_until=?, compression_failure_error=? WHERE id=?"), Val::tuple([deadline.clone(), error.clone(), sid.clone()])])).await?;
        let actual = world.call(&world.call(&conn, "execute", Args::new([text("SELECT compression_failure_cooldown_until,compression_failure_error FROM sessions WHERE id=?"), Val::tuple([sid.clone()])])).await?, "fetchone", Args::default()).await?;
        if actual.is_none()
            || (!equal(
                world,
                &call(world, "builtins:tuple", Args::new([actual.clone()])).await?,
                &Val::tuple([deadline.clone(), error.clone()]),
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:CooldownRestoreRefused",
                    Args::new([
                        sid.clone(),
                        text("compression cooldown rollback verification failed"),
                    ]),
                )
                .await?,
            )
            .await);
        }
        Ok({
            let new_3 = NewDict::default();
            new_3.put(text("value"), Val::None);
            new_3.done()
        })
    })
}

/// `persistence.sqlite.workers._compression:worker_cooldown_clear`
fn worker_cooldown_clear(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let payload = locals.take("payload");
        call(
            world,
            "persistence.sqlite.workers._compression:_fields",
            Args::new([payload.clone(), Val::tuple([])]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.workers._compression:worker_cooldown_restore",
            Args::new([holder.clone(), conn.clone(), sid.clone(), {
                let new_1 = NewDict::default();
                new_1.put(text("snapshot"), {
                    let new_2 = NewDict::default();
                    new_2.put(text("session_exists"), Val::Bool(true));
                    new_2.put(text("cooldown_until"), Val::None);
                    new_2.put(text("error"), Val::None);
                    new_2.done()
                });
                new_1.done()
            }]),
        )
        .await
    })
}

/// `persistence.sqlite.workers._compression:worker_compression_counter`
fn worker_compression_counter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let payload = locals.take("payload");
        let column = locals.take("column");
        call(
            world,
            "persistence.sqlite.workers._compression:_fields",
            Args::new([payload.clone(), Val::tuple([text("value")])]),
        )
        .await?;
        let value = item(world, &payload, &text("value")).await?;
        if !value.is_none() {
            call(
                world,
                "persistence.sqlite.workers._compression:_number",
                Args::new([value.clone()]),
            )
            .await?;
        }
        if (!equal(world, &column, &text("compression_recovery_deadline")).await?)
            && ((!is_same(
                &call(world, "builtins:type", Args::new([value.clone()])).await?,
                &world.name("builtins:int")?,
            )) || (ordered(world, &value, &Val::Int(0), std::cmp::Ordering::is_lt).await?))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("UPDATE sessions SET ");
                        shown_1 += &shown(world, &column, ' ', "").await?;
                        shown_1.push_str("=? WHERE id=?");
                        Val::from(shown_1)
                    },
                    Val::tuple([value.clone(), sid.clone()]),
                ]),
            )
            .await?;
        Ok({
            let new_2 = NewDict::default();
            new_2.put(text("value"), Val::None);
            new_2.done()
        })
    })
}

/// `persistence.sqlite.workers._compression:_ReceiptView.__init__`
fn receipt_view_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let conn = locals.take("conn");
        world.set(&this, "conn", conn.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._compression:_ReceiptView._read_ctx`
fn receipt_view_read_ctx(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "persistence.sqlite.workers._compression:nullcontext",
            Args::new([world.get(&this, "conn").await?]),
        )
        .await
    })
}

/// `persistence.sqlite.workers._compression:_ReceiptView._read_one`
fn receipt_view_read_one(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let sql = locals.take("sql");
        let params = locals.take("params");
        world
            .call(
                &world
                    .call(
                        &world.get(&this, "conn").await?,
                        "execute",
                        Args::new([sql.clone(), params.clone()]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await
    })
}

/// `persistence.sqlite.workers._compression:_ReceiptView._read_all`
fn receipt_view_read_all(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let sql = locals.take("sql");
        let params = locals.take("params");
        world
            .call(
                &world
                    .call(
                        &world.get(&this, "conn").await?,
                        "execute",
                        Args::new([sql.clone(), params.clone()]),
                    )
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await
    })
}

/// `persistence.sqlite.workers._compression:_ReceiptView.flush_token_counts`
fn receipt_view_flush_token_counts(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(true)) })
}

/// `persistence.sqlite.workers._compression:_ReceiptView.flush_for_read`
fn receipt_view_flush_for_read(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(true)) })
}

/// `persistence.sqlite.workers._compression:_view_session`
fn view_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        item(
            world,
            &call(
                world,
                "persistence.sqlite.workers._compression:worker_context",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    sid.clone(),
                    NewDict::default().done(),
                ]),
            )
            .await?,
            &text("session"),
        )
        .await
    })
}

/// `persistence.sqlite.workers._compression:_authorize`
fn authorize(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let view = locals.take("view");
        let assigned = locals.take("assigned");
        let target = locals.take("target");
        let get_compression_chain = world
            .look_up("persistence.sqlite.conversation._store.compression:get_compression_chain")
            .await?;
        let session_lineage_root_to_tip = world
            .look_up("persistence.sqlite.conversation._store.sessions:_session_lineage_root_to_tip")
            .await?;
        call(
            world,
            "persistence.sqlite.workers._compression:_text",
            Args::new([target.clone()]),
        )
        .await?;
        let mut allowed = world
            .call(
                &session_lineage_root_to_tip,
                "__call__",
                Args::new([view.clone(), assigned.clone()]),
            )
            .await?;
        allowed = change(
            world,
            Op::Add,
            &allowed,
            &world
                .call(
                    &get_compression_chain,
                    "__call__",
                    Args::new([view.clone(), assigned.clone()]),
                )
                .await?,
        )
        .await?;
        if !contains(world, &allowed, &target).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._compression:worker_lineage_context`
fn worker_lineage_context(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let payload = locals.take("payload");
        call(
            world,
            "persistence.sqlite.workers._compression:_fields",
            Args::new([payload.clone(), Val::tuple([text("target")])]),
        )
        .await?;
        let view = call(
            world,
            "persistence.sqlite.workers._compression:_ReceiptView",
            Args::new([conn.clone()]),
        )
        .await?;
        let target = item(world, &payload, &text("target")).await?;
        call(
            world,
            "persistence.sqlite.workers._compression:_authorize",
            Args::new([view.clone(), sid.clone(), target.clone()]),
        )
        .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("session"),
                call(
                    world,
                    "persistence.sqlite.workers._compression:_view_session",
                    Args::new([holder.clone(), conn.clone(), target.clone()]),
                )
                .await?,
            );
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._compression:worker_lineage`
fn worker_lineage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let payload = locals.take("payload");
        call(
            world,
            "persistence.sqlite.workers._compression:_fields",
            Args::new([payload.clone(), Val::tuple([text("target")])]),
        )
        .await?;
        let get_compression_chain = world
            .look_up("persistence.sqlite.conversation._store.compression:get_compression_chain")
            .await?;
        let get_compression_lineage = world
            .look_up("persistence.sqlite.conversation._store.compression:get_compression_lineage")
            .await?;
        let get_compression_tip = world
            .look_up("persistence.sqlite.conversation._store.compression:get_compression_tip")
            .await?;
        let get_tool_rotation_root = world
            .look_up("persistence.sqlite.conversation._store.compression:get_tool_rotation_root")
            .await?;
        let get_conversation_root = world
            .look_up("persistence.sqlite.conversation._store.messages:get_conversation_root")
            .await?;
        let resolve_resume_session_id = world
            .look_up("persistence.sqlite.conversation._store.messages:resolve_resume_session_id")
            .await?;
        let session_lineage_root_to_tip = world
            .look_up("persistence.sqlite.conversation._store.sessions:_session_lineage_root_to_tip")
            .await?;
        let declared_scope_identity = world
            .look_up("persistence.sqlite.conversation._store.sessions:declared_scope_identity")
            .await?;
        let view = call(
            world,
            "persistence.sqlite.workers._compression:_ReceiptView",
            Args::new([conn.clone()]),
        )
        .await?;
        let target = item(world, &payload, &text("target")).await?;
        call(
            world,
            "persistence.sqlite.workers._compression:_authorize",
            Args::new([view.clone(), sid.clone(), target.clone()]),
        )
        .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("readable_ids"),
                op(
                    world,
                    Op::Add,
                    &world
                        .call(
                            &session_lineage_root_to_tip,
                            "__call__",
                            Args::new([view.clone(), sid.clone()]),
                        )
                        .await?,
                    &world
                        .call(
                            &get_compression_chain,
                            "__call__",
                            Args::new([view.clone(), sid.clone()]),
                        )
                        .await?,
                )
                .await?,
            );
            new_1.put(
                text("lineage"),
                world
                    .call(
                        &get_compression_lineage,
                        "__call__",
                        Args::new([view.clone(), target.clone()]),
                    )
                    .await?,
            );
            new_1.put(
                text("root"),
                world
                    .call(
                        &get_conversation_root,
                        "__call__",
                        Args::new([view.clone(), target.clone()]),
                    )
                    .await?,
            );
            new_1.put(
                text("tip"),
                world
                    .call(
                        &get_compression_tip,
                        "__call__",
                        Args::new([view.clone(), target.clone()]),
                    )
                    .await?,
            );
            new_1.put(
                text("resume"),
                world
                    .call(
                        &resolve_resume_session_id,
                        "__call__",
                        Args::new([view.clone(), target.clone()]),
                    )
                    .await?,
            );
            new_1.put(
                text("identity"),
                world
                    .call(
                        &declared_scope_identity,
                        "__call__",
                        Args::new([view.clone(), target.clone()]),
                    )
                    .await?,
            );
            new_1.put(
                text("tool_root"),
                world
                    .call(
                        &get_tool_rotation_root,
                        "__call__",
                        Args::new([view.clone(), target.clone()]),
                    )
                    .await?,
            );
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._compression:worker_boundary`
fn worker_boundary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let payload = locals.take("payload");
        call(
            world,
            "persistence.sqlite.workers._compression:_fields",
            Args::new([
                payload.clone(),
                Val::tuple([text("session_key"), text("source")]),
            ]),
        )
        .await?;
        let latest_conversation_boundary = world
            .look_up("persistence.sqlite.conversation._store.messages:latest_conversation_boundary")
            .await?;
        let view = call(
            world,
            "persistence.sqlite.workers._compression:_ReceiptView",
            Args::new([conn.clone()]),
        )
        .await?;
        let row = call(
            world,
            "persistence.sqlite.workers._compression:_view_session",
            Args::new([holder.clone(), conn.clone(), sid.clone()]),
        )
        .await?;
        if !equal(
            world,
            &Val::tuple([
                item(world, &row, &text("session_key")).await?,
                item(world, &row, &text("source")).await?,
            ]),
            &Val::tuple([
                item(world, &payload, &text("session_key")).await?,
                item(world, &payload, &text("source")).await?,
            ]),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("value"),
                world
                    .call(
                        &latest_conversation_boundary,
                        "__call__",
                        Args::new([
                            view.clone(),
                            item(world, &payload, &text("session_key")).await?,
                            item(world, &payload, &text("source")).await?,
                        ]),
                    )
                    .await?,
            );
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._compression:worker_history`
fn worker_history(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let payload = locals.take("payload");
        call(
            world,
            "persistence.sqlite.workers._compression:_fields",
            Args::new([
                payload.clone(),
                Val::tuple([
                    text("target"),
                    text("include_ancestors"),
                    text("include_inactive"),
                    text("repair_alternation"),
                    text("include_row_ids"),
                    text("include_compacted"),
                ]),
            ]),
        )
        .await?;
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &world.call(&payload, "items", Args::default()).await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let k = part_5;
                let v = part_6;
                if !(!equal(world, &k, &text("target")).await?) {
                    continue;
                }
                if !is_same(
                    &call(world, "builtins:type", Args::new([v.clone()])).await?,
                    &world.name("builtins:bool")?,
                ) {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let conversation_row_columns = world
            .look_up("persistence.sqlite.conversation._store.core:_CONVERSATION_ROW_COLUMNS")
            .await?;
        let active_clause = world
            .look_up("persistence.sqlite.conversation._store.messages:_active_clause")
            .await?;
        let dedupe_display_generations = world
            .look_up("persistence.sqlite.conversation._store.messages:_dedupe_display_generations")
            .await?;
        let resume_lineage_ids = world
            .look_up("persistence.sqlite.conversation._store.messages:_resume_lineage_ids")
            .await?;
        let rows_to_conversation = world
            .look_up("persistence.sqlite.conversation._store.messages:_rows_to_conversation")
            .await?;
        let with_removed_identities = world
            .look_up("persistence.sqlite.conversation._store.messages:_with_removed_identities")
            .await?;
        let lineage_rows_sql = world
            .look_up("persistence.sqlite.conversation._store.messages_sql:_lineage_rows_sql")
            .await?;
        let view = call(
            world,
            "persistence.sqlite.workers._compression:_ReceiptView",
            Args::new([conn.clone()]),
        )
        .await?;
        let target = item(world, &payload, &text("target")).await?;
        call(
            world,
            "persistence.sqlite.workers._compression:_authorize",
            Args::new([view.clone(), sid.clone(), target.clone()]),
        )
        .await?;
        let ids = if world
            .is_true(&item(world, &payload, &text("include_ancestors")).await?)
            .await?
        {
            world
                .call(
                    &resume_lineage_ids,
                    "__call__",
                    Args::new([view.clone(), target.clone()]),
                )
                .await?
        } else {
            list(vec![target.clone()])
        };
        let active = world
            .call(
                &active_clause,
                "__call__",
                Args::new([
                    item(world, &payload, &text("include_inactive")).await?,
                    item(world, &payload, &text("include_compacted")).await?,
                ]),
            )
            .await?;
        let display = {
            let first_7 = item(world, &payload, &text("include_compacted")).await?;
            if world.is_true(&first_7).await? {
                Val::Bool(
                    !(world
                        .is_true(&item(world, &payload, &text("include_inactive")).await?)
                        .await?),
                )
            } else {
                first_7
            }
        };
        let mut rows = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            world
                                .call(
                                    &lineage_rows_sql,
                                    "__call__",
                                    Args::new([
                                        {
                                            let mut shown_8 = String::new();
                                            shown_8 += &shown(
                                                world,
                                                &if world.is_true(&display).await? {
                                                    text("session_id, compacted, display_order, ")
                                                } else {
                                                    text("")
                                                },
                                                ' ',
                                                "",
                                            )
                                            .await?;
                                            shown_8 +=
                                                &shown(world, &conversation_row_columns, ' ', "")
                                                    .await?;
                                            Val::from(shown_8)
                                        },
                                        ids.clone(),
                                        active.clone(),
                                    ]),
                                )
                                .await?,
                            ids.clone(),
                        ]),
                    )
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await?;
        if world.is_true(&display).await? {
            rows = world
                .call(
                    &with_removed_identities,
                    "__call__",
                    Args::new([view.clone(), rows.clone(), ids.clone()]),
                )
                .await?;
        }
        if world
            .is_true(&item(world, &payload, &text("include_compacted")).await?)
            .await?
        {
            rows = world
                .call(
                    &dedupe_display_generations,
                    "__call__",
                    Args::new([holder.clone(), rows.clone()]).with("drop_removed", display.clone()),
                )
                .await?;
        }
        Ok({
            let new_9 = NewDict::default();
            new_9.put(
                text("messages"),
                world
                    .call(
                        &rows_to_conversation,
                        "__call__",
                        Args::new([holder.clone(), rows.clone()])
                            .with("session_id", target.clone())
                            .with(
                                "include_ancestors",
                                item(world, &payload, &text("include_ancestors")).await?,
                            )
                            .with(
                                "repair_alternation",
                                item(world, &payload, &text("repair_alternation")).await?,
                            )
                            .with(
                                "include_row_ids",
                                item(world, &payload, &text("include_row_ids")).await?,
                            ),
                    )
                    .await?,
            );
            new_9.done()
        })
    })
}

/// `persistence.sqlite.workers._compression:archive_on_connection`
fn archive_on_connection(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let compacted_messages = locals.take("compacted_messages");
        let model_config_patch = locals.take("model_config_patch");
        let watermark = locals.take("watermark");
        let lock_holder = locals.take("lock_holder");
        let tail_count = locals.take("tail_count");
        let carried_messages = locals.take("carried_messages");
        let covered_ids = locals.take("covered_ids");
        let unresolved_held = locals.take("unresolved_held");
        let held_for_cas = locals.take("held_for_cas");
        let archive_and_compact_on_conn = world
            .look_up("persistence.sqlite.conversation._store.messages:_archive_and_compact_on_conn")
            .await?;
        world
            .call(
                &archive_and_compact_on_conn,
                "__call__",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    compacted_messages.clone(),
                ])
                .with("model_config_patch", model_config_patch.clone())
                .with("watermark", watermark.clone())
                .with("lock_holder", lock_holder.clone())
                .with("tail_count", tail_count.clone())
                .with("carried_messages", carried_messages.clone())
                .with("covered_ids", covered_ids.clone())
                .with("unresolved_held", unresolved_held.clone())
                .with("held_for_cas", held_for_cas.clone()),
            )
            .await
    })
}

/// `persistence.sqlite.workers._compression:publish_on_connection`
fn publish_on_connection(mut locals: Locals) -> BoxFuture<'static, Result> {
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
        let publish_compression_child_on_conn = world.look_up("persistence.sqlite.conversation._store.compression:_publish_compression_child_on_conn").await?;
        world
            .call(
                &publish_compression_child_on_conn,
                "__call__",
                Args::new([holder.clone(), conn.clone()])
                    .with("parent_session_id", parent_session_id.clone())
                    .with("child_session_id", child_session_id.clone())
                    .with("source", source.clone())
                    .with("messages", messages.clone())
                    .with("model", model.clone())
                    .with("model_config", model_config.clone())
                    .with("system_prompt", system_prompt.clone())
                    .with("cwd", cwd.clone())
                    .with("profile_name", profile_name.clone())
                    .with("compression_lock_holder", compression_lock_holder.clone())
                    .with(
                        "require_compression_lease",
                        require_compression_lease.clone(),
                    )
                    .with("require_lease_refresh", require_lease_refresh.clone())
                    .with("lease_ttl_seconds", lease_ttl_seconds.clone())
                    .with("watermark", watermark.clone())
                    .with("watermark_ceiling", watermark_ceiling.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._compression:worker_watermark`
fn worker_watermark(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let payload = locals.take("payload");
        call(
            world,
            "persistence.sqlite.workers._compression:_fields",
            Args::new([payload.clone(), Val::tuple([])]),
        )
        .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("value"), item(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT COALESCE(MAX(id),0) FROM messages WHERE session_id=? AND active=1"), Val::tuple([sid.clone()])])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?);
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._compression:_handoff_messages`
fn handoff_messages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let messages = locals.take("messages");
        if !(world
            .is_instance(&messages, &world.name("builtins:list")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let mut each_1 = Each::of(world, &messages).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let msg = thing_2;
            if !(world.is_instance(&msg, &world.name("builtins:dict")?).await?) || world.is_true(&op(world, Op::Sub, &call(world, "builtins:set", Args::new([msg.clone()])).await?, &world.look_up("persistence.sqlite.workers._compression:HANDOFF_MESSAGE_FIELDS").await?).await?).await? || (!contains(world, &Val::tuple([text("user"), text("assistant"), text("system"), text("tool")]), &world.call(&msg, "get", Args::new([text("role")])).await?).await?) {
return Err(raised(world, &call(world, "persistence.sqlite.workers._compression:AuthorityRefusal", Args::new([text("invalid_params")])).await?).await);
}
            if (contains(world, &msg, &text("_row_id")).await?) && !(world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM messages WHERE session_id=? AND id=?"), Val::tuple([sid.clone(), item(world, &msg, &text("_row_id")).await?])])).await?, "fetchone", Args::default()).await?).await?) {
return Err(raised(world, &call(world, "persistence.sqlite.workers._compression:AuthorityRefusal", Args::new([text("permission_denied")])).await?).await);
}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._compression:_watermarks`
fn watermarks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let mut each_1 = Each::of(
            world,
            &Val::tuple([text("watermark"), text("watermark_ceiling")]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let field = thing_2;
            let value = world
                .call(&payload, "get", Args::new([field.clone()]))
                .await?;
            if !value.is_none()
                && ((!is_same(
                    &call(world, "builtins:type", Args::new([value.clone()])).await?,
                    &world.name("builtins:int")?,
                )) || (ordered(world, &value, &Val::Int(0), std::cmp::Ordering::is_lt).await?))
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._compression:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._compression:worker_archive`
fn worker_archive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let payload = locals.take("payload");
        call(
            world,
            "persistence.sqlite.workers._compression:_fields",
            Args::new([
                payload.clone(),
                Val::tuple([
                    text("messages"),
                    text("model_config_patch"),
                    text("watermark"),
                    text("lock_holder"),
                    text("tail_count"),
                ]),
            ])
            .with(
                "optional",
                Val::tuple([
                    text("carried_messages"),
                    text("covered_ids"),
                    text("unresolved_held"),
                    text("held_for_cas"),
                ]),
            ),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.workers._compression:_handoff_messages",
            Args::new([
                conn.clone(),
                sid.clone(),
                item(world, &payload, &text("messages")).await?,
            ]),
        )
        .await?;
        let carried = {
            let first_1 = world
                .call(&payload, "get", Args::new([text("carried_messages")]))
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                list(vec![])
            }
        };
        if !(world
            .is_instance(&carried, &world.name("builtins:list")?)
            .await?)
            || {
                let mut found_2 = false;
                let mut each_4 = Each::of(world, &carried).await?;
                'search_3: while let Some(thing_5) = each_4.next(world).await? {
                    let m = thing_5;
                    if !(world.is_instance(&m, &world.name("builtins:dict")?).await?) {
                        found_2 = true;
                        break 'search_3;
                    }
                }
                found_2
            }
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let covered = world
            .call(&payload, "get", Args::new([text("covered_ids")]))
            .await?;
        if !covered.is_none()
            && (!(world
                .is_instance(&covered, &world.name("builtins:list")?)
                .await?)
                || {
                    let mut found_6 = false;
                    let mut each_8 = Each::of(world, &covered).await?;
                    'search_7: while let Some(thing_9) = each_8.next(world).await? {
                        let i = thing_9;
                        if (!is_same(
                            &call(world, "builtins:type", Args::new([i.clone()])).await?,
                            &world.name("builtins:int")?,
                        )) || (ordered(world, &i, &Val::Int(0), std::cmp::Ordering::is_le)
                            .await?)
                        {
                            found_6 = true;
                            break 'search_7;
                        }
                    }
                    found_6
                })
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let unresolved = world
            .call(&payload, "get", Args::new([text("unresolved_held")]))
            .await?;
        if !unresolved.is_none()
            && (!(world
                .is_instance(&unresolved, &world.name("builtins:list")?)
                .await?)
                || {
                    let mut found_10 = false;
                    let mut each_12 = Each::of(world, &unresolved).await?;
                    'search_11: while let Some(thing_13) = each_12.next(world).await? {
                        let m = thing_13;
                        if !(world.is_instance(&m, &world.name("builtins:dict")?).await?) {
                            found_10 = true;
                            break 'search_11;
                        }
                    }
                    found_10
                })
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let cas = world
            .call(&payload, "get", Args::new([text("held_for_cas")]))
            .await?;
        if !cas.is_none()
            && (!(world
                .is_instance(&cas, &world.name("builtins:list")?)
                .await?)
                || {
                    let mut found_14 = false;
                    let mut each_16 = Each::of(world, &cas).await?;
                    'search_15: while let Some(thing_17) = each_16.next(world).await? {
                        let m = thing_17;
                        if !(world.is_instance(&m, &world.name("builtins:dict")?).await?) {
                            found_14 = true;
                            break 'search_15;
                        }
                    }
                    found_14
                })
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite.workers._compression:_watermarks",
            Args::new([payload.clone()]),
        )
        .await?;
        if !item(world, &payload, &text("lock_holder")).await?.is_none() {
            call(
                world,
                "persistence.sqlite.workers._compression:_text",
                Args::new([item(world, &payload, &text("lock_holder")).await?]),
            )
            .await?;
        }
        let patch = item(world, &payload, &text("model_config_patch")).await?;
        if !patch.is_none()
            && (!(world
                .is_instance(&patch, &world.name("builtins:dict")?)
                .await?)
                || world
                    .is_true(
                        &op(
                            world,
                            Op::Sub,
                            &call(world, "builtins:set", Args::new([patch.clone()])).await?,
                            &world
                                .look_up("persistence.sqlite.workers._compression:SIDECAR_KEYS")
                                .await?,
                        )
                        .await?,
                    )
                    .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        if (!is_same(
            &call(
                world,
                "builtins:type",
                Args::new([item(world, &payload, &text("tail_count")).await?]),
            )
            .await?,
            &world.name("builtins:int")?,
        )) || (ordered(
            world,
            &item(world, &payload, &text("tail_count")).await?,
            &Val::Int(0),
            std::cmp::Ordering::is_lt,
        )
        .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let value = call(
            world,
            "persistence.sqlite.workers._compression:archive_on_connection",
            Args::new([
                holder.clone(),
                conn.clone(),
                sid.clone(),
                item(world, &payload, &text("messages")).await?,
            ])
            .with("model_config_patch", patch.clone())
            .with(
                "watermark",
                item(world, &payload, &text("watermark")).await?,
            )
            .with(
                "lock_holder",
                item(world, &payload, &text("lock_holder")).await?,
            )
            .with(
                "tail_count",
                item(world, &payload, &text("tail_count")).await?,
            )
            .with("carried_messages", carried.clone())
            .with("covered_ids", covered.clone())
            .with("unresolved_held", unresolved.clone())
            .with("held_for_cas", cas.clone()),
        )
        .await?;
        Ok({
            let new_18 = NewDict::default();
            new_18.put(text("value"), value.clone());
            new_18.put(
                text("annotations"),
                call(
                    world,
                    "persistence.sqlite.workers._compression:row_annotations",
                    Args::new([item(world, &payload, &text("messages")).await?]),
                )
                .await?,
            );
            new_18.done()
        })
    })
}

/// `persistence.sqlite.workers._compression:_migrate_worker_automation`
fn migrate_worker_automation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let parent = locals.take("parent");
        let child = locals.take("child");
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([
                    text("goal"),
                    world
                        .look_up("persistence.sqlite.workers._compression:GoalState")
                        .await?,
                ]),
                Val::tuple([
                    text("heartbeat"),
                    world
                        .look_up("persistence.sqlite.workers._compression:HeartbeatState")
                        .await?,
                ]),
                Val::tuple([
                    text("loop"),
                    world
                        .look_up("persistence.sqlite.workers._compression:LoopState")
                        .await?,
                ]),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let family = part_3;
            let state_type = part_4;
            let [part_7, part_8] = unpack(
                world,
                &Val::tuple([
                    {
                        let mut shown_5 = String::new();
                        shown_5 += &shown(world, &family, ' ', "").await?;
                        shown_5.push_str(":");
                        shown_5 += &shown(world, &parent, ' ', "").await?;
                        Val::from(shown_5)
                    },
                    {
                        let mut shown_6 = String::new();
                        shown_6 += &shown(world, &family, ' ', "").await?;
                        shown_6.push_str(":");
                        shown_6 += &shown(world, &child, ' ', "").await?;
                        Val::from(shown_6)
                    },
                ]),
            )
            .await?;
            let old_key = part_7;
            let new_key = part_8;
            let row = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT value FROM state_meta WHERE key=?"),
                                Val::tuple([old_key.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            if row.is_none() {
                continue;
            }
            let state = world
                .call(
                    &state_type,
                    "from_json",
                    Args::new([item(world, &row, &Val::Int(0)).await?]),
                )
                .await?;
            if equal(world, &world.get(&state, "status").await?, &text("cleared")).await? {
                continue;
            }
            let prior = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT value FROM state_meta WHERE key=?"),
                                Val::tuple([new_key.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            if !prior.is_none()
                && ((!equal(world, &family, &text("heartbeat")).await?)
                    || (!equal(
                        world,
                        &world
                            .get(
                                &world
                                    .call(
                                        &state_type,
                                        "from_json",
                                        Args::new([item(world, &prior, &Val::Int(0)).await?]),
                                    )
                                    .await?,
                                "status",
                            )
                            .await?,
                        &text("cleared"),
                    )
                    .await?))
            {
                continue;
            }
            world
                .call(
                    &holder,
                    "set_meta",
                    Args::new([
                        new_key.clone(),
                        world.call(&state, "to_json", Args::default()).await?,
                    ])
                    .with("cursor", conn.clone()),
                )
                .await?;
            world.set(&state, "status", text("cleared")).await?;
            world
                .call(
                    &holder,
                    "set_meta",
                    Args::new([
                        old_key.clone(),
                        world.call(&state, "to_json", Args::default()).await?,
                    ])
                    .with("cursor", conn.clone()),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._compression:worker_publish`
fn worker_publish(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let payload = locals.take("payload");
        call(
            world,
            "persistence.sqlite.workers._compression:_fields",
            Args::new([
                payload.clone(),
                Val::tuple([
                    text("child_session_id"),
                    text("source"),
                    text("messages"),
                    text("model"),
                    text("model_config"),
                    text("system_prompt"),
                    text("cwd"),
                    text("profile_name"),
                    text("compression_lock_holder"),
                    text("require_compression_lease"),
                    text("require_lease_refresh"),
                    text("lease_ttl_seconds"),
                    text("watermark"),
                    text("watermark_ceiling"),
                ]),
            ]),
        )
        .await?;
        let child = call(
            world,
            "persistence.sqlite.workers._compression:_text",
            Args::new([item(world, &payload, &text("child_session_id")).await?]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.workers._compression:_text",
            Args::new([item(world, &payload, &text("compression_lock_holder")).await?]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.workers._compression:_watermarks",
            Args::new([payload.clone()]),
        )
        .await?;
        if (!matches!(
            item(world, &payload, &text("require_compression_lease")).await?,
            Val::Bool(true)
        )) || (!is_same(
            &call(
                world,
                "builtins:type",
                Args::new([item(world, &payload, &text("require_lease_refresh")).await?]),
            )
            .await?,
            &world.name("builtins:bool")?,
        )) {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        if !('compare: {
            let side_3 = Val::Float(0.1);
            let side_1 = call(
                world,
                "persistence.sqlite.workers._compression:_number",
                Args::new([item(world, &payload, &text("lease_ttl_seconds")).await?]),
            )
            .await?;
            if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_2 = Val::Int(3600);
            if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }) {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite.workers._compression:_handoff_messages",
            Args::new([
                conn.clone(),
                sid.clone(),
                item(world, &payload, &text("messages")).await?,
            ]),
        )
        .await?;
        let parent = call(
            world,
            "persistence.sqlite.workers._compression:_view_session",
            Args::new([holder.clone(), conn.clone(), sid.clone()]),
        )
        .await?;
        let mut key = Val::None;
        let mut each_4 = Each::of(
            world,
            &Val::tuple([text("source"), text("cwd"), text("profile_name")]),
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            key = thing_5;
            if (!item(world, &payload, &key).await?.is_none())
                && (!equal(
                    world,
                    &item(world, &payload, &key).await?,
                    &item(world, &parent, &key).await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._compression:AuthorityRefusal",
                        Args::new([text("permission_denied")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let mut each_6 =
            Each::of(world, &Val::tuple([text("model"), text("system_prompt")])).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            key = thing_7;
            if (!item(world, &payload, &key).await?.is_none())
                && !(world
                    .is_instance(
                        &item(world, &payload, &key).await?,
                        &world.name("builtins:str")?,
                    )
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._compression:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let mut cfg = item(world, &payload, &text("model_config")).await?;
        if !cfg.is_none()
            && !(world
                .is_instance(&cfg, &world.name("builtins:dict")?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        cfg = call(
            world,
            "builtins:dict",
            Args::new([{
                let first_8 = cfg.clone();
                if world.is_true(&first_8).await? {
                    first_8
                } else {
                    NewDict::default().done()
                }
            }]),
        )
        .await?;
        let parse_model_config = world
            .look_up("persistence.sqlite.conversation._store.sessions:_parse_model_config")
            .await?;
        let prior = world
            .call(
                &parse_model_config,
                "__call__",
                Args::new([item(world, &parent, &text("model_config")).await?]),
            )
            .await?;
        let mut each_9 = Each::of(
            world,
            &Val::tuple([
                text("_branched_from"),
                text("_delegate_from"),
                text("_reset_from"),
            ]),
        )
        .await?;
        while let Some(thing_10) = each_9.next(world).await? {
            key = thing_10;
            if (contains(world, &cfg, &key).await?)
                && (!equal(
                    world,
                    &item(world, &cfg, &key).await?,
                    &world.call(&prior, "get", Args::new([key.clone()])).await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._compression:AuthorityRefusal",
                        Args::new([text("permission_denied")]),
                    )
                    .await?,
                )
                .await);
            }
            if contains(world, &prior, &key).await? {
                put_item(world, &cfg, &key, item(world, &prior, &key).await?).await?;
            }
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
                                    Val::tuple([child.clone()]),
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
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        let worker = world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM worker_executions WHERE session_id=? AND status IN ('registered','running')"), Val::tuple([sid.clone()])])).await?, "fetchone", Args::default()).await?;
        if worker.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite.workers._compression:publish_on_connection",
            Args::new([holder.clone(), conn.clone()])
                .with("parent_session_id", sid.clone())
                .with("child_session_id", child.clone())
                .with("source", item(world, &payload, &text("source")).await?)
                .with("messages", item(world, &payload, &text("messages")).await?)
                .with("model", item(world, &payload, &text("model")).await?)
                .with("model_config", cfg.clone())
                .with(
                    "system_prompt",
                    item(world, &payload, &text("system_prompt")).await?,
                )
                .with("cwd", item(world, &payload, &text("cwd")).await?)
                .with(
                    "profile_name",
                    item(world, &payload, &text("profile_name")).await?,
                )
                .with(
                    "compression_lock_holder",
                    item(world, &payload, &text("compression_lock_holder")).await?,
                )
                .with(
                    "require_compression_lease",
                    item(world, &payload, &text("require_compression_lease")).await?,
                )
                .with(
                    "require_lease_refresh",
                    item(world, &payload, &text("require_lease_refresh")).await?,
                )
                .with(
                    "lease_ttl_seconds",
                    item(world, &payload, &text("lease_ttl_seconds")).await?,
                )
                .with(
                    "watermark",
                    item(world, &payload, &text("watermark")).await?,
                )
                .with(
                    "watermark_ceiling",
                    item(world, &payload, &text("watermark_ceiling")).await?,
                ),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.workers._compression:_migrate_worker_automation",
            Args::new([holder.clone(), conn.clone(), sid.clone(), child.clone()]),
        )
        .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET runtime_generation=? WHERE id=?"),
                    Val::tuple([
                        item(world, &worker, &text("generation")).await?,
                        child.clone(),
                    ]),
                ]),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE worker_executions SET session_id=? WHERE execution_id=?"),
                    Val::tuple([
                        child.clone(),
                        item(world, &worker, &text("execution_id")).await?,
                    ]),
                ]),
            )
            .await?;
        world.call(&conn, "execute", Args::new([text("UPDATE session_admissions SET lineage_json=json_insert(lineage_json,'$[#]',?) WHERE json_extract(lineage_json,'$[#-1]')=? AND generation=? AND owner_epoch=? AND status IN ('started','unknown')"), Val::tuple([child.clone(), sid.clone(), item(world, &worker, &text("generation")).await?, item(world, &worker, &text("owner_epoch")).await?])])).await?;
        Ok({
            let new_11 = NewDict::default();
            new_11.put(text("value"), Val::None);
            new_11.put(text("worker_assignment"), {
                let new_12 = NewDict::default();
                new_12.put(text("parent"), sid.clone());
                new_12.put(text("session_id"), child.clone());
                new_12.done()
            });
            new_11.put(
                text("annotations"),
                call(
                    world,
                    "persistence.sqlite.workers._compression:row_annotations",
                    Args::new([item(world, &payload, &text("messages")).await?]),
                )
                .await?,
            );
            new_11.done()
        })
    })
}

/// `persistence.sqlite.workers._compression:worker_receipt_assignment`
fn worker_receipt_assignment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let digest = locals.take("digest");
        let receipt = world.call(&world.call(&conn, "execute", Args::new([text("SELECT payload_digest,result_json FROM worker_receipts WHERE execution_id=? AND sequence=?"), Val::tuple([execution_id.clone(), sequence.clone()])])).await?, "fetchone", Args::default()).await?;
        if world.is_true(&receipt).await?
            && (equal(
                world,
                &item(world, &receipt, &text("payload_digest")).await?,
                &digest,
            )
            .await?)
        {
            let assignment = world
                .call(
                    &call(
                        world,
                        "json:loads",
                        Args::new([item(world, &receipt, &text("result_json")).await?]),
                    )
                    .await?,
                    "get",
                    Args::new([text("worker_assignment")]),
                )
                .await?;
            if world.is_true(&assignment).await?
                && (equal(
                    world,
                    &item(world, &assignment, &text("parent")).await?,
                    &session_id,
                )
                .await?)
            {
                let current = world.call(&world.call(&conn, "execute", Args::new([text("SELECT session_id FROM worker_executions WHERE execution_id=?"), Val::tuple([execution_id.clone()])])).await?, "fetchone", Args::default()).await?;
                return call(
                    world,
                    "persistence.sqlite.workers._compression:_worker_assignment",
                    Args::new([
                        conn.clone(),
                        execution_id.clone(),
                        item(world, &current, &text("session_id")).await?,
                        generation.clone(),
                    ]),
                )
                .await;
            }
        }
        call(
            world,
            "persistence.sqlite.workers._compression:_worker_assignment",
            Args::new([
                conn.clone(),
                execution_id.clone(),
                session_id.clone(),
                generation.clone(),
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.workers._compression:worker_claim_origin`
fn worker_claim_origin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let params = locals.take("params");
        let mut row = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT result_json FROM worker_receipts WHERE execution_id=? AND json_extract(result_json,'$.worker_assignment.parent') IS NOT NULL ORDER BY sequence LIMIT 1"), Val::tuple([item(world, &params, &text("execution_id")).await?])])).await?, "fetchone", Args::default()).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(if world.is_true(&row).await? {
            item(
                world,
                &item(
                    world,
                    &call(
                        world,
                        "json:loads",
                        Args::new([item(world, &row, &Val::Int(0)).await?]),
                    )
                    .await?,
                    &text("worker_assignment"),
                )
                .await?,
                &text("parent"),
            )
            .await?
        } else {
            item(world, &params, &text("session_id")).await?
        })
    })
}

/// `persistence.sqlite.workers._compression:worker_retry_target`
fn worker_retry_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let params = locals.take("params");
        if !equal(
            world,
            &world
                .call(&params, "get", Args::new([text("operation")]))
                .await?,
            &text("compression.publish"),
        )
        .await?
        {
            return item(world, &params, &text("session_id")).await;
        }
        let digest = call(
            world,
            "persistence.sqlite.workers._compression:admission_fingerprint",
            Args::default()
                .with(
                    "canonical_target",
                    item(world, &params, &text("session_id")).await?,
                )
                .with("payload", {
                    let new_1 = NewDict::default();
                    new_1.put(
                        text("operation"),
                        item(world, &params, &text("operation")).await?,
                    );
                    new_1.put(
                        text("payload"),
                        item(world, &params, &text("payload")).await?,
                    );
                    new_1.done()
                }),
        )
        .await?;
        let mut row = Val::None;
        let scope_2 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_4 = enter(world, &scope_2).await?;
        let done_3 = block(async {
            let conn = entered_4;
            row = call(
                world,
                "persistence.sqlite.workers._compression:worker_receipt_assignment",
                Args::new([
                    conn.clone(),
                    item(world, &params, &text("execution_id")).await?,
                    item(world, &params, &text("session_id")).await?,
                    item(world, &params, &text("generation")).await?,
                    item(world, &params, &text("sequence")).await?,
                    digest.clone(),
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_2, done_3).await?;
        item(world, &row, &text("session_id")).await
    })
}

/// `persistence.sqlite.workers._compression:reopen_on_connection`
fn reopen_on_connection(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        if !(world.is_true(&call(world, "persistence.sqlite.workers._compression:_ended_by_compression", Args::new([world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.workers._compression:_ENDED_ROW_SQL").await?, Val::tuple([session_id.clone()])])).await?, "fetchone", Args::default()).await?])).await?).await?) {
return Ok(Val::Bool(false));
}
        let child = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.workers._compression:_PUBLISHED_CONTINUATION_SQL").await?, Val::tuple([session_id.clone()])])).await?, "fetchone", Args::default()).await?;
        if !child.is_none() {
            return Ok(Val::Bool(false));
        }
        let now = call(world, "time:time", Args::default()).await?;
        let lock_row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            world
                                .look_up("persistence.sqlite.workers._compression:_LOCK_ROW_SQL")
                                .await?,
                            Val::tuple([session_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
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
            let deleted = world.call(&conn, "execute", Args::new([text("DELETE FROM compression_locks WHERE session_id = ? AND holder = ? AND expires_at = ?"), Val::tuple([session_id.clone(), item(world, &lock_row, &text("holder")).await?, expires_at.clone()])])).await?;
            if !equal(world, &world.get(&deleted, "rowcount").await?, &Val::Int(1)).await? {
                return Ok(Val::Bool(false));
            }
        }
        let updated = world.call(&conn, "execute", Args::new([text("UPDATE sessions SET ended_at = NULL, end_reason = NULL WHERE id = ? AND ended_at IS NOT NULL AND end_reason = 'compression'"), Val::tuple([session_id.clone()])])).await?;
        Ok(Val::Bool(
            equal(world, &world.get(&updated, "rowcount").await?, &Val::Int(1)).await?,
        ))
    })
}

/// `persistence.sqlite.workers._compression:worker_reopen`
fn worker_reopen(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let payload = locals.take("payload");
        call(
            world,
            "persistence.sqlite.workers._compression:_fields",
            Args::new([payload.clone(), Val::tuple([])]),
        )
        .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("value"),
                call(
                    world,
                    "persistence.sqlite.workers._compression:reopen_on_connection",
                    Args::new([holder.clone(), conn.clone(), sid.clone()]),
                )
                .await?,
            );
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._compression:worker_compression_cleanup`
fn worker_compression_cleanup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let payload = locals.take("payload");
        let session_turn_lease_key_on_conn = world.look_up("persistence.sqlite.conversation._store.compression:_session_turn_lease_key_on_conn").await?;
        call(
            world,
            "persistence.sqlite.workers._compression:_fields",
            Args::new([
                payload.clone(),
                Val::tuple([text("target"), text("holder")]),
            ]),
        )
        .await?;
        let target = call(
            world,
            "persistence.sqlite.workers._compression:_text",
            Args::new([item(world, &payload, &text("target")).await?]),
        )
        .await?;
        let lease_holder = call(
            world,
            "persistence.sqlite.workers._compression:_text",
            Args::new([item(world, &payload, &text("holder")).await?]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.workers._compression:_authorize",
            Args::new([
                call(
                    world,
                    "persistence.sqlite.workers._compression:_ReceiptView",
                    Args::new([conn.clone()]),
                )
                .await?,
                sid.clone(),
                target.clone(),
            ]),
        )
        .await?;
        if !equal(
            world,
            &world
                .call(
                    &session_turn_lease_key_on_conn,
                    "__call__",
                    Args::new([holder.clone(), conn.clone(), sid.clone()]),
                )
                .await?,
            &world
                .call(
                    &session_turn_lease_key_on_conn,
                    "__call__",
                    Args::new([holder.clone(), conn.clone(), target.clone()]),
                )
                .await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("DELETE FROM compression_locks WHERE session_id=? AND holder=?"),
                    Val::tuple([target.clone(), lease_holder.clone()]),
                ]),
            )
            .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("value"), Val::None);
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._compression:worker_compression_append`
fn worker_compression_append(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let payload = locals.take("payload");
        call(
            world,
            "persistence.sqlite.workers._compression:_fields",
            Args::new([
                payload.clone(),
                Val::tuple([
                    text("messages"),
                    text("compression_lock_holder"),
                    text("turn_lease_holder"),
                    text("turn_lease_ttl_seconds"),
                ]),
            ]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.workers._compression:_handoff_messages",
            Args::new([
                conn.clone(),
                sid.clone(),
                item(world, &payload, &text("messages")).await?,
            ]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([text("compression_lock_holder"), text("turn_lease_holder")]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            if !item(world, &payload, &key).await?.is_none() {
                call(
                    world,
                    "persistence.sqlite.workers._compression:_text",
                    Args::new([item(world, &payload, &key).await?]),
                )
                .await?;
            }
        }
        if !('compare: {
            let side_5 = Val::Float(0.1);
            let side_3 = call(
                world,
                "persistence.sqlite.workers._compression:_number",
                Args::new([item(world, &payload, &text("turn_lease_ttl_seconds")).await?]),
            )
            .await?;
            if !(ordered(world, &side_5, &side_3, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_4 = Val::Int(3600);
            if !(ordered(world, &side_3, &side_4, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }) {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let append_messages_in_transaction = world
            .look_up(
                "persistence.sqlite.conversation._store.messages:_append_messages_in_transaction",
            )
            .await?;
        let count = world
            .call(
                &append_messages_in_transaction,
                "__call__",
                Args::new([holder.clone(), conn.clone(), sid.clone()])
                    .all_named(&payload, world)
                    .await?,
            )
            .await?;
        Ok({
            let new_6 = NewDict::default();
            new_6.put(text("count"), count.clone());
            new_6.put(
                text("annotations"),
                call(
                    world,
                    "persistence.sqlite.workers._compression:row_annotations",
                    Args::new([item(world, &payload, &text("messages")).await?]),
                )
                .await?,
            );
            new_6.done()
        })
    })
}

/// `persistence.sqlite.workers._compression:worker_turn_cleanup`
fn worker_turn_cleanup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let payload = locals.take("payload");
        let session_turn_lease_key_on_conn = world.look_up("persistence.sqlite.conversation._store.compression:_session_turn_lease_key_on_conn").await?;
        call(
            world,
            "persistence.sqlite.workers._compression:_fields",
            Args::new([
                payload.clone(),
                Val::tuple([text("target"), text("holder")]),
            ]),
        )
        .await?;
        let target = call(
            world,
            "persistence.sqlite.workers._compression:_text",
            Args::new([item(world, &payload, &text("target")).await?]),
        )
        .await?;
        let lease_holder = call(
            world,
            "persistence.sqlite.workers._compression:_text",
            Args::new([item(world, &payload, &text("holder")).await?]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.workers._compression:_authorize",
            Args::new([
                call(
                    world,
                    "persistence.sqlite.workers._compression:_ReceiptView",
                    Args::new([conn.clone()]),
                )
                .await?,
                sid.clone(),
                target.clone(),
            ]),
        )
        .await?;
        let key = world
            .call(
                &session_turn_lease_key_on_conn,
                "__call__",
                Args::new([holder.clone(), conn.clone(), sid.clone()]),
            )
            .await?;
        if !equal(
            world,
            &key,
            &world
                .call(
                    &session_turn_lease_key_on_conn,
                    "__call__",
                    Args::new([holder.clone(), conn.clone(), target.clone()]),
                )
                .await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._compression:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("DELETE FROM session_turn_leases WHERE conversation_id=? AND holder=?"),
                    Val::tuple([key.clone(), lease_holder.clone()]),
                ]),
            )
            .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("released"), Val::Bool(true));
            new_1.done()
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("persistence.sqlite.workers._compression:_fields", fields),
    code!("persistence.sqlite.workers._compression:_number", number),
    code!(
        "persistence.sqlite.workers._compression:worker_compression_lock",
        worker_compression_lock
    ),
    code!(
        "persistence.sqlite.workers._compression:worker_compression_lock.<locals>.<lambda>",
        worker_compression_lock_lambda
    ),
    code!(
        "persistence.sqlite.workers._compression:worker_cooldown_record",
        worker_cooldown_record
    ),
    code!(
        "persistence.sqlite.workers._compression:worker_cooldown_restore",
        worker_cooldown_restore
    ),
    code!(
        "persistence.sqlite.workers._compression:worker_cooldown_clear",
        worker_cooldown_clear
    ),
    code!(
        "persistence.sqlite.workers._compression:worker_compression_counter",
        worker_compression_counter
    ),
    code!(
        "persistence.sqlite.workers._compression:_ReceiptView.__init__",
        receipt_view_init
    ),
    code!(
        "persistence.sqlite.workers._compression:_ReceiptView._read_ctx",
        receipt_view_read_ctx
    ),
    code!(
        "persistence.sqlite.workers._compression:_ReceiptView._read_one",
        receipt_view_read_one
    ),
    code!(
        "persistence.sqlite.workers._compression:_ReceiptView._read_all",
        receipt_view_read_all
    ),
    code!(
        "persistence.sqlite.workers._compression:_ReceiptView.flush_token_counts",
        receipt_view_flush_token_counts
    ),
    code!(
        "persistence.sqlite.workers._compression:_ReceiptView.flush_for_read",
        receipt_view_flush_for_read
    ),
    code!(
        "persistence.sqlite.workers._compression:_view_session",
        view_session
    ),
    code!(
        "persistence.sqlite.workers._compression:_authorize",
        authorize
    ),
    code!(
        "persistence.sqlite.workers._compression:worker_lineage_context",
        worker_lineage_context
    ),
    code!(
        "persistence.sqlite.workers._compression:worker_lineage",
        worker_lineage
    ),
    code!(
        "persistence.sqlite.workers._compression:worker_boundary",
        worker_boundary
    ),
    code!(
        "persistence.sqlite.workers._compression:worker_history",
        worker_history
    ),
    code!(
        "persistence.sqlite.workers._compression:archive_on_connection",
        archive_on_connection
    ),
    code!(
        "persistence.sqlite.workers._compression:publish_on_connection",
        publish_on_connection
    ),
    code!(
        "persistence.sqlite.workers._compression:worker_watermark",
        worker_watermark
    ),
    code!(
        "persistence.sqlite.workers._compression:_handoff_messages",
        handoff_messages
    ),
    code!(
        "persistence.sqlite.workers._compression:_watermarks",
        watermarks
    ),
    code!(
        "persistence.sqlite.workers._compression:worker_archive",
        worker_archive
    ),
    code!(
        "persistence.sqlite.workers._compression:_migrate_worker_automation",
        migrate_worker_automation
    ),
    code!(
        "persistence.sqlite.workers._compression:worker_publish",
        worker_publish
    ),
    code!(
        "persistence.sqlite.workers._compression:worker_receipt_assignment",
        worker_receipt_assignment
    ),
    code!(
        "persistence.sqlite.workers._compression:worker_claim_origin",
        worker_claim_origin
    ),
    code!(
        "persistence.sqlite.workers._compression:worker_retry_target",
        worker_retry_target
    ),
    code!(
        "persistence.sqlite.workers._compression:reopen_on_connection",
        reopen_on_connection
    ),
    code!(
        "persistence.sqlite.workers._compression:worker_reopen",
        worker_reopen
    ),
    code!(
        "persistence.sqlite.workers._compression:worker_compression_cleanup",
        worker_compression_cleanup
    ),
    code!(
        "persistence.sqlite.workers._compression:worker_compression_append",
        worker_compression_append
    ),
    code!(
        "persistence.sqlite.workers._compression:worker_turn_cleanup",
        worker_turn_cleanup
    ),
];
