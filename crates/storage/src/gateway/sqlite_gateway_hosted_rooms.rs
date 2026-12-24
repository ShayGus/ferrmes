//! `persistence.sqlite.gateway.hosted_rooms` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.gateway.hosted_rooms:_is_retired`
fn is_retired(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        Ok(Val::Bool(
            !world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT 1 FROM hosted_room_retired_ids WHERE room_id=?"),
                                Val::tuple([room_id.clone()]),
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

/// `persistence.sqlite.gateway.hosted_rooms:_room_row`
fn room_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sql = locals.take("sql");
        let params = locals.take("params");
        let room_id = locals.take("room_id");
        let row = world
            .call(
                &world
                    .call(&conn, "execute", Args::new([sql.clone(), params.clone()]))
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if !row.is_none() {
            return Ok(row.clone());
        }
        let retained = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT 1 FROM hosted_rooms WHERE room_id=?"),
                            Val::tuple([room_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if retained.is_none()
            && world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:_is_retired",
                        Args::new([conn.clone(), room_id.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:RoomHistoryExpiredError",
                    Args::new([text(
                        "Group Chat history expired; room_id remains permanently retired",
                    )]),
                )
                .await?,
            )
            .await);
        }
        return Err(raised(
            world,
            &call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:RoomNotFoundError",
                Args::new([text("hosted room not found")]),
            )
            .await?,
        )
        .await);
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_require_authority`
fn require_authority(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let room = locals.take("room");
        let gateway_id = locals.take("gateway_id");
        let epoch = locals.take("epoch");
        let message = locals.take("message");
        if (!equal(
            world,
            &call(
                world,
                "builtins:str",
                Args::new([item(world, &room, &text("authority_gateway_id")).await?]),
            )
            .await?,
            &gateway_id,
        )
        .await?)
            || (!equal(
                world,
                &call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &room, &text("authority_epoch")).await?]),
                )
                .await?,
                &epoch,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:AuthorityConflictError",
                    Args::new([message.clone()]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_reload`
fn reload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sql = locals.take("sql");
        let params = locals.take("params");
        let missing = locals.take("missing");
        let row = world
            .call(
                &world
                    .call(&conn, "execute", Args::new([sql.clone(), params.clone()]))
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none() {
            return Err(raised(
                world,
                &call(world, "builtins:RuntimeError", Args::new([missing.clone()])).await?,
            )
            .await);
        }
        Ok(row.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_room_from_row`
fn room_from_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let idempotent = locals.take("idempotent");
        let keys = world.call(&row, "keys", Args::default()).await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("room_id"), item(world, &row, &text("room_id")).await?);
            new_1.put(text("name"), item(world, &row, &text("name")).await?);
            new_1.put(
                text("members"),
                call(
                    world,
                    "json:loads",
                    Args::new([item(world, &row, &text("members_json")).await?]),
                )
                .await?,
            );
            new_1.put(
                text("authority_gateway_id"),
                item(world, &row, &text("authority_gateway_id")).await?,
            );
            new_1.put(
                text("authority_epoch"),
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &text("authority_epoch")).await?]),
                )
                .await?,
            );
            new_1.put(
                text("revision"),
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &text("revision")).await?]),
                )
                .await?,
            );
            new_1.put(
                text("created_at"),
                call(
                    world,
                    "builtins:float",
                    Args::new([item(world, &row, &text("created_at")).await?]),
                )
                .await?,
            );
            new_1.put(
                text("updated_at"),
                call(
                    world,
                    "builtins:float",
                    Args::new([item(world, &row, &text("updated_at")).await?]),
                )
                .await?,
            );
            new_1.put(text("idempotent"), idempotent.clone());
            new_1
                .all(
                    &if (contains(world, &keys, &text("disbanded_at")).await?)
                        && (!item(world, &row, &text("disbanded_at")).await?.is_none())
                    {
                        {
                            let new_2 = NewDict::default();
                            new_2.put(
                                text("disbanded_at"),
                                call(
                                    world,
                                    "builtins:float",
                                    Args::new([item(world, &row, &text("disbanded_at")).await?]),
                                )
                                .await?,
                            );
                            new_2.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_1
                .all(
                    &if contains(world, &keys, &text("next_seq")).await? {
                        {
                            let new_3 = NewDict::default();
                            new_3.put(
                                text("latest_seq"),
                                op(
                                    world,
                                    Op::Sub,
                                    &call(
                                        world,
                                        "builtins:int",
                                        Args::new([item(world, &row, &text("next_seq")).await?]),
                                    )
                                    .await?,
                                    &Val::Int(1),
                                )
                                .await?,
                            );
                            new_3.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_1.done()
        })
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_event_from_row`
fn event_from_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let idempotent = locals.take("idempotent");
        let epoch = item(world, &row, &text("authority_epoch")).await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("room_id"), item(world, &row, &text("room_id")).await?);
            new_1.put(
                text("seq"),
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &text("seq")).await?]),
                )
                .await?,
            );
            new_1.put(
                text("event_id"),
                item(world, &row, &text("event_id")).await?,
            );
            new_1.put(text("kind"), item(world, &row, &text("kind")).await?);
            new_1.put(
                text("actor"),
                call(
                    world,
                    "json:loads",
                    Args::new([item(world, &row, &text("actor_json")).await?]),
                )
                .await?,
            );
            new_1.put(
                text("authority_epoch"),
                if !epoch.is_none() {
                    call(world, "builtins:int", Args::new([epoch.clone()])).await?
                } else {
                    Val::None
                },
            );
            new_1.put(
                text("payload"),
                call(
                    world,
                    "json:loads",
                    Args::new([item(world, &row, &text("payload_json")).await?]),
                )
                .await?,
            );
            new_1.put(
                text("created_at"),
                call(
                    world,
                    "builtins:float",
                    Args::new([item(world, &row, &text("created_at")).await?]),
                )
                .await?,
            );
            new_1.put(text("idempotent"), idempotent.clone());
            new_1.done()
        })
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_load_event`
fn load_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let event_id = locals.take("event_id");
        world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            world
                                .look_up("persistence.sqlite.gateway.hosted_rooms:_SELECT_EVENT")
                                .await?,
                            Val::tuple([room_id.clone(), event_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_latest_payload`
fn latest_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let kind = locals.take("kind");
        let before_seq = locals.take("before_seq");
        let mut sql =
            text("SELECT payload_json FROM hosted_room_events WHERE room_id=? AND kind=?");
        let mut params = Val::tuple([room_id.clone(), kind.clone()]);
        if !before_seq.is_none() {
            let [part_2, part_3] = unpack(
                world,
                &Val::tuple([
                    op(world, Op::Add, &sql, &text(" AND seq<?")).await?,
                    Val::tuple({
                        let mut all_1 = Vec::new();
                        all_1.extend(world.items(&params).await?);
                        all_1.push(
                            call(world, "builtins:int", Args::new([before_seq.clone()])).await?,
                        );
                        all_1
                    }),
                ]),
            )
            .await?;
            sql = part_2;
            params = part_3;
        }
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            op(world, Op::Add, &sql, &text(" ORDER BY seq DESC LIMIT 1")).await?,
                            params.clone(),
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
                "json:loads",
                Args::new([item(world, &row, &text("payload_json")).await?]),
            )
            .await?
        })
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_event_content`
fn event_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        Ok(Val::tuple([
            item(world, &row, &text("kind")).await?,
            item(world, &row, &text("actor_json")).await?,
            item(world, &row, &text("authority_epoch")).await?,
            item(world, &row, &text("payload_json")).await?,
        ]))
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_gateway_event_bytes`
fn gateway_event_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        call(
            world,
            "builtins:int",
            Args::new([item(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([world
                                    .look_up(
                                        "persistence.sqlite.gateway.hosted_rooms:_SUM_EVENT_BYTES",
                                    )
                                    .await?]),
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
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_insert_event`
fn insert_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room = locals.take("room");
        let room_id = locals.take("room_id");
        let seq = locals.take("seq");
        let event_id = locals.take("event_id");
        let kind = locals.take("kind");
        let actor_json = locals.take("actor_json");
        let epoch = locals.take("epoch");
        let payload_json = locals.take("payload_json");
        let now = locals.take("now");
        let allow_control = locals.take("allow_control");
        let event_bytes = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_prepare_event",
            Args::new([
                conn.clone(),
                room.clone(),
                event_id.clone(),
                kind.clone(),
                actor_json.clone(),
                payload_json.clone(),
            ])
            .with("allow_control", allow_control.clone()),
        )
        .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    world
                        .look_up("persistence.sqlite.gateway.hosted_rooms:_INSERT_EVENT")
                        .await?,
                    Val::tuple([
                        room_id.clone(),
                        seq.clone(),
                        event_id.clone(),
                        kind.clone(),
                        actor_json.clone(),
                        epoch.clone(),
                        payload_json.clone(),
                        now.clone(),
                    ]),
                ]),
            )
            .await?;
        Ok(event_bytes.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_append_locked`
fn append_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let event_id = locals.take("event_id");
        let kind = locals.take("kind");
        let actor = locals.take("actor");
        let actor_json = locals.take("actor_json");
        let payload_json = locals.take("payload_json");
        let authority_gateway_id = locals.take("authority_gateway_id");
        let authority_epoch = locals.take("authority_epoch");
        let expected_latest_seq = locals.take("expected_latest_seq");
        let control_reserve = locals.take("control_reserve");
        let now = locals.take("now");
        let existing = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_load_event",
            Args::new([conn.clone(), room_id.clone(), event_id.clone()]),
        )
        .await?;
        if !existing.is_none() {
            if !equal(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:_event_content",
                    Args::new([existing.clone()]),
                )
                .await?,
                &Val::tuple([
                    kind.clone(),
                    actor_json.clone(),
                    authority_epoch.clone(),
                    payload_json.clone(),
                ]),
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:EventConflictError",
                        Args::new([text("event_id already exists with different content")]),
                    )
                    .await?,
                )
                .await);
            }
            return call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_event_from_row",
                Args::new([existing.clone()]).with("idempotent", Val::Bool(true)),
            )
            .await;
        }
        let room = call(world, "persistence.sqlite.gateway.hosted_rooms:_room_row", Args::new([conn.clone(), text("SELECT next_seq, event_bytes, authority_gateway_id, authority_epoch\n            FROM hosted_rooms WHERE room_id=? AND disbanded_at IS NULL"), Val::tuple([room_id.clone()]), room_id.clone()])).await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_require_authority",
            Args::new([
                room.clone(),
                authority_gateway_id.clone(),
                authority_epoch.clone(),
                text("stale hosted room authority"),
            ]),
        )
        .await?;
        let seq = call(
            world,
            "builtins:int",
            Args::new([item(world, &room, &text("next_seq")).await?]),
        )
        .await?;
        if !expected_latest_seq.is_none()
            && (!equal(
                world,
                &op(world, Op::Sub, &seq, &Val::Int(1)).await?,
                &expected_latest_seq,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:EventCursorConflictError",
                    Args::new([text("room changed before event publication")]),
                )
                .await?,
            )
            .await);
        }
        if contains(
            world,
            &set(world, vec![text("message.user"), text("message.member")]).await?,
            &kind,
        )
        .await?
        {
            let retain_message_attachments = world
                .look_up(
                    "persistence.sqlite.gateway.hosted_room_attachments:retain_message_attachments",
                )
                .await?;
            world
                .call(
                    &retain_message_attachments,
                    "__call__",
                    Args::new([conn.clone()])
                        .with("room_id", room_id.clone())
                        .with("event_id", event_id.clone())
                        .with(
                            "manifest",
                            world
                                .call(
                                    &call(world, "json:loads", Args::new([payload_json.clone()]))
                                        .await?,
                                    "get",
                                    Args::new([text("attachments"), list(vec![])]),
                                )
                                .await?,
                        )
                        .with("now", now.clone()),
                )
                .await?;
        }
        let event_bytes = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_insert_event",
            Args::new([
                conn.clone(),
                room.clone(),
                room_id.clone(),
                seq.clone(),
                event_id.clone(),
                kind.clone(),
                actor_json.clone(),
                authority_epoch.clone(),
                payload_json.clone(),
                now.clone(),
            ])
            .with("allow_control", {
                let first_2 = Val::Bool(
                    contains(
                        world,
                        &world
                            .look_up("persistence.sqlite.gateway.hosted_rooms:_CONTROL_EVENT_KINDS")
                            .await?,
                        &kind,
                    )
                    .await?,
                );
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    {
                        let first_1 = control_reserve.clone();
                        if world.is_true(&first_1).await? {
                            Val::Bool(
                                equal(
                                    world,
                                    &item(world, &actor, &text("kind")).await?,
                                    &text("gateway"),
                                )
                                .await?,
                            )
                        } else {
                            first_1
                        }
                    }
                }
            }),
        )
        .await?;
        call(world, "persistence.sqlite.gateway.hosted_rooms:_fenced_update", Args::new([conn.clone(), text("UPDATE hosted_rooms SET next_seq=?, event_bytes=event_bytes+?, updated_at=?\n            WHERE room_id=? AND next_seq=?"), Val::tuple([op(world, Op::Add, &seq, &Val::Int(1)).await?, event_bytes.clone(), now.clone(), room_id.clone(), seq.clone()]), call(world, "builtins:RuntimeError", Args::new([text("hosted room sequence advance lost its write fence")])).await?])).await?;
        let row = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_reload",
            Args::new([
                conn.clone(),
                {
                    let mut shown_3 = String::new();
                    shown_3.push_str("SELECT ");
                    shown_3 += &shown(
                        world,
                        &world
                            .look_up("persistence.sqlite.gateway.hosted_rooms:_EVENT_COLUMNS")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_3.push_str(" FROM hosted_room_events WHERE room_id=? AND seq=?");
                    Val::from(shown_3)
                },
                Val::tuple([room_id.clone(), seq.clone()]),
                text("appended event could not be reloaded"),
            ]),
        )
        .await?;
        Ok({
            let new_4 = NewDict::default();
            new_4
                .all(
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:_event_from_row",
                        Args::new([row.clone()]),
                    )
                    .await?,
                    world,
                )
                .await?;
            new_4.put(text("actor"), actor.clone());
            new_4.done()
        })
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_prepare_event`
fn prepare_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room = locals.take("room");
        let event_id = locals.take("event_id");
        let kind = locals.take("kind");
        let actor_json = locals.take("actor_json");
        let payload_json = locals.take("payload_json");
        let allow_control = locals.take("allow_control");
        let additional_bytes = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:utf8_len",
            Args::new([
                event_id.clone(),
                kind.clone(),
                actor_json.clone(),
                payload_json.clone(),
            ]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &if world.is_true(&allow_control).await? {
                Val::tuple([
                    world
                        .look_up(
                            "persistence.sqlite.gateway.hosted_rooms:CONTROL_EVENT_COUNT_RESERVE",
                        )
                        .await?,
                    world
                        .look_up(
                            "persistence.sqlite.gateway.hosted_rooms:CONTROL_EVENT_BYTE_RESERVE",
                        )
                        .await?,
                ])
            } else {
                Val::tuple([Val::Int(0), Val::Int(0)])
            },
        )
        .await?;
        let count_reserve = part_1;
        let byte_reserve = part_2;
        let gateway_byte_limit = op(
            world,
            Op::Add,
            &world
                .look_up("persistence.sqlite.gateway.hosted_rooms:MAX_GATEWAY_EVENT_BYTES")
                .await?,
            &byte_reserve,
        )
        .await?;
        if ordered(
            world,
            &op(
                world,
                Op::Sub,
                &call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &room, &text("next_seq")).await?]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?,
            &op(
                world,
                Op::Add,
                &world
                    .look_up("persistence.sqlite.gateway.hosted_rooms:MAX_EVENTS_PER_ROOM")
                    .await?,
                &count_reserve,
            )
            .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_rooms:HostedRoomError", Args::new([text("This Group Chat reached its history limit. Start a new Group Chat to continue.")])).await?).await);
        }
        if ordered(
            world,
            &op(
                world,
                Op::Add,
                &call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &room, &text("event_bytes")).await?]),
                )
                .await?,
                &additional_bytes,
            )
            .await?,
            &op(
                world,
                Op::Add,
                &world
                    .look_up("persistence.sqlite.gateway.hosted_rooms:MAX_ROOM_EVENT_BYTES")
                    .await?,
                &byte_reserve,
            )
            .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_rooms:HostedRoomError", Args::new([text("This Group Chat reached its storage limit. Start a new Group Chat to continue.")])).await?).await);
        }
        let mut gateway_bytes = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_gateway_event_bytes",
            Args::new([conn.clone()]),
        )
        .await?;
        if ordered(
            world,
            &op(world, Op::Add, &gateway_bytes, &additional_bytes).await?,
            &gateway_byte_limit,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_prune_disbanded_rooms_locked",
                Args::new([conn.clone()]).with("now", Val::None).with(
                    "max_gateway_event_bytes",
                    call(
                        world,
                        "builtins:max",
                        Args::new([
                            Val::Int(0),
                            op(world, Op::Sub, &gateway_byte_limit, &additional_bytes).await?,
                        ]),
                    )
                    .await?,
                ),
            )
            .await?;
            gateway_bytes = call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_gateway_event_bytes",
                Args::new([conn.clone()]),
            )
            .await?;
        }
        if ordered(
            world,
            &op(world, Op::Add, &gateway_bytes, &additional_bytes).await?,
            &gateway_byte_limit,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_rooms:HostedRoomError", Args::new([text("Group Chat storage is full on this host. Delete an old Group Chat and try again.")])).await?).await);
        }
        Ok(additional_bytes.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_room_ids`
fn room_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sql = locals.take("sql");
        let params = locals.take("params");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .call(&conn, "execute", Args::new([sql.clone(), params.clone()]))
                            .await?,
                        "fetchall",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &row, &text("room_id")).await?]),
                    )
                    .await?,
                );
            }
            all_1
        }))
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_prune_disbanded_rooms_locked`
fn prune_disbanded_rooms_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let now = locals.take("now");
        let max_gateway_event_bytes = locals.take("max_gateway_event_bytes");
        let candidates = call(world, "builtins:set", Args::default()).await?;
        if !now.is_none() {
            world.call(&candidates, "update", Args::new([call(world, "persistence.sqlite.gateway.hosted_rooms:_room_ids", Args::new([conn.clone(), text("SELECT room_id FROM hosted_rooms\n                     WHERE disbanded_at IS NOT NULL AND disbanded_at<=?"), Val::tuple([op(world, Op::Sub, &now, &world.look_up("persistence.sqlite.gateway.hosted_rooms:DISBANDED_ROOM_RETENTION_SECONDS").await?).await?])])).await?])).await?;
        }
        world.call(&candidates, "update", Args::new([call(world, "persistence.sqlite.gateway.hosted_rooms:_room_ids", Args::new([conn.clone(), text("SELECT room_id FROM hosted_rooms WHERE disbanded_at IS NOT NULL\n                ORDER BY disbanded_at DESC, room_id ASC LIMIT -1 OFFSET ?"), Val::tuple([world.look_up("persistence.sqlite.gateway.hosted_rooms:MAX_DISBANDED_ROOM_TOMBSTONES").await?])])).await?])).await?;
        if !max_gateway_event_bytes.is_none() {
            let mut retained_bytes = call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_gateway_event_bytes",
                Args::new([conn.clone()]),
            )
            .await?;
            if ordered(
                world,
                &retained_bytes,
                &max_gateway_event_bytes,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                let mut each_1 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT room_id, event_bytes FROM hosted_rooms WHERE disbanded_at IS NOT NULL\n                    ORDER BY disbanded_at ASC, room_id ASC")])).await?, "fetchall", Args::default()).await?).await?;
                while let Some(thing_2) = each_1.next(world).await? {
                    let row = thing_2;
                    world
                        .call(
                            &candidates,
                            "add",
                            Args::new([call(
                                world,
                                "builtins:str",
                                Args::new([item(world, &row, &text("room_id")).await?]),
                            )
                            .await?]),
                        )
                        .await?;
                    retained_bytes = change(
                        world,
                        Op::Sub,
                        &retained_bytes,
                        &call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &row, &text("event_bytes")).await?]),
                        )
                        .await?,
                    )
                    .await?;
                    if ordered(
                        world,
                        &retained_bytes,
                        &max_gateway_event_bytes,
                        std::cmp::Ordering::is_le,
                    )
                    .await?
                    {
                        break;
                    }
                }
            }
        }
        if !world.is_true(&candidates).await? {
            return Ok(Val::Int(0));
        }
        let placeholders = world
            .call(
                &text(","),
                "join",
                Args::new([list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(world, &candidates).await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let _unused = thing_5;
                        all_3.push(text("?"));
                    }
                    all_3
                })]),
            )
            .await?;
        let room_ids = call(
            world,
            "builtins:tuple",
            Args::new([call(world, "builtins:sorted", Args::new([candidates.clone()])).await?]),
        )
        .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    world
                        .call(
                            &world
                                .look_up(
                                    "persistence.sqlite.gateway.hosted_rooms:_RETIRE_FROM_ROOMS",
                                )
                                .await?,
                            "format",
                            Args::default().with("where", {
                                let mut shown_6 = String::new();
                                shown_6.push_str("room_id IN (");
                                shown_6 += &shown(world, &placeholders, ' ', "").await?;
                                shown_6.push_str(") AND disbanded_at IS NOT NULL");
                                Val::from(shown_6)
                            }),
                        )
                        .await?,
                    room_ids.clone(),
                ]),
            )
            .await?;
        let mut each_7 = Each::of(
            world,
            &world
                .look_up("persistence.sqlite.gateway.hosted_rooms:_DEPENDENT_TABLES")
                .await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let table = thing_8;
            if world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:table_exists",
                        Args::new([conn.clone(), table.clone()]),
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
                            {
                                let mut shown_9 = String::new();
                                shown_9.push_str("DELETE FROM ");
                                shown_9 += &shown(world, &table, ' ', "").await?;
                                shown_9.push_str(" WHERE room_id IN (");
                                shown_9 += &shown(world, &placeholders, ' ', "").await?;
                                shown_9.push_str(")");
                                Val::from(shown_9)
                            },
                            room_ids.clone(),
                        ]),
                    )
                    .await?;
            }
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    {
                        let mut shown_10 = String::new();
                        shown_10.push_str("DELETE FROM hosted_rooms WHERE room_id IN (");
                        shown_10 += &shown(world, &placeholders, ' ', "").await?;
                        shown_10.push_str(")");
                        Val::from(shown_10)
                    },
                    room_ids.clone(),
                ]),
            )
            .await?;
        call(world, "builtins:len", Args::new([room_ids.clone()])).await
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_adopt_legacy_room`
fn adopt_legacy_room(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut existing = locals.take("existing");
        let room_id = locals.take("room_id");
        let members_json = locals.take("members_json");
        let authority_gateway_id = locals.take("authority_gateway_id");
        let now = locals.take("now");
        let target_epoch = op(
            world,
            Op::Add,
            &call(
                world,
                "builtins:int",
                Args::new([item(world, &existing, &text("authority_epoch")).await?]),
            )
            .await?,
            &Val::Int(1),
        )
        .await?;
        let seq = call(
            world,
            "builtins:int",
            Args::new([item(world, &existing, &text("next_seq")).await?]),
        )
        .await?;
        let claim_bytes = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_insert_event",
            Args::new([
                conn.clone(),
                existing.clone(),
                room_id.clone(),
                seq.clone(),
                text("system:authority-adopted"),
                text("authority.claimed"),
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:_system_actor_json",
                    Args::new([text("authority-control")]),
                )
                .await?,
                target_epoch.clone(),
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:_claim_payload_json",
                    Args::new([
                        text("legacy"),
                        authority_gateway_id.clone(),
                        target_epoch.clone(),
                    ]),
                )
                .await?,
                now.clone(),
            ])
            .with("allow_control", Val::Bool(true)),
        )
        .await?;
        call(world, "persistence.sqlite.gateway.hosted_rooms:_fenced_update", Args::new([conn.clone(), text("UPDATE hosted_rooms\n            SET members_json=?, authority_gateway_id=?, authority_epoch=?,\n                next_seq=next_seq+1, revision=revision+1, event_bytes=event_bytes+?, updated_at=?\n            WHERE room_id=? AND authority_gateway_id='legacy' AND authority_epoch=? AND next_seq=?\n            AND disbanded_at IS NULL"), Val::tuple([members_json.clone(), authority_gateway_id.clone(), target_epoch.clone(), claim_bytes.clone(), now.clone(), room_id.clone(), call(world, "builtins:int", Args::new([item(world, &existing, &text("authority_epoch")).await?])).await?, seq.clone()]), call(world, "persistence.sqlite.gateway.hosted_rooms:AuthorityConflictError", Args::new([text("legacy room adoption lost its fence")])).await?])).await?;
        existing = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_reload",
            Args::new([
                conn.clone(),
                world
                    .look_up("persistence.sqlite.gateway.hosted_rooms:_SELECT_ROOM")
                    .await?,
                Val::tuple([room_id.clone()]),
                text("adopted room could not be reloaded"),
            ]),
        )
        .await?;
        let claim_event = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_reload",
            Args::new([
                conn.clone(),
                world
                    .look_up("persistence.sqlite.gateway.hosted_rooms:_SELECT_EVENT")
                    .await?,
                Val::tuple([room_id.clone(), text("system:authority-adopted")]),
                text("legacy adoption event could not be reloaded"),
            ]),
        )
        .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1
                .all(
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:_room_from_row",
                        Args::new([existing.clone()]).with("idempotent", Val::Bool(true)),
                    )
                    .await?,
                    world,
                )
                .await?;
            new_1.put(text("adopted"), Val::Bool(true));
            new_1.put(
                text("claim_event"),
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:_event_from_row",
                    Args::new([claim_event.clone()]),
                )
                .await?,
            );
            new_1.done()
        })
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_probe`
fn probe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let table = locals.take("table");
        let query = locals.take("query");
        let params = locals.take("params");
        let unavailable = locals.take("unavailable");
        if !(world
            .is_true(&world.call(&path, "is_file", Args::default()).await?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:closing",
                Args::new([call(
                    world,
                    "sqlite3:connect",
                    Args::new([path.clone()]).with("timeout", Val::Float(0.05)),
                )
                .await?]),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let conn = entered_4;
                let table_row = world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([{
                                    let mut shown_5 = String::new();
                                    shown_5.push_str(
                                        "SELECT 1 FROM sqlite_master WHERE type='table' AND name='",
                                    );
                                    shown_5 += &shown(world, &table, ' ', "").await?;
                                    shown_5.push_str("' LIMIT 1");
                                    Val::from(shown_5)
                                }]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?;
                return Ok(Flow::Return(Val::Bool(
                    !table_row.is_none()
                        && (!world
                            .call(
                                &world
                                    .call(
                                        &conn,
                                        "execute",
                                        Args::new([query.clone(), params.clone()]),
                                    )
                                    .await?,
                                "fetchone",
                                Args::default(),
                            )
                            .await?
                            .is_none()),
                )));
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.look_up("sqlite3:Error").await?).await? {
                let exc = Val::from(error_6.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.gateway.hosted_rooms:RoomProbeUnavailableError",
                            Args::new([unavailable.clone()]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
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

/// `persistence.sqlite.gateway.hosted_rooms:_group_chat_rooms`
fn group_chat_rooms(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let since = locals.take("since");
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:table_exists",
                    Args::new([conn.clone(), text("hosted_rooms")]),
                )
                .await?,
            )
            .await?)
        {
            return world
                .look_up("persistence.sqlite.gateway.hosted_rooms:_NO_GROUP_CHATS")
                .await;
        }
        let missing = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &Val::tuple([text("hosted_room_events"), text("hosted_room_links")]),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let name = thing_3;
                if !(!(world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite.gateway.hosted_rooms:table_exists",
                            Args::new([conn.clone(), name.clone()]),
                        )
                        .await?,
                    )
                    .await?))
                {
                    continue;
                }
                all_1.push(name.clone());
            }
            all_1
        });
        if world.is_true(&missing).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:PermanentStoreError",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("the store has hosted_rooms but no ");
                        shown_4 += &shown(
                            world,
                            &world
                                .call(&text(" or "), "join", Args::new([missing.clone()]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_4.push_str(" table");
                        Val::from(shown_4)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let rooms = call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(
                    world,
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                world
                                    .look_up(
                                        "persistence.sqlite.gateway.hosted_rooms:_GROUP_CHAT_ROOMS",
                                    )
                                    .await?,
                                {
                                    let new_8 = NewDict::default();
                                    new_8.put(text("since"), since.clone());
                                    new_8.done()
                                },
                            ]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let [part_9, part_10, part_11, part_12, part_13] =
                        unpack(world, &thing_7).await?;
                    let room_id = part_9;
                    let disbanded = part_10;
                    let active = part_11;
                    let created = part_12;
                    let linked = part_13;
                    all_5.push(
                        call(
                            world,
                            "persistence.sqlite.gateway.hosted_rooms:GroupChatRoom",
                            Args::new([
                                room_id.clone(),
                                call(world, "builtins:bool", Args::new([disbanded.clone()]))
                                    .await?,
                                call(world, "builtins:bool", Args::new([active.clone()])).await?,
                                call(world, "builtins:bool", Args::new([created.clone()])).await?,
                                call(world, "builtins:bool", Args::new([linked.clone()])).await?,
                            ]),
                        )
                        .await?,
                    );
                }
                all_5
            })]),
        )
        .await?;
        let mut retired = call(world, "builtins:frozenset", Args::default()).await?;
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:table_exists",
                    Args::new([conn.clone(), text("hosted_room_retired_ids")]),
                )
                .await?,
            )
            .await?
        {
            retired = call(
                world,
                "builtins:frozenset",
                Args::new([list({
                    let mut all_14 = Vec::new();
                    let mut each_15 = Each::of(
                        world,
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([text("SELECT room_id FROM hosted_room_retired_ids")]),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_16) = each_15.next(world).await? {
                        let row = thing_16;
                        all_14.push(item(world, &row, &Val::Int(0)).await?);
                    }
                    all_14
                })]),
            )
            .await?;
        }
        call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:GroupChatRooms",
            Args::new([rooms.clone(), retired.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_disband_replay`
fn disband_replay(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let room = locals.take("room");
        if room.is_none() {
            let retired = world.call(&world.call(&conn, "execute", Args::new([text("SELECT retired_at FROM hosted_room_retired_ids WHERE room_id=?"), Val::tuple([room_id.clone()])])).await?, "fetchone", Args::default()).await?;
            if retired.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:RoomNotFoundError",
                        Args::new([text("hosted room not found")]),
                    )
                    .await?,
                )
                .await);
            }
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(text("room_id"), room_id.clone());
                new_1.put(
                    text("disbanded_at"),
                    call(
                        world,
                        "builtins:float",
                        Args::new([item(world, &retired, &text("retired_at")).await?]),
                    )
                    .await?,
                );
                new_1.put(text("idempotent"), Val::Bool(true));
                new_1.put(text("history_expired"), Val::Bool(true));
                new_1.done()
            });
        }
        if item(world, &room, &text("disbanded_at")).await?.is_none() {
            return Ok(Val::None);
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    world
                        .look_up("persistence.sqlite.gateway.hosted_rooms:_INSERT_RETIRED")
                        .await?,
                    Val::tuple([
                        room_id.clone(),
                        call(
                            world,
                            "builtins:float",
                            Args::new([item(world, &room, &text("disbanded_at")).await?]),
                        )
                        .await?,
                    ]),
                ]),
            )
            .await?;
        let event = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_load_event",
            Args::new([conn.clone(), room_id.clone(), text("system:room-disbanded")]),
        )
        .await?;
        Ok({
            let new_2 = NewDict::default();
            new_2.put(text("room_id"), room_id.clone());
            new_2.put(
                text("disbanded_at"),
                call(
                    world,
                    "builtins:float",
                    Args::new([item(world, &room, &text("disbanded_at")).await?]),
                )
                .await?,
            );
            new_2.put(text("idempotent"), Val::Bool(true));
            new_2
                .all(
                    &if !event.is_none() {
                        {
                            let new_3 = NewDict::default();
                            new_3.put(
                                text("event"),
                                call(
                                    world,
                                    "persistence.sqlite.gateway.hosted_rooms:_event_from_row",
                                    Args::new([event.clone()]).with("idempotent", Val::Bool(true)),
                                )
                                .await?,
                            );
                            new_3.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_2.done()
        })
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:read_events_page`
fn read_events_page(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let since_seq = locals.shared("since_seq");
        let limit = locals.take("limit");
        let include_disbanded = locals.take("include_disbanded");
        let room = call(world, "persistence.sqlite.gateway.hosted_rooms:_room_row", Args::new([conn.clone(), text("SELECT next_seq, authority_gateway_id, authority_epoch FROM hosted_rooms\n            WHERE room_id=? AND (disbanded_at IS NULL OR ?)"), Val::tuple([room_id.clone(), call(world, "builtins:int", Args::new([include_disbanded.clone()])).await?]), room_id.clone()])).await?;
        let latest_seq = Shared::of(
            op(
                world,
                Op::Sub,
                &call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &room, &text("next_seq")).await?]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?,
        );
        let authority = Shared::of({
            let new_1 = NewDict::default();
            new_1.put(
                text("gateway_id"),
                call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &room, &text("authority_gateway_id")).await?]),
                )
                .await?,
            );
            new_1.put(
                text("epoch"),
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &room, &text("authority_epoch")).await?]),
                )
                .await?,
            );
            new_1.done()
        });
        if ordered(
            world,
            &since_seq.get(),
            &latest_seq.get(),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:HostedRoomError",
                    Args::new([text("since_seq is ahead of the hosted room log")]),
                )
                .await?,
            )
            .await);
        }
        let rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("WITH candidates AS (\n               SELECT ");
shown_2 += &shown(world, &world.look_up("persistence.sqlite.gateway.hosted_rooms:_EVENT_COLUMNS").await?, ' ', "").await?;
shown_2.push_str(",\n                      SUM(\n                          LENGTH(CAST(event_id AS BLOB)) +\n                          LENGTH(CAST(kind AS BLOB)) +\n                          LENGTH(CAST(actor_json AS BLOB)) +\n                          LENGTH(CAST(payload_json AS BLOB))\n                      ) OVER (ORDER BY seq ASC) AS cumulative_bytes\n                 FROM hosted_room_events\n                WHERE room_id=? AND seq>?\n                ORDER BY seq ASC LIMIT ?\n           )\n           SELECT ");
shown_2 += &shown(world, &world.look_up("persistence.sqlite.gateway.hosted_rooms:_EVENT_COLUMNS").await?, ' ', "").await?;
shown_2.push_str("\n             FROM candidates\n            WHERE cumulative_bytes<=?\n            ORDER BY seq ASC");
Val::from(shown_2) }, Val::tuple([room_id.clone(), since_seq.get(), limit.clone(), world.look_up("persistence.sqlite.gateway.hosted_rooms:MAX_LOG_PAGE_BYTES").await?])])).await?, "fetchall", Args::default()).await?;
        let mut events = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &rows).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let row = thing_5;
                all_3.push(
                    call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:_event_from_row",
                        Args::new([row.clone()]),
                    )
                    .await?,
                );
            }
            all_3
        });
        let build_page = Shared::of(world.closure(
            "persistence.sqlite.gateway.hosted_rooms:read_events_page.<locals>.build_page",
            &[],
            read_events_page_build_page,
            vec![Param {
                name: "page_events",
                kind: "",
                default: None,
            }],
            &[
                ("authority", &authority),
                ("latest_seq", &latest_seq),
                ("since_seq", &since_seq),
            ],
        ));
        let fits = world.closure(
            "persistence.sqlite.gateway.hosted_rooms:read_events_page.<locals>.fits",
            &[],
            read_events_page_fits,
            vec![Param {
                name: "page_events",
                kind: "",
                default: None,
            }],
            &[("build_page", &build_page)],
        );
        if world.is_true(&events).await?
            && !(world
                .is_true(
                    &world
                        .call(&fits, "__call__", Args::new([events.clone()]))
                        .await?,
                )
                .await?)
        {
            let [part_6, part_7] = unpack(
                world,
                &Val::tuple([
                    Val::Int(1),
                    call(world, "builtins:len", Args::new([events.clone()])).await?,
                ]),
            )
            .await?;
            let mut low = part_6;
            let mut high = part_7;
            while ordered(world, &low, &high, std::cmp::Ordering::is_lt).await? {
                let middle = op(
                    world,
                    Op::Floor,
                    &op(
                        world,
                        Op::Add,
                        &op(world, Op::Add, &low, &high).await?,
                        &Val::Int(1),
                    )
                    .await?,
                    &Val::Int(2),
                )
                .await?;
                let [part_8, part_9] = unpack(
                    world,
                    &if world
                        .is_true(
                            &world
                                .call(
                                    &fits,
                                    "__call__",
                                    Args::new([item(
                                        world,
                                        &events,
                                        &slice(world, Val::None, middle.clone(), Val::None).await?,
                                    )
                                    .await?]),
                                )
                                .await?,
                        )
                        .await?
                    {
                        Val::tuple([middle.clone(), high.clone()])
                    } else {
                        Val::tuple([
                            low.clone(),
                            op(world, Op::Sub, &middle, &Val::Int(1)).await?,
                        ])
                    },
                )
                .await?;
                low = part_8;
                high = part_9;
            }
            events = item(
                world,
                &events,
                &slice(world, Val::None, low.clone(), Val::None).await?,
            )
            .await?;
            if !(world
                .is_true(
                    &world
                        .call(&fits, "__call__", Args::new([events.clone()]))
                        .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:HostedRoomError",
                        Args::new([text("hosted room event exceeds replay page limit")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        world
            .call(&build_page.get(), "__call__", Args::new([events.clone()]))
            .await
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:read_events_page.<locals>.build_page`
fn read_events_page_build_page(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let page_events = locals.take("page_events");
        let authority = locals.shared("authority");
        let latest_seq = locals.shared("latest_seq");
        let since_seq = locals.shared("since_seq");
        let cursor = if world.is_true(&page_events).await? {
            item(
                world,
                &item(world, &page_events, &Val::Int(-1)).await?,
                &text("seq"),
            )
            .await?
        } else {
            since_seq.get()
        };
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("events"), page_events.clone());
            new_1.put(text("cursor"), cursor.clone());
            new_1.put(text("latest_seq"), latest_seq.get());
            new_1.put(
                text("has_more"),
                Val::Bool(
                    ordered(world, &cursor, &latest_seq.get(), std::cmp::Ordering::is_lt).await?,
                ),
            );
            new_1.put(text("authority"), authority.get());
            new_1.done()
        })
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:read_events_page.<locals>.fits`
fn read_events_page_fits(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let page_events = locals.take("page_events");
        let build_page = locals.shared("build_page");
        let page_json = call(
            world,
            "json:dumps",
            Args::new([world
                .call(
                    &build_page.get(),
                    "__call__",
                    Args::new([page_events.clone()]),
                )
                .await?])
            .with("ensure_ascii", Val::Bool(false))
            .with("separators", Val::tuple([text(","), text(":")])),
        )
        .await?;
        Ok(Val::Bool(
            ordered(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:utf8_len",
                    Args::new([page_json.clone()]),
                )
                .await?,
                &world
                    .look_up("persistence.sqlite.gateway.hosted_rooms:MAX_LOG_PAGE_BYTES")
                    .await?,
                std::cmp::Ordering::is_le,
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_claim_owner_locked`
fn claim_owner_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.take("epoch");
        let room_id = locals.take("room_id");
        let actor = locals.take("actor");
        let rule = locals.take("rule");
        let create = locals.take("create");
        if !(world
            .is_instance(&actor, &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&actor).await?
            || !(world
                .is_instance(&room_id, &world.name("builtins:str")?)
                .await?)
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([room_id.clone()])).await?,
                &Val::Int(128),
                std::cmp::Ordering::is_gt,
            )
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("persistence.sqlite.gateway.hosted_rooms:IDENTIFIER_RE")
                                .await?,
                            "fullmatch",
                            Args::new([room_id.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_epoch",
            Args::new([conn.clone(), epoch.clone()]),
        )
        .await?;
        let key = op(
            world,
            Op::Add,
            &world
                .look_up("persistence.sqlite.gateway.hosted_rooms:OWNER_PREFIX")
                .await?,
            &room_id,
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
        if row.is_none() && world.is_true(&create).await? {
            let historical = world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM hosted_rooms WHERE room_id=? UNION ALL SELECT 1 FROM hosted_room_retired_ids WHERE room_id=?"), Val::tuple([room_id.clone(), room_id.clone()])])).await?, "fetchone", Args::default()).await?;
            if historical.is_none() {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("INSERT INTO state_meta(key,value) VALUES(?,?)"),
                            Val::tuple([key.clone(), actor.clone()]),
                        ]),
                    )
                    .await?;
                return Ok(Val::None);
            }
        }
        if row.is_none()
            || !(world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:same_owner",
                        Args::new([
                            item(world, &row, &Val::Int(0)).await?,
                            actor.clone(),
                            rule.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_member_homes_key`
fn member_homes_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let room_id = locals.take("room_id");
        let member_id = locals.take("member_id");
        op(
            world,
            Op::Add,
            &world
                .look_up("persistence.sqlite.gateway.hosted_rooms:MEMBER_HOMES_PREFIX")
                .await?,
            &call(
                world,
                "json:dumps",
                Args::new([list(vec![room_id.clone(), member_id.clone()])])
                    .with("separators", Val::tuple([text(","), text(":")])),
            )
            .await?,
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_attempt_home_key`
fn attempt_home_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let room_id = locals.take("room_id");
        let member_id = locals.take("member_id");
        let task_id = locals.take("task_id");
        let generation = locals.take("generation");
        op(
            world,
            Op::Add,
            &world
                .look_up("persistence.sqlite.gateway.hosted_rooms:MEMBER_HOMES_PREFIX")
                .await?,
            &call(
                world,
                "json:dumps",
                Args::new([list(vec![
                    room_id.clone(),
                    member_id.clone(),
                    task_id.clone(),
                    call(world, "builtins:int", Args::new([generation.clone()])).await?,
                ])])
                .with("separators", Val::tuple([text(","), text(":")])),
            )
            .await?,
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_attempt_homes`
fn attempt_homes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let member_id = locals.take("member_id");
        let statuses = locals.take("statuses");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &world
                            .look_up("persistence.sqlite.gateway.hosted_rooms:MEMBER_HOMES_PREFIX")
                            .await?,
                        &item(
                            world,
                            &call(
                                world,
                                "json:dumps",
                                Args::new([list(vec![room_id.clone(), member_id.clone()])])
                                    .with("separators", Val::tuple([text(","), text(":")])),
                            )
                            .await?,
                            &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                        )
                        .await?,
                    )
                    .await?,
                    &text(","),
                )
                .await?,
                NewDict::default().done(),
            ]),
        )
        .await?;
        let prefix = part_1;
        let found = part_2;
        let tasks = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:table_exists",
            Args::new([conn.clone(), text("hosted_room_driver_tasks")]),
        )
        .await?;
        let mut each_3 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT key, value FROM state_meta WHERE substr(key, 1, length(?))=?"), Val::tuple([prefix.clone(), prefix.clone()])])).await?, "fetchall", Args::default()).await?).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let key = part_5;
            let home = part_6;
            let [part_7, part_8] = unpack(world, &item(world, &call(world, "json:loads", Args::new([item(world, &key, &slice(world, call(world, "builtins:len", Args::new([world.look_up("persistence.sqlite.gateway.hosted_rooms:MEMBER_HOMES_PREFIX").await?])).await?, Val::None, Val::None).await?).await?])).await?, &slice(world, Val::Int(2), Val::None, Val::None).await?).await?).await?;
            let task_id = part_7;
            let generation = part_8;
            let row = if world.is_true(&tasks).await? {
                world.call(&world.call(&conn, "execute", Args::new([text("SELECT status, execution_generation FROM hosted_room_driver_tasks WHERE room_id=? AND task_id=?"), Val::tuple([room_id.clone(), task_id.clone()])])).await?, "fetchone", Args::default()).await?
            } else {
                Val::None
            };
            put_item(
                world,
                &found,
                &key,
                Val::tuple([
                    home.clone(),
                    Val::Bool(
                        !row.is_none()
                            && (contains(
                                world,
                                &statuses,
                                &item(world, &row, &Val::Int(0)).await?,
                            )
                            .await?)
                            && (equal(world, &item(world, &row, &Val::Int(1)).await?, &generation)
                                .await?),
                    ),
                ]),
            )
            .await?;
        }
        Ok(found.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_forget_room_member_homes_locked`
fn forget_room_member_homes_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:table_exists",
                    Args::new([conn.clone(), text("state_meta")]),
                )
                .await?,
            )
            .await?
        {
            let prefix = op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &world
                        .look_up("persistence.sqlite.gateway.hosted_rooms:MEMBER_HOMES_PREFIX")
                        .await?,
                    &item(
                        world,
                        &call(
                            world,
                            "json:dumps",
                            Args::new([list(vec![room_id.clone()])])
                                .with("separators", Val::tuple([text(","), text(":")])),
                        )
                        .await?,
                        &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                    )
                    .await?,
                )
                .await?,
                &text(","),
            )
            .await?;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("DELETE FROM state_meta WHERE substr(key, 1, length(?))=?"),
                        Val::tuple([prefix.clone(), prefix.clone()]),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_member_authorized_locked`
fn member_authorized_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let guard = locals.take("guard");
        let operation = locals.take("operation");
        let task_from_row = world
            .look_up("persistence.sqlite.gateway.hosted_room_driver:_task_from_row")
            .await?;
        let owned = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([op(
                                world,
                                Op::Add,
                                &world
                                    .look_up("persistence.sqlite.gateway.hosted_rooms:OWNER_PREFIX")
                                    .await?,
                                &world.get(&guard, "room_id").await?,
                            )
                            .await?]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if owned.is_none()
            || (!equal(
                world,
                &item(world, &owned, &Val::Int(0)).await?,
                &world.get(&guard, "owner").await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut stored = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM hosted_rooms WHERE room_id=?"),
                            Val::tuple([world.get(&guard, "room_id").await?]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if stored.is_none() || (!item(world, &stored, &text("disbanded_at")).await?.is_none()) {
            return Ok(Val::Bool(false));
        }
        let room = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_room_from_row",
            Args::new([stored.clone()]),
        )
        .await?;
        if !equal(
            world,
            &Val::tuple([
                item(world, &room, &text("authority_gateway_id")).await?,
                item(world, &room, &text("authority_epoch")).await?,
            ]),
            &Val::tuple([
                world.get(&guard, "gateway_id").await?,
                world.get(&guard, "authority_epoch").await?,
            ]),
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let members = item(world, &room, &text("members")).await?;
        if !({
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &members).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let m = thing_4;
                if (equal(
                    world,
                    &world
                        .call(&m, "get", Args::new([text("member_id")]))
                        .await?,
                    &world.get(&guard, "member_id").await?,
                )
                .await?)
                    && (equal(
                        world,
                        &world.call(&m, "get", Args::new([text("profile")])).await?,
                        &world.get(&guard, "profile").await?,
                    )
                    .await?)
                    && ((world
                        .call(&m, "get", Args::new([text("target")]))
                        .await?
                        .is_none())
                        || (world
                            .is_instance(
                                &world.call(&m, "get", Args::new([text("target")])).await?,
                                &world.name("builtins:dict")?,
                            )
                            .await?
                            && (equal(
                                world,
                                &world
                                    .call(
                                        &item(world, &m, &text("target")).await?,
                                        "get",
                                        Args::new([text("kind"), text("local")]),
                                    )
                                    .await?,
                                &text("local"),
                            )
                            .await?)))
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }) {
            return Ok(Val::Bool(false));
        }
        if !(world
            .is_true(&world.get(&guard, "home_current").await?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if !world.get(&guard, "task").await?.is_none() {
            stored = world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM hosted_room_driver_tasks WHERE room_id=? AND task_id=?"), Val::tuple([world.get(&guard, "room_id").await?, world.get(&guard, "task.task_id").await?])])).await?, "fetchone", Args::default()).await?;
            if stored.is_none() {
                return Ok(Val::Bool(false));
            }
            let current = world
                .call(&task_from_row, "__call__", Args::new([stored.clone()]))
                .await?;
            return Ok(Val::Bool(
                (equal(
                    world,
                    &item(world, &current, &text("identity")).await?,
                    &world.get(&guard, "task").await?,
                )
                .await?)
                    && (equal(
                        world,
                        &item(world, &current, &text("execution_generation")).await?,
                        &world.get(&guard, "generation").await?,
                    )
                    .await?)
                    && (equal(
                        world,
                        &world
                            .call(
                                &item(world, &current, &text("payload")).await?,
                                "get",
                                Args::new([text("target_profile")]),
                            )
                            .await?,
                        &world.get(&guard, "profile").await?,
                    )
                    .await?)
                    && (equal(
                        world,
                        &world
                            .call(
                                &item(world, &current, &text("payload")).await?,
                                "get",
                                Args::new([
                                    text("target_member_id"),
                                    world.get(&guard, "profile").await?,
                                ]),
                            )
                            .await?,
                        &world.get(&guard, "member_id").await?,
                    )
                    .await?)
                    && (contains(
                        world,
                        &if contains(
                            world,
                            &set(world, vec![text("submit"), text("execute")]).await?,
                            &operation,
                        )
                        .await?
                        {
                            set(world, vec![text("running")]).await?
                        } else {
                            set(world, vec![text("running"), text("stopping")]).await?
                        },
                        &item(world, &current, &text("status")).await?,
                    )
                    .await?),
            ));
        }
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_ensure_handoff_table`
fn ensure_handoff_table(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        world
            .call(
                &conn,
                "execute",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("CREATE TABLE IF NOT EXISTS ");
                    shown_1 += &shown(
                        world,
                        &world
                            .look_up("persistence.sqlite.gateway.hosted_rooms:HANDOFF_TABLE")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(" (room_id TEXT PRIMARY KEY, handed_at REAL NOT NULL)");
                    Val::from(shown_1)
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_fenced_room_ids`
fn fenced_room_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let handoff_gateway_id = locals.take("handoff_gateway_id");
        call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_ensure_handoff_table",
            Args::new([conn.clone()]),
        )
        .await?;
        call(world, "builtins:frozenset", Args::new([list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.call(&conn, "execute", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("SELECT room_id FROM hosted_rooms WHERE authority_gateway_id=? AND disbanded_at IS NULL AND room_id NOT IN (SELECT room_id FROM ");
shown_4 += &shown(world, &world.look_up("persistence.sqlite.gateway.hosted_rooms:HANDOFF_TABLE").await?, ' ', "").await?;
shown_4.push_str(")");
Val::from(shown_4) }, Val::tuple([handoff_gateway_id.clone()])])).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let row = thing_3;
all_1.push(call(world, "builtins:str", Args::new([item(world, &row, &Val::Int(0)).await?])).await?);
}
all_1 })])).await
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_record_handoff`
fn record_handoff(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_ids = locals.take("room_ids");
        let now = locals.take("now");
        call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_ensure_handoff_table",
            Args::new([conn.clone()]),
        )
        .await?;
        world
            .call(
                &conn,
                "executemany",
                Args::new([
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("INSERT OR IGNORE INTO ");
                        shown_1 += &shown(
                            world,
                            &world
                                .look_up("persistence.sqlite.gateway.hosted_rooms:HANDOFF_TABLE")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(" (room_id, handed_at) VALUES (?, ?)");
                        Val::from(shown_1)
                    },
                    list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(
                            world,
                            &call(world, "builtins:sorted", Args::new([room_ids.clone()])).await?,
                        )
                        .await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let room_id = thing_4;
                            all_2.push(Val::tuple([room_id.clone(), now.clone()]));
                        }
                        all_2
                    }),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_handed_room_ids`
fn handed_room_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let handoff_gateway_id = locals.take("handoff_gateway_id");
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text(
                                    "SELECT room_id FROM hosted_rooms WHERE authority_gateway_id=?",
                                ),
                                Val::tuple([handoff_gateway_id.clone()]),
                            ]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let row = thing_3;
                    all_1.push(
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &row, &Val::Int(0)).await?]),
                        )
                        .await?,
                    );
                }
                all_1
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_claim`
fn claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let local_id = locals.take("local_id");
        let handoff_id = locals.take("handoff_id");
        let owner = locals.take("owner");
        let now = locals.take("now");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT authority_epoch, next_seq FROM hosted_rooms WHERE room_id=?"), Val::tuple([room_id.clone()])])).await?, "fetchone", Args::default()).await?;
        if row.is_none() {
            return Ok(Val::None);
        }
        let epoch = op(
            world,
            Op::Add,
            &call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &text("authority_epoch")).await?]),
            )
            .await?,
            &Val::Int(1),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_append_control_event",
            Args::new([
                conn.clone(),
                room_id.clone(),
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &text("next_seq")).await?]),
                )
                .await?,
                epoch.clone(),
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:_control_event",
                    Args::new([text("claimed"), epoch.clone(), {
                        let new_1 = NewDict::default();
                        new_1.put(text("previous_gateway_id"), handoff_id.clone());
                        new_1.put(text("authority_gateway_id"), local_id.clone());
                        new_1.put(text("authority_epoch"), epoch.clone());
                        new_1.done()
                    }]),
                )
                .await?,
                now.clone(),
            ]),
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("UPDATE hosted_rooms SET authority_gateway_id=?, authority_epoch=?, next_seq=next_seq+1,\n                 revision=revision+1, updated_at=? WHERE room_id=?"), Val::tuple([local_id.clone(), epoch.clone(), now.clone(), room_id.clone()])])).await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("INSERT OR IGNORE INTO state_meta(key, value) VALUES (?, ?)"),
                    Val::tuple([
                        op(
                            world,
                            Op::Add,
                            &world
                                .look_up("persistence.sqlite.gateway.hosted_rooms:OWNER_PREFIX")
                                .await?,
                            &room_id,
                        )
                        .await?,
                        owner.clone(),
                    ]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:_import_fenced_rooms`
fn import_fenced_rooms(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let source = locals.take("source");
        let epoch = locals.take("epoch");
        let room_ids = locals.take("room_ids");
        let owner = locals.take("owner");
        let local_gateway_id = locals.take("local_gateway_id");
        let handoff_gateway_id = locals.take("handoff_gateway_id");
        let now = locals.take("now");
        if !epoch.is_none() {
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_epoch",
                Args::new([conn.clone(), epoch.clone()]),
            )
            .await?;
        }
        let known = set(world, { let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT room_id FROM hosted_rooms UNION SELECT room_id FROM hosted_room_retired_ids")])).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let row = thing_3;
all_1.push(call(world, "builtins:str", Args::new([item(world, &row, &Val::Int(0)).await?])).await?);
}
all_1 }).await?;
        let missing = call(
            world,
            "builtins:frozenset",
            Args::new([op(
                world,
                Op::Sub,
                &call(world, "builtins:set", Args::new([room_ids.clone()])).await?,
                &known,
            )
            .await?]),
        )
        .await?;
        let copied = if world.is_true(&missing).await? {
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_copy_rows",
                Args::new([conn.clone(), source.clone()]).with("only", missing.clone()),
            )
            .await?
        } else {
            Val::Int(0)
        };
        let mut each_4 = Each::of(
            world,
            &call(world, "builtins:sorted", Args::new([missing.clone()])).await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let room_id = thing_5;
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_claim",
                Args::new([
                    conn.clone(),
                    room_id.clone(),
                    local_gateway_id.clone(),
                    handoff_gateway_id.clone(),
                    owner.clone(),
                    now.clone(),
                ]),
            )
            .await?;
        }
        Ok(copied.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.__init__`
fn sqlite_hosted_room_repository_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = locals.take("store");
        world.set(&this, "_store", store.clone()).await?;
        world
            .set(
                &this,
                "_files",
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:HostedFiles",
                    Args::new([
                        store.clone(),
                        Val::tuple([world
                            .look_up("persistence.sqlite.gateway.hosted_rooms:ROOMS_STEP")
                            .await?]),
                    ]),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.claim_owner`
fn sqlite_hosted_room_repository_claim_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.shared("epoch");
        let room_id = locals.shared("room_id");
        let actor = locals.shared("actor");
        let owner = locals.shared("owner");
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
world.call(&world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?, "_execute_write", Args::new([world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.claim_owner.<locals>.<lambda>", &[], sqlite_hosted_room_repository_claim_owner_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("actor", &actor), ("epoch", &epoch), ("owner", &owner), ("room_id", &room_id)])])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.claim_owner.<locals>.<lambda>`
fn sqlite_hosted_room_repository_claim_owner_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let actor = locals.shared("actor");
        let epoch = locals.shared("epoch");
        let owner = locals.shared("owner");
        let room_id = locals.shared("room_id");
        Ok(call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_claim_owner_locked",
            Args::new([
                conn.clone(),
                epoch.get(),
                room_id.get(),
                actor.get(),
                owner.get(),
            ])
            .with("create", Val::Bool(false)),
        )
        .await?)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.bind_transport`
fn sqlite_hosted_room_repository_bind_transport(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.shared("epoch");
        let session_id = locals.take("session_id");
        let binding = locals.shared("binding");
        let key = Shared::of(
            op(
                world,
                Op::Add,
                &world
                    .look_up("persistence.sqlite.gateway.hosted_rooms:TRANSPORT_PREFIX")
                    .await?,
                &session_id,
            )
            .await?,
        );
        let persist = world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.bind_transport.<locals>.persist", &[], sqlite_hosted_room_repository_bind_transport_persist, vec![Param { name: "conn", kind: "", default: None }], &[("binding", &binding), ("epoch", &epoch), ("key", &key)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?,
                    "_execute_write",
                    Args::new([persist.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.bind_transport.<locals>.persist`
fn sqlite_hosted_room_repository_bind_transport_persist(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let binding = locals.shared("binding");
        let epoch = locals.shared("epoch");
        let key = locals.shared("key");
        call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let old = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([key.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if !old.is_none()
            && (!equal(
                world,
                &item(world, &old, &Val::Int(0)).await?,
                &binding.get(),
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:AuthorityRefusal",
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
                    text("INSERT OR IGNORE INTO state_meta(key,value) VALUES(?,?)"),
                    Val::tuple([key.get(), binding.get()]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.label_room_session`
fn sqlite_hosted_room_repository_label_room_session(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.shared("epoch");
        let session_id = locals.shared("session_id");
        let title = locals.shared("title");
        let label = world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.label_room_session.<locals>.label", &[], sqlite_hosted_room_repository_label_room_session_label, vec![Param { name: "conn", kind: "", default: None }], &[("epoch", &epoch), ("session_id", &session_id), ("title", &title)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?,
                    "_execute_write",
                    Args::new([label.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.label_room_session.<locals>.label`
fn sqlite_hosted_room_repository_label_room_session_label(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.shared("epoch");
        let session_id = locals.shared("session_id");
        let title = locals.shared("title");
        call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let mut done_1 = block(async {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("UPDATE sessions SET title=?, hidden=1 WHERE id=?"),
                        Val::tuple([title.get(), session_id.get()]),
                    ]),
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
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    let holder = world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([
                                        text("SELECT id FROM sessions WHERE title=? AND id!=?"),
                                        Val::tuple([title.get(), session_id.get()]),
                                    ]),
                                )
                                .await?,
                            "fetchone",
                            Args::default(),
                        )
                        .await?;
                    if holder.is_none() {
                        return Err(error_2.clone());
                    }
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.gateway.hosted_rooms:TitleConflict",
                            Args::new([
                                title.get(),
                                call(
                                    world,
                                    "persistence.sqlite.gateway.hosted_rooms:SessionId",
                                    Args::new([item(world, &holder, &Val::Int(0)).await?]),
                                )
                                .await?,
                            ]),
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
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.ensure_room_member_session`
fn sqlite_hosted_room_repository_ensure_room_member_session(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.shared("session_id");
        let title = locals.shared("title");
        let atomic = world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.ensure_room_member_session.<locals>.atomic", &[], sqlite_hosted_room_repository_ensure_room_member_session_atomic, vec![Param { name: "conn", kind: "", default: None }], &[("session_id", &session_id), ("title", &title)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?,
                        "_execute_write",
                        Args::new([atomic.clone()]),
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

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.ensure_room_member_session.<locals>.atomic`
fn sqlite_hosted_room_repository_ensure_room_member_session_atomic(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.shared("session_id");
        let title = locals.shared("title");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT id, title, source FROM sessions WHERE id=?"),
                            Val::tuple([session_id.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if !row.is_none() {
            if (!equal(
                world,
                &item(world, &row, &text("title")).await?,
                &title.get(),
            )
            .await?)
                || (!equal(
                    world,
                    &item(world, &row, &text("source")).await?,
                    &text("bot_room"),
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:HostedRoomRefusal",
                        Args::new([world
                            .look_up(
                                "persistence.sqlite.gateway.hosted_rooms:_ROOM_SESSION_CONFLICT",
                            )
                            .await?]),
                    )
                    .await?,
                )
                .await);
            }
            return Ok(session_id.get());
        }
        let clean_title = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:sanitize_title",
            Args::new([title.get()]),
        )
        .await?;
        let conflict = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT id FROM sessions WHERE title=? AND id!=?"),
                            Val::tuple([clean_title.clone(), session_id.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if world.is_true(&conflict).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:HostedRoomRefusal",
                    Args::new([world
                        .look_up("persistence.sqlite.gateway.hosted_rooms:_ROOM_TITLE_CONFLICT")
                        .await?]),
                )
                .await?,
            )
            .await);
        }
        world.call(&conn, "execute", Args::new([text("INSERT INTO sessions(id, source, title, hidden, started_at) VALUES(?, 'bot_room', ?, 1, ?)"), Val::tuple([session_id.get(), clean_title.clone(), call(world, "time:time", Args::default()).await?])])).await?;
        Ok(session_id.get())
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.record_member_home`
fn sqlite_hosted_room_repository_record_member_home(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let room_id = locals.take("room_id");
        let member_id = locals.take("member_id");
        let home = locals.shared("home");
        let key = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_member_homes_key",
                Args::new([room_id.clone(), member_id.clone()]),
            )
            .await?,
        );
        let write = world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.record_member_home.<locals>.write", &[], sqlite_hosted_room_repository_record_member_home_write, vec![Param { name: "conn", kind: "", default: None }], &[("home", &home), ("key", &key)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?,
                    "_execute_write",
                    Args::new([write.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.record_member_home.<locals>.write`
fn sqlite_hosted_room_repository_record_member_home_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let home = locals.shared("home");
        let key = locals.shared("key");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([key.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        let homes = if !row.is_none() {
            call(
                world,
                "json:loads",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            list(vec![])
        };
        if !contains(world, &homes, &home.get()).await? {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("INSERT OR REPLACE INTO state_meta(key,value) VALUES(?,?)"),
                        Val::tuple([
                            key.get(),
                            call(
                                world,
                                "json:dumps",
                                Args::new([list({
                                    let mut all_1 = Vec::new();
                                    all_1.extend(world.items(&homes).await?);
                                    all_1.push(home.get());
                                    all_1
                                })]),
                            )
                            .await?,
                        ]),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.record_attempt_home`
fn sqlite_hosted_room_repository_record_attempt_home(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let room_id = locals.shared("room_id");
        let member_id = locals.shared("member_id");
        let task_id = locals.take("task_id");
        let generation = locals.take("generation");
        let home = locals.shared("home");
        let key = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_attempt_home_key",
                Args::new([
                    room_id.get(),
                    member_id.get(),
                    task_id.clone(),
                    generation.clone(),
                ]),
            )
            .await?,
        );
        let write = world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.record_attempt_home.<locals>.write", &[], sqlite_hosted_room_repository_record_attempt_home_write, vec![Param { name: "conn", kind: "", default: None }], &[("home", &home), ("key", &key), ("member_id", &member_id), ("room_id", &room_id)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?,
                    "_execute_write",
                    Args::new([write.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.record_attempt_home.<locals>.write`
fn sqlite_hosted_room_repository_record_attempt_home_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let home = locals.shared("home");
        let key = locals.shared("key");
        let member_id = locals.shared("member_id");
        let room_id = locals.shared("room_id");
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:_attempt_homes",
                        Args::new([conn.clone(), room_id.get(), member_id.get()]),
                    )
                    .await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let old = part_3;
            let [part_5, part_6] = unpack(world, &part_4).await?;
            let _home = part_5;
            let live = part_6;
            if !world.is_true(&live).await? && (!equal(world, &old, &key.get()).await?) {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("DELETE FROM state_meta WHERE key=?"),
                            Val::tuple([old.clone()]),
                        ]),
                    )
                    .await?;
            }
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("INSERT OR IGNORE INTO state_meta(key,value) VALUES(?,?)"),
                    Val::tuple([key.get(), home.get()]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.create_room`
fn sqlite_hosted_room_repository_create_room(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let name = locals.shared("name");
        let members = locals.take("members");
        let authority_gateway_id = locals.shared("authority_gateway_id");
        let owner = locals.shared("owner");
        let now = locals.shared("now");
        room_id.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_room_id",
                Args::new([room_id.get()]),
            )
            .await?,
        );
        name.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_validate_room_name",
                Args::new([name.get()]),
            )
            .await?,
        );
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_validate_members",
                Args::new([members.clone()]),
            )
            .await?,
        )
        .await?;
        let normalized_members = Shared::of(part_1);
        let members_json = Shared::of(part_2);
        authority_gateway_id.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_actor_id",
                Args::new([authority_gateway_id.get(), text("authority_gateway_id")]),
            )
            .await?,
        );
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_now",
                Args::new([now.get()]),
            )
            .await?,
        );
        if !owner.get().is_none() && (!equal(world, &placement, &text("profile")).await?) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("an owner claim requires placement='profile'")]),
                )
                .await?,
            )
            .await);
        }
        let write = world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.create_room.<locals>.write", &[], sqlite_hosted_room_repository_create_room_write, vec![Param { name: "conn", kind: "", default: None }], &[("authority_gateway_id", &authority_gateway_id), ("members_json", &members_json), ("name", &name), ("normalized_members", &normalized_members), ("now", &now), ("owner", &owner), ("room_id", &room_id)]);
        let scope_3 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_write",
                        Args::new([placement.clone(), write.clone()])
                            .with("immediate", Val::Bool(true)),
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.create_room.<locals>.write`
fn sqlite_hosted_room_repository_create_room_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let authority_gateway_id = locals.shared("authority_gateway_id");
        let members_json = locals.shared("members_json");
        let name = locals.shared("name");
        let normalized_members = locals.shared("normalized_members");
        let now = locals.shared("now");
        let owner = locals.shared("owner");
        let room_id = locals.shared("room_id");
        if !owner.get().is_none() {
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_claim_owner_locked",
                Args::new([
                    conn.clone(),
                    world.get(&owner.get(), "epoch").await?,
                    room_id.get(),
                    world.get(&owner.get(), "actor").await?,
                    world.get(&owner.get(), "rule").await?,
                ])
                .with("create", Val::Bool(true)),
            )
            .await?;
        }
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:_is_retired",
                    Args::new([conn.clone(), room_id.get()]),
                )
                .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:RoomConflictError",
                    Args::new([text("room_id belongs to a disbanded room")]),
                )
                .await?,
            )
            .await);
        }
        let existing = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.gateway.hosted_rooms:_SELECT_ROOM_WITH_BYTES").await?, Val::tuple([room_id.get()])])).await?, "fetchone", Args::default()).await?;
        if !existing.is_none() {
            if !item(world, &existing, &text("disbanded_at"))
                .await?
                .is_none()
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:RoomConflictError",
                        Args::new([text("room_id belongs to a disbanded room")]),
                    )
                    .await?,
                )
                .await);
            }
            let legacy_adoption = Val::Bool(
                (equal(
                    world,
                    &item(world, &existing, &text("authority_gateway_id")).await?,
                    &text("legacy"),
                )
                .await?)
                    && (!equal(world, &authority_gateway_id.get(), &text("legacy")).await?),
            );
            let members_match = {
                let first_2 = Val::Bool(
                    equal(
                        world,
                        &item(world, &existing, &text("members_json")).await?,
                        &members_json.get(),
                    )
                    .await?,
                );
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    {
                        let first_1 = legacy_adoption.clone();
                        if world.is_true(&first_1).await? {
                            call(
                                world,
                                "persistence.sqlite.gateway.hosted_rooms:_legacy_members_match",
                                Args::new([
                                    item(world, &existing, &text("members_json")).await?,
                                    normalized_members.get(),
                                ]),
                            )
                            .await?
                        } else {
                            first_1
                        }
                    }
                }
            };
            if (!equal(
                world,
                &item(world, &existing, &text("name")).await?,
                &name.get(),
            )
            .await?)
                || !world.is_true(&members_match).await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:RoomConflictError",
                        Args::new([text("room_id already exists with different state")]),
                    )
                    .await?,
                )
                .await);
            }
            if world.is_true(&legacy_adoption).await? {
                return call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:_adopt_legacy_room",
                    Args::new([conn.clone(), existing.clone()])
                        .with("room_id", room_id.get())
                        .with("members_json", members_json.get())
                        .with("authority_gateway_id", authority_gateway_id.get())
                        .with("now", now.get()),
                )
                .await;
            }
            if !equal(
                world,
                &item(world, &existing, &text("authority_gateway_id")).await?,
                &authority_gateway_id.get(),
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:RoomConflictError",
                        Args::new([text("room_id already belongs to a different authority")]),
                    )
                    .await?,
                )
                .await);
            }
            return call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_room_from_row",
                Args::new([existing.clone()]).with("idempotent", Val::Bool(true)),
            )
            .await;
        }
        let active = item(
            world,
            &world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([text(
                                "SELECT COUNT(*) FROM hosted_rooms WHERE disbanded_at IS NULL",
                            )]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?,
            &Val::Int(0),
        )
        .await?;
        if ordered(
            world,
            &call(world, "builtins:int", Args::new([active.clone()])).await?,
            &world
                .look_up("persistence.sqlite.gateway.hosted_rooms:MAX_ACTIVE_ROOMS")
                .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:HostedRoomError",
                    Args::new([text(
                        "This host has too many active Group Chats. Delete one and try again.",
                    )]),
                )
                .await?,
            )
            .await);
        }
        world.call(&conn, "execute", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("INSERT INTO hosted_rooms (");
shown_3 += &shown(world, &world.look_up("persistence.sqlite.gateway.hosted_rooms:_ROOM_COLUMNS_WITH_BYTES").await?, ' ', "").await?;
shown_3.push_str(")\n                    VALUES (?, ?, ?, ?, 1, 1, 0, 1, ?, ?, NULL)");
Val::from(shown_3) }, Val::tuple([room_id.get(), name.get(), members_json.get(), authority_gateway_id.get(), now.get(), now.get()])])).await?;
        let row = call(world, "persistence.sqlite.gateway.hosted_rooms:_reload", Args::new([conn.clone(), text("SELECT room_id, name, members_json, authority_gateway_id, authority_epoch, revision,\n                    created_at, updated_at FROM hosted_rooms WHERE room_id=?"), Val::tuple([room_id.get()]), text("created room could not be reloaded")])).await?;
        Ok({
            let new_4 = NewDict::default();
            new_4
                .all(
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:_room_from_row",
                        Args::new([row.clone()]),
                    )
                    .await?,
                    world,
                )
                .await?;
            new_4.put(text("members"), normalized_members.get());
            new_4.done()
        })
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.rename_room`
fn sqlite_hosted_room_repository_rename_room(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let event_id = locals.shared("event_id");
        let name = locals.shared("name");
        let now = locals.shared("now");
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_now",
                Args::new([now.get()]),
            )
            .await?,
        );
        let actor_json = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_system_actor_json",
                Args::new([text("room-control")]),
            )
            .await?,
        );
        let payload_json = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_payload_json",
                Args::new([{
                    let new_1 = NewDict::default();
                    new_1.put(text("name"), name.get());
                    new_1.done()
                }]),
            )
            .await?,
        );
        let write = world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.rename_room.<locals>.write", &[], sqlite_hosted_room_repository_rename_room_write, vec![Param { name: "conn", kind: "", default: None }], &[("actor_json", &actor_json), ("event_id", &event_id), ("name", &name), ("now", &now), ("payload_json", &payload_json), ("room_id", &room_id)]);
        let scope_2 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_write",
                        Args::new([placement.clone(), write.clone()])
                            .with("immediate", Val::Bool(true)),
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.rename_room.<locals>.write`
fn sqlite_hosted_room_repository_rename_room_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let actor_json = locals.shared("actor_json");
        let event_id = locals.shared("event_id");
        let name = locals.shared("name");
        let now = locals.shared("now");
        let payload_json = locals.shared("payload_json");
        let room_id = locals.shared("room_id");
        let room = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_room_row",
            Args::new([
                conn.clone(),
                world
                    .look_up("persistence.sqlite.gateway.hosted_rooms:_SELECT_ROOM_WITH_BYTES")
                    .await?,
                Val::tuple([room_id.get()]),
                room_id.get(),
            ]),
        )
        .await?;
        if !item(world, &room, &text("disbanded_at")).await?.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:RoomNotFoundError",
                    Args::new([text("hosted room not found")]),
                )
                .await?,
            )
            .await);
        }
        let existing = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_load_event",
            Args::new([conn.clone(), room_id.get(), event_id.get()]),
        )
        .await?;
        if !existing.is_none() {
            if (!equal(
                world,
                &item(world, &existing, &text("kind")).await?,
                &text("room.renamed"),
            )
            .await?)
                || (!equal(
                    world,
                    &item(world, &existing, &text("payload_json")).await?,
                    &payload_json.get(),
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:EventConflictError",
                        Args::new([text(
                            "event_id already exists with different immutable content",
                        )]),
                    )
                    .await?,
                )
                .await);
            }
            return Ok({
                let new_1 = NewDict::default();
                new_1
                    .all(
                        &call(
                            world,
                            "persistence.sqlite.gateway.hosted_rooms:_room_from_row",
                            Args::new([room.clone()]).with("idempotent", Val::Bool(true)),
                        )
                        .await?,
                        world,
                    )
                    .await?;
                new_1.put(
                    text("event"),
                    call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:_event_from_row",
                        Args::new([existing.clone()]).with("idempotent", Val::Bool(true)),
                    )
                    .await?,
                );
                new_1.done()
            });
        }
        let seq = call(
            world,
            "builtins:int",
            Args::new([item(world, &room, &text("next_seq")).await?]),
        )
        .await?;
        let event_bytes = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_prepare_event",
            Args::new([
                conn.clone(),
                room.clone(),
                event_id.get(),
                text("room.renamed"),
                actor_json.get(),
                payload_json.get(),
            ]),
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("UPDATE hosted_rooms\n                    SET name=?, next_seq=?, event_bytes=event_bytes+?, revision=revision+1, updated_at=?\n                    WHERE room_id=?"), Val::tuple([name.get(), op(world, Op::Add, &seq, &Val::Int(1)).await?, event_bytes.clone(), now.get(), room_id.get()])])).await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    world
                        .look_up("persistence.sqlite.gateway.hosted_rooms:_INSERT_EVENT")
                        .await?,
                    Val::tuple([
                        room_id.get(),
                        seq.clone(),
                        event_id.get(),
                        text("room.renamed"),
                        actor_json.get(),
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &room, &text("authority_epoch")).await?]),
                        )
                        .await?,
                        payload_json.get(),
                        now.get(),
                    ]),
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
                            world
                                .look_up("persistence.sqlite.gateway.hosted_rooms:_SELECT_ROOM")
                                .await?,
                            Val::tuple([room_id.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        let renamed_event = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_load_event",
            Args::new([conn.clone(), room_id.get(), event_id.get()]),
        )
        .await?;
        if renamed_event.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("renamed event ");
                        shown_2 += &shown(world, &event_id.get(), ' ', "").await?;
                        shown_2.push_str(" missing right after insert");
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok({
            let new_3 = NewDict::default();
            new_3
                .all(
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:_room_from_row",
                        Args::new([updated.clone()]),
                    )
                    .await?,
                    world,
                )
                .await?;
            new_3.put(
                text("event"),
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:_event_from_row",
                    Args::new([renamed_event.clone()]),
                )
                .await?,
            );
            new_3.done()
        })
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.replace_members`
fn sqlite_hosted_room_repository_replace_members(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let event_id = locals.shared("event_id");
        let members = locals.shared("members");
        let expected_revision = locals.shared("expected_revision");
        let expected_latest_seq = locals.shared("expected_latest_seq");
        let authority_gateway_id = locals.shared("authority_gateway_id");
        let authority_epoch = locals.shared("authority_epoch");
        let ready = locals.shared("ready");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_validate_members",
                Args::new([members.get()]),
            )
            .await?,
        )
        .await?;
        members.set(part_1);
        let members_json = Shared::of(part_2);
        let now = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_now",
                Args::new([Val::None]),
            )
            .await?,
        );
        let kind = Shared::of(text("room.members_changed"));
        let actor = Shared::of({
            let new_3 = NewDict::default();
            new_3.put(text("kind"), text("system"));
            new_3.put(text("id"), text("room-control"));
            new_3.done()
        });
        let actor_json = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_actor_json",
                Args::new([actor.get()]),
            )
            .await?,
        );
        let write = world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.replace_members.<locals>.write", &[], sqlite_hosted_room_repository_replace_members_write, vec![Param { name: "conn", kind: "", default: None }], &[("actor", &actor), ("actor_json", &actor_json), ("authority_epoch", &authority_epoch), ("authority_gateway_id", &authority_gateway_id), ("event_id", &event_id), ("expected_latest_seq", &expected_latest_seq), ("expected_revision", &expected_revision), ("kind", &kind), ("members", &members), ("members_json", &members_json), ("now", &now), ("ready", &ready), ("room_id", &room_id)]);
        let scope_4 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_write",
                        Args::new([placement.clone(), write.clone()])
                            .with("immediate", Val::Bool(true)),
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.replace_members.<locals>.write`
fn sqlite_hosted_room_repository_replace_members_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let actor = locals.shared("actor");
        let actor_json = locals.shared("actor_json");
        let authority_epoch = locals.shared("authority_epoch");
        let authority_gateway_id = locals.shared("authority_gateway_id");
        let event_id = locals.shared("event_id");
        let expected_latest_seq = locals.shared("expected_latest_seq");
        let expected_revision = locals.shared("expected_revision");
        let kind = locals.shared("kind");
        let members = locals.shared("members");
        let members_json = locals.shared("members_json");
        let now = locals.shared("now");
        let ready = locals.shared("ready");
        let room_id = locals.shared("room_id");
        let room = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_room_row",
            Args::new([
                conn.clone(),
                world
                    .look_up("persistence.sqlite.gateway.hosted_rooms:_SELECT_ROOM")
                    .await?,
                Val::tuple([room_id.get()]),
                room_id.get(),
            ]),
        )
        .await?;
        if !item(world, &room, &text("disbanded_at")).await?.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:RoomNotFoundError",
                    Args::new([text("hosted room not found")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_require_authority",
            Args::new([
                room.clone(),
                authority_gateway_id.get(),
                authority_epoch.get(),
                text("stale hosted room authority"),
            ]),
        )
        .await?;
        let mut existing = Val::None;
        if !{
            existing = call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_load_event",
                Args::new([conn.clone(), room_id.get(), event_id.get()]),
            )
            .await?;
            existing.clone()
        }
        .is_none()
        {
            let payload = call(
                world,
                "json:loads",
                Args::new([item(world, &existing, &text("payload_json")).await?]),
            )
            .await?;
            if (!equal(
                world,
                &item(world, &existing, &text("kind")).await?,
                &kind.get(),
            )
            .await?)
                || (!equal(
                    world,
                    &world
                        .call(&payload, "get", Args::new([text("members")]))
                        .await?,
                    &members.get(),
                )
                .await?)
                || (!equal(
                    world,
                    &world
                        .call(&payload, "get", Args::new([text("expected_revision")]))
                        .await?,
                    &expected_revision.get(),
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:EventConflictError",
                        Args::new([text(
                            "event_id already exists with different immutable content",
                        )]),
                    )
                    .await?,
                )
                .await);
            }
            return call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_room_from_row",
                Args::new([room.clone()]).with("idempotent", Val::Bool(true)),
            )
            .await;
        }
        if (!equal(
            world,
            &item(world, &room, &text("revision")).await?,
            &expected_revision.get(),
        )
        .await?)
            || (!equal(
                world,
                &op(
                    world,
                    Op::Sub,
                    &item(world, &room, &text("next_seq")).await?,
                    &Val::Int(1),
                )
                .await?,
                &expected_latest_seq.get(),
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:RoomMembershipConflictError",
                    Args::new([text(
                        "This Group Chat changed. Reopen Manage members and try again.",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let previous = call(
            world,
            "json:loads",
            Args::new([item(world, &room, &text("members_json")).await?]),
        )
        .await?;
        if equal(world, &previous, &members.get()).await? {
            return call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_room_from_row",
                Args::new([room.clone()]),
            )
            .await;
        }
        if !world.is_true(&ready.get()).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:RoomMembershipBusyError",
                    Args::new([text(
                        "Finish the current Group Chat work before editing members.",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let former = world.iterator(&list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT payload_json FROM hosted_room_events\n                   WHERE room_id=? AND kind='room.members_changed' ORDER BY seq DESC"), Val::tuple([room_id.get()])])).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let row = thing_3;
all_1.push(item(world, &call(world, "json:loads", Args::new([item(world, &row, &text("payload_json")).await?])).await?, &text("previous_members")).await?);
}
all_1 })).await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:check_member_edit",
            Args::new([
                members.get(),
                previous.clone(),
                former.clone(),
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:context_from_payload",
                    Args::new([call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:_latest_payload",
                        Args::new([
                            conn.clone(),
                            room_id.get(),
                            world
                                .look_up(
                                    "persistence.sqlite.gateway.hosted_rooms:CONTEXT_EVENT_KIND",
                                )
                                .await?,
                            Val::None,
                        ]),
                    )
                    .await?]),
                )
                .await?,
            ]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_append_locked",
            Args::new([conn.clone()])
                .with("room_id", room_id.get())
                .with("event_id", event_id.get())
                .with("kind", kind.get())
                .with("actor", actor.get())
                .with("actor_json", actor_json.get())
                .with(
                    "payload_json",
                    call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:_payload_json",
                        Args::new([{
                            let new_4 = NewDict::default();
                            new_4.put(text("previous_members"), previous.clone());
                            new_4.put(text("members"), members.get());
                            new_4.put(text("expected_revision"), expected_revision.get());
                            new_4.done()
                        }]),
                    )
                    .await?,
                )
                .with("authority_gateway_id", authority_gateway_id.get())
                .with("authority_epoch", authority_epoch.get())
                .with("expected_latest_seq", expected_latest_seq.get())
                .with("control_reserve", Val::Bool(false))
                .with("now", now.get()),
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("UPDATE hosted_rooms SET members_json=?, revision=revision+1 WHERE room_id=?"), Val::tuple([members_json.get(), room_id.get()])])).await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_room_from_row",
            Args::new([call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_reload",
                Args::new([
                    conn.clone(),
                    world
                        .look_up("persistence.sqlite.gateway.hosted_rooms:_SELECT_ROOM")
                        .await?,
                    Val::tuple([room_id.get()]),
                    text("updated room could not be reloaded"),
                ]),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.append_event`
fn sqlite_hosted_room_repository_append_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let event_id = locals.shared("event_id");
        let kind = locals.shared("kind");
        let actor = locals.take("actor");
        let payload = locals.take("payload");
        let authority_gateway_id = locals.shared("authority_gateway_id");
        let authority_epoch = locals.shared("authority_epoch");
        let expected_latest_seq = locals.shared("expected_latest_seq");
        let control_reserve = locals.shared("control_reserve");
        let now = locals.shared("now");
        let normalized_actor =
            Shared::of(call(world, "builtins:dict", Args::new([actor.clone()])).await?);
        let actor_json = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_actor_json",
                Args::new([normalized_actor.get()]),
            )
            .await?,
        );
        let payload_json = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_payload_json",
                Args::new([call(world, "builtins:dict", Args::new([payload.clone()])).await?]),
            )
            .await?,
        );
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_now",
                Args::new([now.get()]),
            )
            .await?,
        );
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
return Ok(Flow::Return(world.call(&world.get(&this, "_files").await?, "_hosted_write", Args::new([placement.clone(), world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.append_event.<locals>.<lambda>", &[], sqlite_hosted_room_repository_append_event_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("actor_json", &actor_json), ("authority_epoch", &authority_epoch), ("authority_gateway_id", &authority_gateway_id), ("control_reserve", &control_reserve), ("event_id", &event_id), ("expected_latest_seq", &expected_latest_seq), ("kind", &kind), ("normalized_actor", &normalized_actor), ("now", &now), ("payload_json", &payload_json), ("room_id", &room_id)])]).with("immediate", Val::Bool(true))).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.append_event.<locals>.<lambda>`
fn sqlite_hosted_room_repository_append_event_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let actor_json = locals.shared("actor_json");
        let authority_epoch = locals.shared("authority_epoch");
        let authority_gateway_id = locals.shared("authority_gateway_id");
        let control_reserve = locals.shared("control_reserve");
        let event_id = locals.shared("event_id");
        let expected_latest_seq = locals.shared("expected_latest_seq");
        let kind = locals.shared("kind");
        let normalized_actor = locals.shared("normalized_actor");
        let now = locals.shared("now");
        let payload_json = locals.shared("payload_json");
        let room_id = locals.shared("room_id");
        Ok(call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_append_locked",
            Args::new([conn.clone()])
                .with("room_id", room_id.get())
                .with("event_id", event_id.get())
                .with("kind", kind.get())
                .with("actor", normalized_actor.get())
                .with("actor_json", actor_json.get())
                .with("payload_json", payload_json.get())
                .with("authority_gateway_id", authority_gateway_id.get())
                .with("authority_epoch", authority_epoch.get())
                .with("expected_latest_seq", expected_latest_seq.get())
                .with("control_reserve", control_reserve.get())
                .with("now", now.get()),
        )
        .await?)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.save_room_settings`
fn sqlite_hosted_room_repository_save_room_settings(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let event_id = locals.shared("event_id");
        let purpose = locals.shared("purpose");
        let notes = locals.shared("notes");
        let routing = locals.shared("routing");
        let lead_member_id = locals.shared("lead_member_id");
        let seated_member_ids = locals.take("seated_member_ids");
        let authority_gateway_id = locals.shared("authority_gateway_id");
        let authority_epoch = locals.shared("authority_epoch");
        let now = locals.shared("now");
        let actor = Shared::of(
            call(
                world,
                "builtins:dict",
                Args::new([world
                    .look_up("persistence.sqlite.gateway.hosted_rooms:_CONTEXT_ACTOR")
                    .await?]),
            )
            .await?,
        );
        let actor_json = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_actor_json",
                Args::new([actor.get()]),
            )
            .await?,
        );
        let seated = Shared::of(
            call(
                world,
                "builtins:frozenset",
                Args::new([seated_member_ids.clone()]),
            )
            .await?,
        );
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_now",
                Args::new([now.get()]),
            )
            .await?,
        );
        let write = world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.save_room_settings.<locals>.write", &[], sqlite_hosted_room_repository_save_room_settings_write, vec![Param { name: "conn", kind: "", default: None }], &[("actor", &actor), ("actor_json", &actor_json), ("authority_epoch", &authority_epoch), ("authority_gateway_id", &authority_gateway_id), ("event_id", &event_id), ("lead_member_id", &lead_member_id), ("notes", &notes), ("now", &now), ("purpose", &purpose), ("room_id", &room_id), ("routing", &routing), ("seated", &seated)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_write",
                        Args::new([placement.clone(), write.clone()])
                            .with("immediate", Val::Bool(true)),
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

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.save_room_settings.<locals>.write`
fn sqlite_hosted_room_repository_save_room_settings_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let actor = locals.shared("actor");
        let actor_json = locals.shared("actor_json");
        let authority_epoch = locals.shared("authority_epoch");
        let authority_gateway_id = locals.shared("authority_gateway_id");
        let event_id = locals.shared("event_id");
        let lead_member_id = locals.shared("lead_member_id");
        let notes = locals.shared("notes");
        let now = locals.shared("now");
        let purpose = locals.shared("purpose");
        let room_id = locals.shared("room_id");
        let routing = locals.shared("routing");
        let seated = locals.shared("seated");
        let first = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_load_event",
            Args::new([conn.clone(), room_id.get(), event_id.get()]),
        )
        .await?;
        let original = if !first.is_none()
            && (equal(
                world,
                &item(world, &first, &text("kind")).await?,
                &world
                    .look_up("persistence.sqlite.gateway.hosted_rooms:CONTEXT_EVENT_KIND")
                    .await?,
            )
            .await?)
        {
            call(
                world,
                "json:loads",
                Args::new([item(world, &first, &text("payload_json")).await?]),
            )
            .await?
        } else {
            Val::None
        };
        let current = if !original.is_none() {
            {
                let new_1 = NewDict::default();
                new_1
                    .all(
                        &world
                            .look_up("persistence.sqlite.gateway.hosted_rooms:_EMPTY_CONTEXT")
                            .await?,
                        world,
                    )
                    .await?;
                new_1.all(&original, world).await?;
                new_1.done()
            }
        } else {
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:context_from_payload",
                Args::new([call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:_latest_payload",
                    Args::new([
                        conn.clone(),
                        room_id.get(),
                        world
                            .look_up("persistence.sqlite.gateway.hosted_rooms:CONTEXT_EVENT_KIND")
                            .await?,
                        Val::None,
                    ]),
                )
                .await?]),
            )
            .await?
        };
        let context = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:validate_context",
            Args::new([
                purpose.get(),
                notes.get(),
                if routing.get().is_none() {
                    item(world, &current, &text("routing")).await?
                } else {
                    routing.get()
                },
                if lead_member_id.get().is_none() {
                    item(world, &current, &text("lead_member_id")).await?
                } else {
                    lead_member_id.get()
                },
            ]),
        )
        .await?;
        if first.is_none()
            && (equal(
                world,
                &item(world, &context, &text("routing")).await?,
                &text("lead"),
            )
            .await?)
        {
            let room = call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_room_row",
                Args::new([
                    conn.clone(),
                    world
                        .look_up("persistence.sqlite.gateway.hosted_rooms:_SELECT_ROOM")
                        .await?,
                    Val::tuple([room_id.get()]),
                    room_id.get(),
                ]),
            )
            .await?;
            let active = set(world, {
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &call(
                        world,
                        "json:loads",
                        Args::new([item(world, &room, &text("members_json")).await?]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let member = thing_4;
                    all_2.push(item(world, &member, &text("member_id")).await?);
                }
                all_2
            })
            .await?;
            if !contains(
                world,
                &op(world, Op::And, &seated.get(), &active).await?,
                &item(world, &context, &text("lead_member_id")).await?,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:HostedRoomError",
                        Args::new([text("the lead must be a member of this Group Chat")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let payload = if original.is_none() {
            context.clone()
        } else {
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:retry_fields",
                Args::new([context.clone(), original.clone()]),
            )
            .await?
        };
        let event = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_append_locked",
            Args::new([conn.clone()])
                .with("room_id", room_id.get())
                .with("event_id", event_id.get())
                .with(
                    "kind",
                    world
                        .look_up("persistence.sqlite.gateway.hosted_rooms:CONTEXT_EVENT_KIND")
                        .await?,
                )
                .with("actor", actor.get())
                .with("actor_json", actor_json.get())
                .with(
                    "payload_json",
                    call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:_payload_json",
                        Args::new([payload.clone()]),
                    )
                    .await?,
                )
                .with("authority_gateway_id", authority_gateway_id.get())
                .with("authority_epoch", authority_epoch.get())
                .with("expected_latest_seq", Val::None)
                .with("control_reserve", Val::Bool(false))
                .with("now", now.get()),
        )
        .await?;
        Ok({
            let new_5 = NewDict::default();
            new_5.put(text("context"), context.clone());
            new_5.put(text("event"), event.clone());
            new_5.done()
        })
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.disband_room`
fn sqlite_hosted_room_repository_disband_room(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let expected_gateway_id = locals.shared("expected_gateway_id");
        let expected_epoch = locals.shared("expected_epoch");
        let now = locals.shared("now");
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_now",
                Args::new([now.get()]),
            )
            .await?,
        );
        let write = world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.disband_room.<locals>.write", &[], sqlite_hosted_room_repository_disband_room_write, vec![Param { name: "conn", kind: "", default: None }], &[("expected_epoch", &expected_epoch), ("expected_gateway_id", &expected_gateway_id), ("now", &now), ("room_id", &room_id)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_write",
                        Args::new([placement.clone(), write.clone()])
                            .with("immediate", Val::Bool(true)),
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

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.disband_room.<locals>.write`
fn sqlite_hosted_room_repository_disband_room_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let expected_epoch = locals.shared("expected_epoch");
        let expected_gateway_id = locals.shared("expected_gateway_id");
        let now = locals.shared("now");
        let room_id = locals.shared("room_id");
        let room = world.call(&world.call(&conn, "execute", Args::new([text("SELECT authority_gateway_id, authority_epoch, next_seq, event_bytes, disbanded_at\n                    FROM hosted_rooms WHERE room_id=?"), Val::tuple([room_id.get()])])).await?, "fetchone", Args::default()).await?;
        let mut replay = Val::None;
        if !{
            replay = call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_disband_replay",
                Args::new([conn.clone(), room_id.get(), room.clone()]),
            )
            .await?;
            replay.clone()
        }
        .is_none()
        {
            return Ok(replay.clone());
        }
        call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_require_authority",
            Args::new([
                room.clone(),
                expected_gateway_id.get(),
                expected_epoch.get(),
                text("stale hosted room authority"),
            ]),
        )
        .await?;
        if world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM hosted_room_owed_revokes\n                    WHERE room_id=? AND held=1 AND expires_at>? LIMIT 1"), Val::tuple([room_id.get(), now.get()])])).await?, "fetchone", Args::default()).await?).await? {
return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_rooms:RoomHeldGrantsPendingError", Args::new([text("Group chat grants still need revoking; retry Disband.")])).await?).await);
}
        world.call(&conn, "execute", Args::new([text("DELETE FROM hosted_room_owed_revokes WHERE room_id=? AND held=1 AND expires_at<=?"), Val::tuple([room_id.get(), now.get()])])).await?;
        let disband_bytes = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_insert_event",
            Args::new([
                conn.clone(),
                room.clone(),
                room_id.get(),
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &room, &text("next_seq")).await?]),
                )
                .await?,
                text("system:room-disbanded"),
                text("room.disbanded"),
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:_system_actor_json",
                    Args::new([text("room-control")]),
                )
                .await?,
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &room, &text("authority_epoch")).await?]),
                )
                .await?,
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:_payload_json",
                    Args::new([{
                        let new_1 = NewDict::default();
                        new_1.put(text("room_id"), room_id.get());
                        new_1.done()
                    }]),
                )
                .await?,
                now.get(),
            ])
            .with("allow_control", Val::Bool(true)),
        )
        .await?;
        call(world, "persistence.sqlite.gateway.hosted_rooms:_fenced_update", Args::new([conn.clone(), text("UPDATE hosted_rooms\n                    SET disbanded_at=?, updated_at=?, revision=revision+1,\n                        next_seq=next_seq+1, event_bytes=event_bytes+?\n                    WHERE room_id=? AND disbanded_at IS NULL AND authority_gateway_id=?\n                    AND authority_epoch=?"), Val::tuple([now.get(), now.get(), disband_bytes.clone(), room_id.get(), expected_gateway_id.get(), expected_epoch.get()]), call(world, "persistence.sqlite.gateway.hosted_rooms:RoomConflictError", Args::new([text("hosted room disband lost its fence")])).await?])).await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    world
                        .look_up("persistence.sqlite.gateway.hosted_rooms:_INSERT_RETIRED")
                        .await?,
                    Val::tuple([room_id.get(), now.get()]),
                ]),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_forget_room_member_homes_locked",
            Args::new([conn.clone(), room_id.get()]),
        )
        .await?;
        let event = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_reload",
            Args::new([
                conn.clone(),
                world
                    .look_up("persistence.sqlite.gateway.hosted_rooms:_SELECT_EVENT")
                    .await?,
                Val::tuple([room_id.get(), text("system:room-disbanded")]),
                text("room disband event could not be reloaded"),
            ]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_prune_disbanded_rooms_locked",
            Args::new([conn.clone()]).with("now", now.get()).with(
                "max_gateway_event_bytes",
                world
                    .look_up("persistence.sqlite.gateway.hosted_rooms:MAX_GATEWAY_EVENT_BYTES")
                    .await?,
            ),
        )
        .await?;
        Ok({
            let new_2 = NewDict::default();
            new_2.put(text("room_id"), room_id.get());
            new_2.put(text("disbanded_at"), now.get());
            new_2.put(text("idempotent"), Val::Bool(false));
            new_2.put(
                text("event"),
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:_event_from_row",
                    Args::new([event.clone()]),
                )
                .await?,
            );
            new_2.done()
        })
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.claim_authority`
fn sqlite_hosted_room_repository_claim_authority(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let expected_gateway_id = locals.shared("expected_gateway_id");
        let expected_epoch = locals.shared("expected_epoch");
        let new_gateway_id = locals.shared("new_gateway_id");
        let event_id = locals.shared("event_id");
        let now = locals.shared("now");
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_now",
                Args::new([now.get()]),
            )
            .await?,
        );
        let target_epoch =
            Shared::of(op(world, Op::Add, &expected_epoch.get(), &Val::Int(1)).await?);
        let claim_actor_json = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_system_actor_json",
                Args::new([text("authority-control")]),
            )
            .await?,
        );
        let claim_payload_json = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_claim_payload_json",
                Args::new([
                    expected_gateway_id.get(),
                    new_gateway_id.get(),
                    target_epoch.get(),
                ]),
            )
            .await?,
        );
        let write = world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.claim_authority.<locals>.write", &[], sqlite_hosted_room_repository_claim_authority_write, vec![Param { name: "conn", kind: "", default: None }], &[("claim_actor_json", &claim_actor_json), ("claim_payload_json", &claim_payload_json), ("event_id", &event_id), ("expected_epoch", &expected_epoch), ("expected_gateway_id", &expected_gateway_id), ("new_gateway_id", &new_gateway_id), ("now", &now), ("room_id", &room_id), ("target_epoch", &target_epoch)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_write",
                        Args::new([placement.clone(), write.clone()])
                            .with("immediate", Val::Bool(true)),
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

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.claim_authority.<locals>.write`
fn sqlite_hosted_room_repository_claim_authority_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let claim_actor_json = locals.shared("claim_actor_json");
        let claim_payload_json = locals.shared("claim_payload_json");
        let event_id = locals.shared("event_id");
        let expected_epoch = locals.shared("expected_epoch");
        let expected_gateway_id = locals.shared("expected_gateway_id");
        let new_gateway_id = locals.shared("new_gateway_id");
        let now = locals.shared("now");
        let room_id = locals.shared("room_id");
        let target_epoch = locals.shared("target_epoch");
        let row = call(world, "persistence.sqlite.gateway.hosted_rooms:_room_row", Args::new([conn.clone(), text("SELECT authority_gateway_id, authority_epoch, next_seq, event_bytes\n                    FROM hosted_rooms WHERE room_id=? AND disbanded_at IS NULL"), Val::tuple([room_id.get()]), room_id.get()])).await?;
        let mut existing_event = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_load_event",
            Args::new([conn.clone(), room_id.get(), event_id.get()]),
        )
        .await?;
        let idempotent = Val::Bool(!existing_event.is_none());
        if world.is_true(&idempotent).await? {
            if !equal(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:_event_content",
                    Args::new([existing_event.clone()]),
                )
                .await?,
                &Val::tuple([
                    text("authority.claimed"),
                    claim_actor_json.get(),
                    target_epoch.get(),
                    claim_payload_json.get(),
                ]),
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:EventConflictError",
                        Args::new([text("event_id already exists with different content")]),
                    )
                    .await?,
                )
                .await);
            }
            if (!equal(
                world,
                &call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &row, &text("authority_gateway_id")).await?]),
                )
                .await?,
                &new_gateway_id.get(),
            )
            .await?)
                || (!equal(
                    world,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &row, &text("authority_epoch")).await?]),
                    )
                    .await?,
                    &target_epoch.get(),
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:AuthoritySupersededError",
                        Args::new([text("authority claim succeeded but was later superseded")]),
                    )
                    .await?,
                )
                .await);
            }
        } else {
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_require_authority",
                Args::new([
                    row.clone(),
                    expected_gateway_id.get(),
                    expected_epoch.get(),
                    text("hosted room authority changed"),
                ]),
            )
            .await?;
            let claim_bytes = call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_insert_event",
                Args::new([
                    conn.clone(),
                    row.clone(),
                    room_id.get(),
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &row, &text("next_seq")).await?]),
                    )
                    .await?,
                    event_id.get(),
                    text("authority.claimed"),
                    claim_actor_json.get(),
                    target_epoch.get(),
                    claim_payload_json.get(),
                    now.get(),
                ])
                .with("allow_control", Val::Bool(true)),
            )
            .await?;
            call(world, "persistence.sqlite.gateway.hosted_rooms:_fenced_update", Args::new([conn.clone(), text("UPDATE hosted_rooms SET authority_gateway_id=?,\n                authority_epoch=authority_epoch+1, next_seq=next_seq+1,\n                event_bytes=event_bytes+?, revision=revision+1, updated_at=? WHERE room_id=?\n                AND disbanded_at IS NULL AND authority_gateway_id=? AND authority_epoch=?"), Val::tuple([new_gateway_id.get(), claim_bytes.clone(), now.get(), room_id.get(), expected_gateway_id.get(), expected_epoch.get()]), call(world, "persistence.sqlite.gateway.hosted_rooms:AuthorityConflictError", Args::new([text("hosted room authority changed")])).await?])).await?;
            existing_event = call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_load_event",
                Args::new([conn.clone(), room_id.get(), event_id.get()]),
            )
            .await?;
        }
        let state_row = call(world, "persistence.sqlite.gateway.hosted_rooms:_reload", Args::new([conn.clone(), text("SELECT room_id, name, members_json, authority_gateway_id, authority_epoch, next_seq,\n                    revision, created_at, updated_at FROM hosted_rooms WHERE room_id=?"), Val::tuple([room_id.get()]), text("claimed room could not be reloaded")])).await?;
        if existing_event.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("authority claim event could not be reloaded")]),
                )
                .await?,
            )
            .await);
        }
        Ok({
            let new_1 = NewDict::default();
            new_1
                .all(
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:_room_from_row",
                        Args::new([state_row.clone()]).with("idempotent", idempotent.clone()),
                    )
                    .await?,
                    world,
                )
                .await?;
            new_1.put(
                text("claim_event"),
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:_event_from_row",
                    Args::new([existing_event.clone()]).with("idempotent", idempotent.clone()),
                )
                .await?,
            );
            new_1.done()
        })
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.claim_router_call`
fn sqlite_hosted_room_repository_claim_router_call(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let discussion_event_id = locals.shared("discussion_event_id");
        let owner = locals.shared("owner");
        let expires_at = locals.shared("expires_at");
        let now = locals.take("now");
        let timestamp = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_now",
                Args::new([now.clone()]),
            )
            .await?,
        );
        let write = world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.claim_router_call.<locals>.write", &[], sqlite_hosted_room_repository_claim_router_call_write, vec![Param { name: "conn", kind: "", default: None }], &[("discussion_event_id", &discussion_event_id), ("expires_at", &expires_at), ("owner", &owner), ("room_id", &room_id), ("timestamp", &timestamp)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_write",
                        Args::new([placement.clone(), write.clone()])
                            .with("immediate", Val::Bool(true)),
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

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.claim_router_call.<locals>.write`
fn sqlite_hosted_room_repository_claim_router_call_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let discussion_event_id = locals.shared("discussion_event_id");
        let expires_at = locals.shared("expires_at");
        let owner = locals.shared("owner");
        let room_id = locals.shared("room_id");
        let timestamp = locals.shared("timestamp");
        world
            .call(
                &conn,
                "execute",
                Args::new([world
                    .look_up("persistence.sqlite.gateway.hosted_rooms:_ROUTER_CLAIMS_DDL")
                    .await?]),
            )
            .await?;
        let row = world.call(&world.call(&conn, "execute", Args::new([text("INSERT INTO hosted_room_router_claims(room_id, discussion_event_id, owner, expires_at)\n                   VALUES (?, ?, ?, ?) ON CONFLICT(room_id, discussion_event_id) DO UPDATE SET\n                   owner=excluded.owner, expires_at=excluded.expires_at WHERE expires_at<=?\n                   RETURNING owner"), Val::tuple([room_id.get(), discussion_event_id.get(), owner.get(), call(world, "builtins:float", Args::new([expires_at.get()])).await?, timestamp.get()])])).await?, "fetchone", Args::default()).await?;
        Ok(Val::Bool(
            !row.is_none()
                && (equal(world, &item(world, &row, &Val::Int(0)).await?, &owner.get()).await?),
        ))
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.release_router_call`
fn sqlite_hosted_room_repository_release_router_call(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let discussion_event_id = locals.shared("discussion_event_id");
        let owner = locals.shared("owner");
        let write = world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.release_router_call.<locals>.write", &[], sqlite_hosted_room_repository_release_router_call_write, vec![Param { name: "conn", kind: "", default: None }], &[("discussion_event_id", &discussion_event_id), ("owner", &owner), ("room_id", &room_id)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world.get(&this, "_files").await?,
                    "_hosted_write",
                    Args::new([placement.clone(), write.clone()])
                        .with("immediate", Val::Bool(true)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.release_router_call.<locals>.write`
fn sqlite_hosted_room_repository_release_router_call_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let discussion_event_id = locals.shared("discussion_event_id");
        let owner = locals.shared("owner");
        let room_id = locals.shared("room_id");
        world
            .call(
                &conn,
                "execute",
                Args::new([world
                    .look_up("persistence.sqlite.gateway.hosted_rooms:_ROUTER_CLAIMS_DDL")
                    .await?]),
            )
            .await?;
        world.call(&conn, "execute", Args::new([text("DELETE FROM hosted_room_router_claims WHERE room_id=? AND discussion_event_id=? AND owner=?"), Val::tuple([room_id.get(), discussion_event_id.get(), owner.get()])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.prune_disbanded_rooms`
fn sqlite_hosted_room_repository_prune_disbanded_rooms(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let now = locals.take("now");
        let timestamp = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_now",
                Args::new([now.clone()]),
            )
            .await?,
        );
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
return Ok(Flow::Return(world.call(&world.get(&this, "_files").await?, "_hosted_write", Args::new([placement.clone(), world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.prune_disbanded_rooms.<locals>.<lambda>", &[], sqlite_hosted_room_repository_prune_disbanded_rooms_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("timestamp", &timestamp)])]).with("immediate", Val::Bool(true))).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.prune_disbanded_rooms.<locals>.<lambda>`
fn sqlite_hosted_room_repository_prune_disbanded_rooms_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let timestamp = locals.shared("timestamp");
        Ok(call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_prune_disbanded_rooms_locked",
            Args::new([conn.clone()]).with("now", timestamp.get()),
        )
        .await?)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.owner`
fn sqlite_hosted_room_repository_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let room_id = locals.take("room_id");
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT value FROM state_meta WHERE key=?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.gateway.hosted_rooms:OWNER_PREFIX").await?, &room_id).await?])])).await?, "fetchone", Args::default()).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_3, done_4).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(if row.is_none() {
            Val::None
        } else {
            item(world, &row, &Val::Int(0)).await?
        })
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.owned_rooms`
fn sqlite_hosted_room_repository_owned_rooms(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
return Ok(Flow::Return(call(world, "builtins:frozenset", Args::new([list({ let mut all_6 = Vec::new();
let mut each_7 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT key FROM state_meta WHERE key >= ? AND key < ?"), call(world, "persistence.sqlite.gateway.hosted_rooms:key_prefix_range", Args::new([world.look_up("persistence.sqlite.gateway.hosted_rooms:OWNER_PREFIX").await?])).await?])).await?).await?;
while let Some(thing_8) = each_7.next(world).await? {
let r = thing_8;
all_6.push(item(world, &item(world, &r, &Val::Int(0)).await?, &slice(world, call(world, "builtins:len", Args::new([world.look_up("persistence.sqlite.gateway.hosted_rooms:OWNER_PREFIX").await?])).await?, Val::None, Val::None).await?).await?);
}
all_6 })])).await?));
}).await;
match leave(world, &scope_3, done_4).await? {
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

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.probe_room_owner`
fn sqlite_hosted_room_repository_probe_room_owner(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let room_id = locals.take("room_id");
        call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_probe",
            Args::new([
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "path",
                        Args::new([text("profile")]),
                    )
                    .await?,
                text("state_meta"),
                text("SELECT 1 FROM state_meta WHERE key=? LIMIT 1"),
                Val::tuple([op(
                    world,
                    Op::Add,
                    &world
                        .look_up("persistence.sqlite.gateway.hosted_rooms:OWNER_PREFIX")
                        .await?,
                    &room_id,
                )
                .await?]),
                text("native room ownership is temporarily unavailable"),
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.member_homes`
fn sqlite_hosted_room_repository_member_homes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let room_id = locals.take("room_id");
        let member_id = locals.take("member_id");
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?,
                    "_read_ctx",
                    Args::default(),
                )
                .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let conn = entered_5;
                row = world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    text("SELECT value FROM state_meta WHERE key=?"),
                                    Val::tuple([call(
                                        world,
                                        "persistence.sqlite.gateway.hosted_rooms:_member_homes_key",
                                        Args::new([room_id.clone(), member_id.clone()]),
                                    )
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
            leave(world, &scope_3, done_4).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if !row.is_none() {
            call(
                world,
                "builtins:tuple",
                Args::new([call(
                    world,
                    "json:loads",
                    Args::new([item(world, &row, &Val::Int(0)).await?]),
                )
                .await?]),
            )
            .await?
        } else {
            Val::tuple([])
        })
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.attempt_home`
fn sqlite_hosted_room_repository_attempt_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let room_id = locals.take("room_id");
        let member_id = locals.take("member_id");
        let task_id = locals.take("task_id");
        let generation = locals.take("generation");
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?,
                    "_read_ctx",
                    Args::default(),
                )
                .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let conn = entered_5;
                row = world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    text("SELECT value FROM state_meta WHERE key=?"),
                                    Val::tuple([call(
                                        world,
                                        "persistence.sqlite.gateway.hosted_rooms:_attempt_home_key",
                                        Args::new([
                                            room_id.clone(),
                                            member_id.clone(),
                                            task_id.clone(),
                                            generation.clone(),
                                        ]),
                                    )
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
            leave(world, &scope_3, done_4).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if row.is_none() {
            Val::None
        } else {
            item(world, &row, &Val::Int(0)).await?
        })
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.stopping_attempt_homes`
fn sqlite_hosted_room_repository_stopping_attempt_homes(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let room_id = locals.take("room_id");
        let member_id = locals.take("member_id");
        let mut found = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?,
                    "_read_ctx",
                    Args::default(),
                )
                .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let conn = entered_5;
                found = call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:_attempt_homes",
                    Args::new([
                        conn.clone(),
                        room_id.clone(),
                        member_id.clone(),
                        world
                            .look_up("persistence.sqlite.gateway.hosted_rooms:_STOPPING")
                            .await?,
                    ]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_3, done_4).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([list({
                        let mut all_6 = Vec::new();
                        let mut each_7 =
                            Each::of(world, &world.call(&found, "values", Args::default()).await?)
                                .await?;
                        while let Some(thing_8) = each_7.next(world).await? {
                            let [part_9, part_10] = unpack(world, &thing_8).await?;
                            let home = part_9;
                            let live = part_10;
                            if !world.is_true(&live).await? {
                                continue;
                            }
                            all_6.push(home.clone());
                        }
                        all_6
                    })]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.transport_binding`
fn sqlite_hosted_room_repository_transport_binding(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let mut stored = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
stored = world.call(&world.call(&conn, "execute", Args::new([text("SELECT value FROM state_meta WHERE key=?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.gateway.hosted_rooms:TRANSPORT_PREFIX").await?, &session_id).await?])])).await?, "fetchone", Args::default()).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_3, done_4).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(if stored.is_none() {
            Val::None
        } else {
            item(world, &stored, &Val::Int(0)).await?
        })
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.member_authorized`
fn sqlite_hosted_room_repository_member_authorized(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let guard = locals.take("guard");
        let epoch = locals.take("epoch");
        let operation = locals.take("operation");
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?,
                    "_read_ctx",
                    Args::default(),
                )
                .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let conn = entered_5;
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:_epoch",
                    Args::new([conn.clone(), epoch.clone()]),
                )
                .await?;
                return Ok(Flow::Return(
                    call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:_member_authorized_locked",
                        Args::new([conn.clone(), guard.clone()])
                            .with("operation", operation.clone()),
                    )
                    .await?,
                ));
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.list_rooms`
fn sqlite_hosted_room_repository_list_rooms(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let include_disbanded = locals.shared("include_disbanded");
        let limit = locals.shared("limit");
        let offset = locals.shared("offset");
        let read = world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.list_rooms.<locals>.read", &[], sqlite_hosted_room_repository_list_rooms_read, vec![Param { name: "conn", kind: "", default: None }], &[("include_disbanded", &include_disbanded), ("limit", &limit), ("offset", &offset)]);
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = world
                .call(
                    &world.get(&this, "_files").await?,
                    "_hosted_read",
                    Args::new([placement.clone(), read.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &rows).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let row = thing_5;
                all_3.push(
                    call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:_room_from_row",
                        Args::new([row.clone()]),
                    )
                    .await?,
                );
            }
            all_3
        }))
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.list_rooms.<locals>.read`
fn sqlite_hosted_room_repository_list_rooms_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let include_disbanded = locals.shared("include_disbanded");
        let limit = locals.shared("limit");
        let offset = locals.shared("offset");
        world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.gateway.hosted_rooms:_ROOM_COLUMNS").await?, ' ', "").await?;
shown_1.push_str(" FROM hosted_rooms WHERE disbanded_at IS NULL OR ?\n                    ORDER BY updated_at DESC, room_id ASC LIMIT ? OFFSET ?");
Val::from(shown_1) }, Val::tuple([call(world, "builtins:int", Args::new([include_disbanded.get()])).await?, limit.get(), offset.get()])])).await?, "fetchall", Args::default()).await
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.room_state`
fn sqlite_hosted_room_repository_room_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let include_disbanded = locals.shared("include_disbanded");
        let read = world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.room_state.<locals>.read", &[], sqlite_hosted_room_repository_room_state_read, vec![Param { name: "conn", kind: "", default: None }], &[("include_disbanded", &include_disbanded), ("room_id", &room_id)]);
        let mut row = Val::None;
        let mut claim_row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4] = unpack(
                world,
                &world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_read",
                        Args::new([placement.clone(), read.clone()]),
                    )
                    .await?,
            )
            .await?;
            row = part_3;
            claim_row = part_4;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok({
            let new_5 = NewDict::default();
            new_5
                .all(
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:_room_from_row",
                        Args::new([row.clone()]),
                    )
                    .await?,
                    world,
                )
                .await?;
            new_5
                .all(
                    &if !claim_row.is_none() {
                        {
                            let new_6 = NewDict::default();
                            new_6.put(
                                text("authority_claim"),
                                call(
                                    world,
                                    "persistence.sqlite.gateway.hosted_rooms:_event_from_row",
                                    Args::new([claim_row.clone()]),
                                )
                                .await?,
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
        })
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.room_state.<locals>.read`
fn sqlite_hosted_room_repository_room_state_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let include_disbanded = locals.shared("include_disbanded");
        let room_id = locals.shared("room_id");
        let row = call(world, "persistence.sqlite.gateway.hosted_rooms:_room_row", Args::new([conn.clone(), { let mut shown_1 = String::new();
shown_1.push_str("SELECT ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.gateway.hosted_rooms:_ROOM_COLUMNS").await?, ' ', "").await?;
shown_1.push_str(" FROM hosted_rooms WHERE room_id=? AND (disbanded_at IS NULL\n                    OR ?)");
Val::from(shown_1) }, Val::tuple([room_id.get(), call(world, "builtins:int", Args::new([include_disbanded.get()])).await?]), room_id.get()])).await?;
        let claim_row = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("SELECT ");
shown_2 += &shown(world, &world.look_up("persistence.sqlite.gateway.hosted_rooms:_EVENT_COLUMNS").await?, ' ', "").await?;
shown_2.push_str(" FROM hosted_room_events WHERE room_id=?\n                    AND kind='authority.claimed' AND authority_epoch=? ORDER BY seq DESC LIMIT 1");
Val::from(shown_2) }, Val::tuple([room_id.get(), call(world, "builtins:int", Args::new([item(world, &row, &text("authority_epoch")).await?])).await?])])).await?, "fetchone", Args::default()).await?;
        Ok(Val::tuple([row.clone(), claim_row.clone()]))
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.read_events`
fn sqlite_hosted_room_repository_read_events(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let since_seq = locals.shared("since_seq");
        let limit = locals.shared("limit");
        let include_disbanded = locals.shared("include_disbanded");
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
return Ok(Flow::Return(world.call(&world.get(&this, "_files").await?, "_hosted_read", Args::new([placement.clone(), world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.read_events.<locals>.<lambda>", &[], sqlite_hosted_room_repository_read_events_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("include_disbanded", &include_disbanded), ("limit", &limit), ("room_id", &room_id), ("since_seq", &since_seq)])])).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.read_events.<locals>.<lambda>`
fn sqlite_hosted_room_repository_read_events_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let include_disbanded = locals.shared("include_disbanded");
        let limit = locals.shared("limit");
        let room_id = locals.shared("room_id");
        let since_seq = locals.shared("since_seq");
        Ok(call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:read_events_page",
            Args::new([conn.clone()])
                .with("room_id", room_id.get())
                .with("since_seq", since_seq.get())
                .with("limit", limit.get())
                .with("include_disbanded", include_disbanded.get()),
        )
        .await?)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.probe_hosted_room`
fn sqlite_hosted_room_repository_probe_hosted_room(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.take("room_id");
        call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_probe",
            Args::new([
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "path",
                        Args::new([placement.clone()]),
                    )
                    .await?,
                text("hosted_rooms"),
                text("SELECT 1 FROM hosted_rooms WHERE room_id=? AND disbanded_at IS NULL LIMIT 1"),
                Val::tuple([room_id.clone()]),
                text("hosted room ownership is temporarily unavailable"),
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.group_chat_rooms`
fn sqlite_hosted_room_repository_group_chat_rooms(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let since = locals.take("since");
        let path = world
            .call(
                &world.get(&this, "_files").await?,
                "path",
                Args::new([placement.clone()]),
            )
            .await?;
        if !(world
            .is_true(&world.call(&path, "is_file", Args::default()).await?)
            .await?)
        {
            return world
                .look_up("persistence.sqlite.gateway.hosted_rooms:_NO_GROUP_CHATS")
                .await;
        }
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut conn = Val::None;
            if equal(world, &placement, &text("profile")).await? {
                let scope_3 = world
                    .call(
                        &world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?,
                        "_read_ctx",
                        Args::default(),
                    )
                    .await?;
                let entered_5 = enter(world, &scope_3).await?;
                let done_4 = block(async {
                    conn = entered_5;
                    return Ok(Flow::Return(
                        call(
                            world,
                            "persistence.sqlite.gateway.hosted_rooms:_group_chat_rooms",
                            Args::new([conn.clone(), since.clone()]),
                        )
                        .await?,
                    ));
                })
                .await;
                match leave(world, &scope_3, done_4).await? {
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Next | Flow::Break | Flow::Continue => {}
                }
            }
            let scope_6 = call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:closing",
                Args::new([call(
                    world,
                    "persistence.sqlite.gateway.hosted_rooms:_open_read_only_reader",
                    Args::new([path.clone(), Val::tuple([])]).with(
                        "timeout_s",
                        world.get(&this, "_store.read_patience_s").await?,
                    ),
                )
                .await?]),
            )
            .await?;
            let entered_8 = enter(world, &scope_6).await?;
            let done_7 = block(async {
                conn = entered_8;
                return Ok(Flow::Return(
                    call(
                        world,
                        "persistence.sqlite.gateway.hosted_rooms:_group_chat_rooms",
                        Args::new([conn.clone(), since.clone()]),
                    )
                    .await?,
                ));
            })
            .await;
            match leave(world, &scope_6, done_7).await? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.latest_event_payload`
fn sqlite_hosted_room_repository_latest_event_payload(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let kind = locals.shared("kind");
        let before_seq = locals.shared("before_seq");
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
return Ok(Flow::Return(world.call(&world.get(&this, "_files").await?, "_hosted_read", Args::new([placement.clone(), world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.latest_event_payload.<locals>.<lambda>", &[], sqlite_hosted_room_repository_latest_event_payload_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("before_seq", &before_seq), ("kind", &kind), ("room_id", &room_id)])])).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.latest_event_payload.<locals>.<lambda>`
fn sqlite_hosted_room_repository_latest_event_payload_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let before_seq = locals.shared("before_seq");
        let kind = locals.shared("kind");
        let room_id = locals.shared("room_id");
        Ok(call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_latest_payload",
            Args::new([conn.clone(), room_id.get(), kind.get(), before_seq.get()]),
        )
        .await?)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.event_by_id`
fn sqlite_hosted_room_repository_event_by_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let event_id = locals.shared("event_id");
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
row = world.call(&world.get(&this, "_files").await?, "_hosted_read", Args::new([placement.clone(), world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.event_by_id.<locals>.<lambda>", &[], sqlite_hosted_room_repository_event_by_id_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("event_id", &event_id), ("room_id", &room_id)])])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(if row.is_none() {
            Val::None
        } else {
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_event_from_row",
                Args::new([row.clone()]),
            )
            .await?
        })
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.event_by_id.<locals>.<lambda>`
fn sqlite_hosted_room_repository_event_by_id_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let event_id = locals.shared("event_id");
        let room_id = locals.shared("room_id");
        Ok(call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_load_event",
            Args::new([conn.clone(), room_id.get(), event_id.get()]),
        )
        .await?)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.fenced_room_ids`
fn sqlite_hosted_room_repository_fenced_room_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let handoff_gateway_id = locals.shared("handoff_gateway_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
return Ok(Flow::Return(world.call(&world.get(&this, "_files").await?, "_hosted_write", Args::new([text("shared"), world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.fenced_room_ids.<locals>.<lambda>", &[], sqlite_hosted_room_repository_fenced_room_ids_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("handoff_gateway_id", &handoff_gateway_id)])]).with("immediate", Val::Bool(true))).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.fenced_room_ids.<locals>.<lambda>`
fn sqlite_hosted_room_repository_fenced_room_ids_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let handoff_gateway_id = locals.shared("handoff_gateway_id");
        Ok(call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_fenced_room_ids",
            Args::new([conn.clone(), handoff_gateway_id.get()]),
        )
        .await?)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.record_room_handoff`
fn sqlite_hosted_room_repository_record_room_handoff(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let room_ids = locals.shared("room_ids");
        let now = locals.take("now");
        let timestamp = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_now",
                Args::new([now.clone()]),
            )
            .await?,
        );
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
world.call(&world.get(&this, "_files").await?, "_hosted_write", Args::new([text("shared"), world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.record_room_handoff.<locals>.<lambda>", &[], sqlite_hosted_room_repository_record_room_handoff_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("room_ids", &room_ids), ("timestamp", &timestamp)])]).with("immediate", Val::Bool(true))).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.record_room_handoff.<locals>.<lambda>`
fn sqlite_hosted_room_repository_record_room_handoff_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_ids = locals.shared("room_ids");
        let timestamp = locals.shared("timestamp");
        Ok(call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_record_handoff",
            Args::new([conn.clone(), room_ids.get(), timestamp.get()]),
        )
        .await?)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.handed_room_ids`
fn sqlite_hosted_room_repository_handed_room_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let handoff_gateway_id = locals.shared("handoff_gateway_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
return Ok(Flow::Return(world.call(&world.get(&this, "_files").await?, "_hosted_read", Args::new([text("shared"), world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.handed_room_ids.<locals>.<lambda>", &[], sqlite_hosted_room_repository_handed_room_ids_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("handoff_gateway_id", &handoff_gateway_id)])])).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.handed_room_ids.<locals>.<lambda>`
fn sqlite_hosted_room_repository_handed_room_ids_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let handoff_gateway_id = locals.shared("handoff_gateway_id");
        Ok(call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_handed_room_ids",
            Args::new([conn.clone(), handoff_gateway_id.get()]),
        )
        .await?)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.import_fenced_rooms`
fn sqlite_hosted_room_repository_import_fenced_rooms(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.shared("epoch");
        let room_ids = locals.shared("room_ids");
        let owner = locals.shared("owner");
        let local_gateway_id = locals.shared("local_gateway_id");
        let handoff_gateway_id = locals.shared("handoff_gateway_id");
        let now = locals.take("now");
        let timestamp = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_rooms:_now",
                Args::new([now.clone()]),
            )
            .await?,
        );
        let source = Shared::of(
            world
                .call(
                    &world.get(&this, "_files").await?,
                    "path",
                    Args::new([text("shared")]),
                )
                .await?,
        );
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
return Ok(Flow::Return(world.call(&world.get(&this, "_files").await?, "_hosted_write", Args::new([text("profile"), world.closure("persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.import_fenced_rooms.<locals>.<lambda>", &[], sqlite_hosted_room_repository_import_fenced_rooms_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("epoch", &epoch), ("handoff_gateway_id", &handoff_gateway_id), ("local_gateway_id", &local_gateway_id), ("owner", &owner), ("room_ids", &room_ids), ("source", &source), ("timestamp", &timestamp)])]).with("immediate", Val::Bool(true))).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.import_fenced_rooms.<locals>.<lambda>`
fn sqlite_hosted_room_repository_import_fenced_rooms_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.shared("epoch");
        let handoff_gateway_id = locals.shared("handoff_gateway_id");
        let local_gateway_id = locals.shared("local_gateway_id");
        let owner = locals.shared("owner");
        let room_ids = locals.shared("room_ids");
        let source = locals.shared("source");
        let timestamp = locals.shared("timestamp");
        Ok(call(
            world,
            "persistence.sqlite.gateway.hosted_rooms:_import_fenced_rooms",
            Args::new([conn.clone(), source.get()])
                .with("epoch", epoch.get())
                .with("room_ids", room_ids.get())
                .with("owner", owner.get())
                .with("local_gateway_id", local_gateway_id.get())
                .with("handoff_gateway_id", handoff_gateway_id.get())
                .with("now", timestamp.get()),
        )
        .await?)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_is_retired",
        is_retired
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_room_row",
        room_row
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_require_authority",
        require_authority
    ),
    code!("persistence.sqlite.gateway.hosted_rooms:_reload", reload),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_room_from_row",
        room_from_row
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_event_from_row",
        event_from_row
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_load_event",
        load_event
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_latest_payload",
        latest_payload
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_event_content",
        event_content
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_gateway_event_bytes",
        gateway_event_bytes
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_insert_event",
        insert_event
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_append_locked",
        append_locked
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_prepare_event",
        prepare_event
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_room_ids",
        room_ids
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_prune_disbanded_rooms_locked",
        prune_disbanded_rooms_locked
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_adopt_legacy_room",
        adopt_legacy_room
    ),
    code!("persistence.sqlite.gateway.hosted_rooms:_probe", probe),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_group_chat_rooms",
        group_chat_rooms
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_disband_replay",
        disband_replay
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:read_events_page",
        read_events_page
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:read_events_page.<locals>.build_page",
        read_events_page_build_page
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:read_events_page.<locals>.fits",
        read_events_page_fits
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_claim_owner_locked",
        claim_owner_locked
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_member_homes_key",
        member_homes_key
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_attempt_home_key",
        attempt_home_key
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_attempt_homes",
        attempt_homes
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_forget_room_member_homes_locked",
        forget_room_member_homes_locked
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_member_authorized_locked",
        member_authorized_locked
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_ensure_handoff_table",
        ensure_handoff_table
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_fenced_room_ids",
        fenced_room_ids
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_record_handoff",
        record_handoff
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_handed_room_ids",
        handed_room_ids
    ),
    code!("persistence.sqlite.gateway.hosted_rooms:_claim", claim),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:_import_fenced_rooms",
        import_fenced_rooms
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.__init__",
        sqlite_hosted_room_repository_init
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.claim_owner",
        sqlite_hosted_room_repository_claim_owner
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.claim_owner.<locals>.<lambda>",
        sqlite_hosted_room_repository_claim_owner_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.bind_transport",
        sqlite_hosted_room_repository_bind_transport
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.bind_transport.<locals>.persist",
        sqlite_hosted_room_repository_bind_transport_persist
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.label_room_session",
        sqlite_hosted_room_repository_label_room_session
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.label_room_session.<locals>.label",
        sqlite_hosted_room_repository_label_room_session_label
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.ensure_room_member_session",
        sqlite_hosted_room_repository_ensure_room_member_session
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.ensure_room_member_session.<locals>.atomic",
        sqlite_hosted_room_repository_ensure_room_member_session_atomic
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.record_member_home",
        sqlite_hosted_room_repository_record_member_home
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.record_member_home.<locals>.write",
        sqlite_hosted_room_repository_record_member_home_write
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.record_attempt_home",
        sqlite_hosted_room_repository_record_attempt_home
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.record_attempt_home.<locals>.write",
        sqlite_hosted_room_repository_record_attempt_home_write
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.create_room",
        sqlite_hosted_room_repository_create_room
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.create_room.<locals>.write",
        sqlite_hosted_room_repository_create_room_write
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.rename_room",
        sqlite_hosted_room_repository_rename_room
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.rename_room.<locals>.write",
        sqlite_hosted_room_repository_rename_room_write
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.replace_members",
        sqlite_hosted_room_repository_replace_members
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.replace_members.<locals>.write",
        sqlite_hosted_room_repository_replace_members_write
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.append_event",
        sqlite_hosted_room_repository_append_event
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.append_event.<locals>.<lambda>",
        sqlite_hosted_room_repository_append_event_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.save_room_settings",
        sqlite_hosted_room_repository_save_room_settings
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.save_room_settings.<locals>.write",
        sqlite_hosted_room_repository_save_room_settings_write
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.disband_room",
        sqlite_hosted_room_repository_disband_room
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.disband_room.<locals>.write",
        sqlite_hosted_room_repository_disband_room_write
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.claim_authority",
        sqlite_hosted_room_repository_claim_authority
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.claim_authority.<locals>.write",
        sqlite_hosted_room_repository_claim_authority_write
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.claim_router_call",
        sqlite_hosted_room_repository_claim_router_call
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.claim_router_call.<locals>.write",
        sqlite_hosted_room_repository_claim_router_call_write
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.release_router_call",
        sqlite_hosted_room_repository_release_router_call
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.release_router_call.<locals>.write",
        sqlite_hosted_room_repository_release_router_call_write
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.prune_disbanded_rooms",
        sqlite_hosted_room_repository_prune_disbanded_rooms
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.prune_disbanded_rooms.<locals>.<lambda>",
        sqlite_hosted_room_repository_prune_disbanded_rooms_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.owner",
        sqlite_hosted_room_repository_owner
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.owned_rooms",
        sqlite_hosted_room_repository_owned_rooms
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.probe_room_owner",
        sqlite_hosted_room_repository_probe_room_owner
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.member_homes",
        sqlite_hosted_room_repository_member_homes
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.attempt_home",
        sqlite_hosted_room_repository_attempt_home
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.stopping_attempt_homes",
        sqlite_hosted_room_repository_stopping_attempt_homes
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.transport_binding",
        sqlite_hosted_room_repository_transport_binding
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.member_authorized",
        sqlite_hosted_room_repository_member_authorized
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.list_rooms",
        sqlite_hosted_room_repository_list_rooms
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.list_rooms.<locals>.read",
        sqlite_hosted_room_repository_list_rooms_read
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.room_state",
        sqlite_hosted_room_repository_room_state
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.room_state.<locals>.read",
        sqlite_hosted_room_repository_room_state_read
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.read_events",
        sqlite_hosted_room_repository_read_events
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.read_events.<locals>.<lambda>",
        sqlite_hosted_room_repository_read_events_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.probe_hosted_room",
        sqlite_hosted_room_repository_probe_hosted_room
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.group_chat_rooms",
        sqlite_hosted_room_repository_group_chat_rooms
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.latest_event_payload",
        sqlite_hosted_room_repository_latest_event_payload
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.latest_event_payload.<locals>.<lambda>",
        sqlite_hosted_room_repository_latest_event_payload_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.event_by_id",
        sqlite_hosted_room_repository_event_by_id
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.event_by_id.<locals>.<lambda>",
        sqlite_hosted_room_repository_event_by_id_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.fenced_room_ids",
        sqlite_hosted_room_repository_fenced_room_ids
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.fenced_room_ids.<locals>.<lambda>",
        sqlite_hosted_room_repository_fenced_room_ids_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.record_room_handoff",
        sqlite_hosted_room_repository_record_room_handoff
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.record_room_handoff.<locals>.<lambda>",
        sqlite_hosted_room_repository_record_room_handoff_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.handed_room_ids",
        sqlite_hosted_room_repository_handed_room_ids
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.handed_room_ids.<locals>.<lambda>",
        sqlite_hosted_room_repository_handed_room_ids_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.import_fenced_rooms",
        sqlite_hosted_room_repository_import_fenced_rooms
    ),
    code!(
        "persistence.sqlite.gateway.hosted_rooms:SQLiteHostedRoomRepository.import_fenced_rooms.<locals>.<lambda>",
        sqlite_hosted_room_repository_import_fenced_rooms_lambda
    ),
];
