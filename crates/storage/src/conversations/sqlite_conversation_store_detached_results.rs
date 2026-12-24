//! `persistence.sqlite.conversation._store.detached_results` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.detached_results:_compression_lineage`
fn compression_lineage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut session_id = locals.take("session_id");
        let seen = call(world, "builtins:set", Args::default()).await?;
        while !session_id.is_none() && (!contains(world, &seen, &session_id).await?) {
            locals.give(session_id.clone()).await?;
            world
                .call(&seen, "add", Args::new([session_id.clone()]))
                .await?;
            let parent = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.detached_results:_PARENT_SQL").await?, Val::tuple([session_id.clone()])])).await?, "fetchone", Args::default()).await?;
            let parent_id = if world.is_true(&parent).await? {
                item(world, &parent, &Val::Int(0)).await?
            } else {
                Val::None
            };
            let ended = if !parent_id.is_none() {
                world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.detached_results:_END_REASON_SQL").await?, Val::tuple([parent_id.clone()])])).await?, "fetchone", Args::default()).await?
            } else {
                Val::None
            };
            session_id = if world.is_true(&ended).await?
                && (equal(
                    world,
                    &item(world, &ended, &Val::Int(0)).await?,
                    &text("compression"),
                )
                .await?)
            {
                parent_id.clone()
            } else {
                Val::None
            };
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.detached_results:_first_lineage_match`
fn first_lineage_match(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let match_sql = locals.take("match_sql");
        let params = locals.take("params");
        let newer_than = locals.take("newer_than");
        let read = locals.take("read");
        let walked = locals.take("walked");
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.detached_results:_compression_lineage",
                Args::new([conn.clone(), session_id.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let lineage_id = thing_2;
            if !walked.is_none() {
                world
                    .call(&walked, "append", Args::new([lineage_id.clone()]))
                    .await?;
            }
            let floor = if contains(world, &read, &lineage_id).await? {
                newer_than.clone()
            } else {
                Val::Int(0)
            };
            let row = world.call(&world.call(&conn, "execute", Args::new([op(world, Op::Add, &op(world, Op::Add, &world.look_up("persistence.sqlite.conversation._store.detached_results:_SESSION_MATCH_SQL").await?, &match_sql).await?, &text(") AND m.id > ? LIMIT 1")).await?, Val::tuple({ let mut all_3 = Vec::new();
all_3.push(lineage_id.clone());
all_3.extend(world.items(&params).await?);
all_3.push(floor.clone());
all_3 })])).await?, "fetchone", Args::default()).await?;
            if !row.is_none() {
                return Ok(row.clone());
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.detached_results:_precheck_lineage`
fn precheck_lineage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let match_sql = locals.take("match_sql");
        let params = locals.take("params");
        if world
            .is_true(&world.get(&holder, "read_only").await?)
            .await?
        {
            return Ok(Val::tuple([
                Val::None,
                Val::Int(0),
                call(world, "builtins:frozenset", Args::default()).await?,
            ]));
        }
        let walked = list(vec![]);
        let mut horizon = Val::None;
        let mut row = Val::None;
        let scope_1 = world
            .call(
                &holder,
                "_read_ctx",
                Args::default()
                    .with("pooled_only", Val::Bool(true))
                    .with("pooled_wait", Val::Bool(true)),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            if conn.is_none() {
                return Ok(Flow::Return(Val::tuple([
                    Val::None,
                    Val::Int(0),
                    call(world, "builtins:frozenset", Args::default()).await?,
                ])));
            }
            horizon = item(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([text("SELECT coalesce(max(id), 0) FROM messages")]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?;
            row = call(
                world,
                "persistence.sqlite.conversation._store.detached_results:_first_lineage_match",
                Args::new([
                    conn.clone(),
                    session_id.clone(),
                    match_sql.clone(),
                    params.clone(),
                ])
                .with("walked", walked.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([
            if row.is_none() {
                Val::None
            } else {
                item(world, &row, &Val::Int(0)).await?
            },
            horizon.clone(),
            call(world, "builtins:frozenset", Args::new([walked.clone()])).await?,
        ]))
    })
}

/// `persistence.sqlite.conversation._store.detached_results:append_delegation_delivery`
fn append_delegation_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let content = locals.take("content");
        let metadata = locals.take("metadata");
        let delegation_id = world
            .call(&metadata, "get", Args::new([text("delegation_id")]))
            .await?;
        if !world.is_true(&delegation_id).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("Delegation delivery requires a stable delegation_id")]),
                )
                .await?,
            )
            .await);
        }
        let kind = if world
            .is_true(
                &world
                    .call(
                        &metadata,
                        "get",
                        Args::new([text("presentation_suppressed")]),
                    )
                    .await?,
            )
            .await?
        {
            text("hidden")
        } else {
            text("async_delegation_complete")
        };
        call(world, "persistence.sqlite.conversation._store.detached_results:_append_detached_result", Args::new([holder.clone(), session_id.clone(), content.clone(), kind.clone(), metadata.clone(), world.look_up("persistence.sqlite.conversation._store.detached_results:_DELEGATION_DELIVERY_MATCH").await?, Val::tuple([delegation_id.clone(), world.call(&metadata, "get", Args::new([text("delivery_notice"), text("")])).await?])])).await
    })
}

/// `persistence.sqlite.conversation._store.detached_results:append_completion_note`
fn append_completion_note(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let admission_id = locals.take("admission_id");
        let content = locals.take("content");
        let display_kind = locals.take("display_kind");
        let metadata = locals.take("metadata");
        call(
            world,
            "persistence.sqlite.conversation._store.detached_results:_append_detached_result",
            Args::new([
                holder.clone(),
                session_id.clone(),
                content.clone(),
                display_kind.clone(),
                {
                    let new_1 = NewDict::default();
                    new_1.all(&metadata, world).await?;
                    new_1.put(text("completion_admission"), admission_id.clone());
                    new_1.done()
                },
                text("json_extract(m.display_metadata, '$.completion_admission') = ?"),
                Val::tuple([admission_id.clone()]),
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.detached_results:_append_detached_result`
fn append_detached_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let content = locals.take("content");
        let display_kind = locals.take("display_kind");
        let metadata = locals.take("metadata");
        let match_sql = locals.shared("match_sql");
        let params = locals.shared("params");
        let insert_message_sql = Shared::of(
            world
                .look_up("persistence.sqlite.conversation._store.messages_sql:_INSERT_MESSAGE_SQL")
                .await?,
        );
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.detached_results:_precheck_lineage",
                Args::new([
                    holder.get(),
                    session_id.get(),
                    match_sql.get(),
                    params.get(),
                ]),
            )
            .await?,
        )
        .await?;
        let found = part_1;
        let horizon = Shared::of(part_2);
        let read = Shared::of(part_3);
        if !found.is_none() {
            return Ok(found.clone());
        }
        let msg = {
            let new_4 = NewDict::default();
            new_4.put(text("content"), content.clone());
            new_4.put(text("display_kind"), display_kind.clone());
            new_4.put(text("display_metadata"), metadata.clone());
            new_4.done()
        };
        call(
            world,
            "persistence.sqlite.conversation._store.detached_results:stamp_message_uid",
            Args::new([msg.clone()]),
        )
        .await?;
        let row = Shared::of(
            call(
                world,
                "persistence.sqlite.conversation._store.detached_results:_message_row_params",
                Args::new([
                    holder.get(),
                    session_id.get(),
                    text("user"),
                    msg.clone(),
                    Val::None,
                    call(world, "time:time", Args::default()).await?,
                ])
                .with("keep_reasoning", Val::Bool(true)),
            )
            .await?,
        );
        let do_ = world.closure("persistence.sqlite.conversation._store.detached_results:_append_detached_result.<locals>._do", &[], append_detached_result_do, vec![Param { name: "conn", kind: "", default: None }], &[("_INSERT_MESSAGE_SQL", &insert_message_sql), ("holder", &holder), ("horizon", &horizon), ("match_sql", &match_sql), ("params", &params), ("read", &read), ("row", &row), ("session_id", &session_id)]);
        world
            .call(
                &holder.get(),
                "_execute_write",
                Args::new([do_.clone()]).with(
                    "patience_s",
                    world
                        .get(&holder.get(), "_TRANSCRIPT_WRITE_PATIENCE_S")
                        .await?,
                ),
            )
            .await
    })
}

/// `persistence.sqlite.conversation._store.detached_results:_append_detached_result.<locals>._do`
fn append_detached_result_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let insert_message_sql = locals.shared("_INSERT_MESSAGE_SQL");
        let holder = locals.shared("holder");
        let horizon = locals.shared("horizon");
        let match_sql = locals.shared("match_sql");
        let params = locals.shared("params");
        let read = locals.shared("read");
        let row = locals.shared("row");
        let session_id = locals.shared("session_id");
        let existing = call(
            world,
            "persistence.sqlite.conversation._store.detached_results:_first_lineage_match",
            Args::new([
                conn.clone(),
                session_id.get(),
                match_sql.get(),
                params.get(),
            ])
            .with("newer_than", horizon.get())
            .with("read", read.get()),
        )
        .await?;
        if !existing.is_none() {
            return item(world, &existing, &Val::Int(0)).await;
        }
        call(world, "persistence.sqlite.conversation._store.detached_results:_check_transcript_write_guards", Args::new([holder.get(), conn.clone(), session_id.get(), Val::None]).with("reject_active_turn_lease", Val::Bool(true))).await?;
        let msg_id = world
            .get(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([insert_message_sql.get(), row.get()]),
                    )
                    .await?,
                "lastrowid",
            )
            .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.detached_results:_bump_session_counters",
            Args::new([conn.clone(), session_id.get(), Val::Int(1), Val::Int(0)])
                .with("unit", Val::Bool(true)),
        )
        .await?;
        Ok(msg_id.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.detached_results:_compression_lineage",
        compression_lineage
    ),
    code!(
        "persistence.sqlite.conversation._store.detached_results:_first_lineage_match",
        first_lineage_match
    ),
    code!(
        "persistence.sqlite.conversation._store.detached_results:_precheck_lineage",
        precheck_lineage
    ),
    code!(
        "persistence.sqlite.conversation._store.detached_results:append_delegation_delivery",
        append_delegation_delivery
    ),
    code!(
        "persistence.sqlite.conversation._store.detached_results:append_completion_note",
        append_completion_note
    ),
    code!(
        "persistence.sqlite.conversation._store.detached_results:_append_detached_result",
        append_detached_result
    ),
    code!(
        "persistence.sqlite.conversation._store.detached_results:_append_detached_result.<locals>._do",
        append_detached_result_do
    ),
];
