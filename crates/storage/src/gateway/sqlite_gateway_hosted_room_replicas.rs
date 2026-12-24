//! `persistence.sqlite.gateway.hosted_room_replicas` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.gateway.hosted_room_replicas:_as_int`
fn as_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if world
            .is_instance(
                &value,
                &Val::tuple([
                    world.name("builtins:int")?,
                    world.name("builtins:float")?,
                    world.name("builtins:str")?,
                ]),
            )
            .await?
        {
            return call(world, "builtins:int", Args::new([value.clone()])).await;
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:ValueError",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("expected numeric/string int value, got ");
                    shown_1 += &shown(
                        world,
                        &world
                            .get(
                                &call(world, "builtins:type", Args::new([value.clone()])).await?,
                                "__name__",
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_1)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `persistence.sqlite.gateway.hosted_room_replicas:_as_float`
fn as_float(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let default = locals.take("default");
        if value.is_none()
            || (equal(world, &value, &text("")).await?)
            || matches!(value.clone(), Val::Bool(false))
        {
            return Ok(default.clone());
        }
        if world
            .is_instance(
                &value,
                &Val::tuple([
                    world.name("builtins:int")?,
                    world.name("builtins:float")?,
                    world.name("builtins:str")?,
                ]),
            )
            .await?
        {
            return Ok({
                let first_1 = call(world, "builtins:float", Args::new([value.clone()])).await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    default.clone()
                }
            });
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:ValueError",
                Args::new([{
                    let mut shown_2 = String::new();
                    shown_2.push_str("expected numeric/string float value, got ");
                    shown_2 += &shown(
                        world,
                        &world
                            .get(
                                &call(world, "builtins:type", Args::new([value.clone()])).await?,
                                "__name__",
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_2)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `persistence.sqlite.gateway.hosted_room_replicas:_initialize_replica_schema`
fn initialize_replica_schema(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        world.call(&conn, "execute", Args::new([text("CREATE TABLE IF NOT EXISTS hosted_room_replicas (\n            room_id TEXT PRIMARY KEY, name TEXT NOT NULL, members_json TEXT NOT NULL,\n            authority_gateway_id TEXT NOT NULL,\n            authority_epoch INTEGER NOT NULL CHECK (authority_epoch >= 1),\n            last_seq INTEGER NOT NULL DEFAULT 0 CHECK (last_seq >= 0),\n            latest_seq INTEGER NOT NULL DEFAULT 0, event_bytes INTEGER NOT NULL DEFAULT 0,\n            created_at REAL NOT NULL, updated_at REAL NOT NULL\n        )")])).await?;
        world.call(&conn, "execute", Args::new([text("CREATE TABLE IF NOT EXISTS hosted_room_replica_events (\n            room_id TEXT NOT NULL, seq INTEGER NOT NULL CHECK (seq >= 1), event_id TEXT NOT NULL,\n            kind TEXT NOT NULL, actor_json TEXT NOT NULL, authority_epoch INTEGER,\n            payload_json TEXT NOT NULL, created_at REAL NOT NULL,\n            PRIMARY KEY (room_id, seq)\n        )")])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_replicas:_replica_schema_ready`
fn replica_schema_ready(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        Ok({
            let first_1 = call(
                world,
                "persistence.sqlite.gateway.hosted_room_replicas:table_exists",
                Args::new([conn.clone(), text("hosted_room_replicas")]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_replicas:table_exists",
                    Args::new([conn.clone(), text("hosted_room_replica_events")]),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

/// `persistence.sqlite.gateway.hosted_room_replicas:<lambda>:72`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        Ok(call(
            world,
            "persistence.sqlite.gateway.hosted_room_replicas:_initialize_replica_schema",
            Args::new([conn.clone()]),
        )
        .await?)
    })
}

/// `persistence.sqlite.gateway.hosted_room_replicas:_append_control_event`
fn append_control_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let seq = locals.take("seq");
        let epoch = locals.take("epoch");
        let event = locals.take("event");
        let now = locals.take("now");
        let [part_1, part_2, part_3, part_4] = unpack(world, &event).await?;
        let event_id = part_1;
        let kind = part_2;
        let actor_json = part_3;
        let payload_json = part_4;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    world
                        .look_up(
                            "persistence.sqlite.gateway.hosted_room_replicas:_INSERT_ROOM_EVENT",
                        )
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
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_replicas:_replica_row_state`
fn replica_row_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT authority_gateway_id, authority_epoch, last_seq, latest_seq, event_bytes\n             FROM hosted_room_replicas WHERE room_id=?"), Val::tuple([room_id.clone()])])).await?, "fetchone", Args::default()).await?;
        if row.is_none() {
            let count = item(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([text("SELECT COUNT(*) FROM hosted_room_replicas")]),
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
                &call(world, "builtins:int", Args::new([count.clone()])).await?,
                &world
                    .look_up("persistence.sqlite.gateway.hosted_room_replicas:MAX_REPLICA_ROOMS")
                    .await?,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_replicas:ReplicaError",
                        Args::new([text("replica room capacity exhausted")]),
                    )
                    .await?,
                )
                .await);
            }
            return Ok(Val::tuple([
                Val::None,
                Val::Int(0),
                Val::Int(0),
                Val::Int(0),
            ]));
        }
        Ok(Val::tuple([
            row.clone(),
            call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &text("authority_epoch")).await?]),
            )
            .await?,
            call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &text("last_seq")).await?]),
            )
            .await?,
            call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &text("event_bytes")).await?]),
            )
            .await?,
        ]))
    })
}

/// `persistence.sqlite.gateway.hosted_room_replicas:_store_replica`
fn store_replica(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let row = locals.take("row");
        let room_id = locals.take("room_id");
        let room_name = locals.take("room_name");
        let members_json = locals.take("members_json");
        let page = locals.take("page");
        let new_last = locals.take("new_last");
        let added_bytes = locals.take("added_bytes");
        let now = locals.take("now");
        let page_latest = call(
            world,
            "builtins:max",
            Args::new([
                if !world.get(&page, "latest_seq").await?.is_none() {
                    world.get(&page, "latest_seq").await?
                } else {
                    new_last.clone()
                },
                new_last.clone(),
            ]),
        )
        .await?;
        let authority = Val::tuple([
            world.get(&page, "authority_gateway_id").await?,
            world.get(&page, "authority_epoch").await?,
        ]);
        if row.is_none() {
            world.call(&conn, "execute", Args::new([text("INSERT INTO hosted_room_replicas (room_id, name, members_json,\n                authority_gateway_id, authority_epoch, last_seq, latest_seq, event_bytes,\n                created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"), Val::tuple({ let mut all_1 = Vec::new();
all_1.push(room_id.clone());
all_1.push(room_name.clone());
all_1.push(members_json.clone());
all_1.extend(world.items(&authority).await?);
all_1.push(new_last.clone());
all_1.push(page_latest.clone());
all_1.push(added_bytes.clone());
all_1.push(now.clone());
all_1.push(now.clone());
all_1 })])).await?;
            return Ok(page_latest.clone());
        }
        let mut stored_latest = call(
            world,
            "builtins:int",
            Args::new([item(world, &row, &text("latest_seq")).await?]),
        )
        .await?;
        if ordered(
            world,
            &Val::tuple([
                world.get(&page, "authority_epoch").await?,
                page_latest.clone(),
            ]),
            &Val::tuple([
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &text("authority_epoch")).await?]),
                )
                .await?,
                stored_latest.clone(),
            ]),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            world.call(&conn, "execute", Args::new([text("UPDATE hosted_room_replicas SET name=?, members_json=?, latest_seq=? WHERE room_id=?"), Val::tuple([room_name.clone(), members_json.clone(), page_latest.clone(), room_id.clone()])])).await?;
            stored_latest = page_latest.clone();
        }
        let latest_seq = call(
            world,
            "builtins:max",
            Args::new([stored_latest.clone(), new_last.clone()]),
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("UPDATE hosted_room_replicas SET authority_gateway_id=?, authority_epoch=?, last_seq=?,\n            latest_seq=?, event_bytes=event_bytes+?, updated_at=? WHERE room_id=?"), Val::tuple({ let mut all_2 = Vec::new();
all_2.extend(world.items(&authority).await?);
all_2.push(new_last.clone());
all_2.push(latest_seq.clone());
all_2.push(added_bytes.clone());
all_2.push(now.clone());
all_2.push(room_id.clone());
all_2 })])).await?;
        Ok(latest_seq.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_room_replicas:SQLiteHostedRoomReplicaRepository.__init__`
fn sqlite_hosted_room_replica_repository_init(mut locals: Locals) -> BoxFuture<'static, Result> {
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
                    "persistence.sqlite.gateway.hosted_room_replicas:HostedFiles",
                    Args::new([
                        store.clone(),
                        Val::tuple([
                            world
                                .look_up(
                                    "persistence.sqlite.gateway.hosted_room_replicas:ROOMS_STEP",
                                )
                                .await?,
                            world
                                .look_up(
                                    "persistence.sqlite.gateway.hosted_room_replicas:REPLICA_STEP",
                                )
                                .await?,
                        ]),
                    ]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_room_files",
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_replicas:HostedFiles",
                    Args::new([
                        store.clone(),
                        Val::tuple([world
                            .look_up("persistence.sqlite.gateway.hosted_room_replicas:ROOMS_STEP")
                            .await?]),
                    ]),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_replicas:SQLiteHostedRoomReplicaRepository.ingest_page`
fn sqlite_hosted_room_replica_repository_ingest_page(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let room_name = locals.shared("room_name");
        let members_json = locals.shared("members_json");
        let page = locals.shared("page");
        let now = locals.shared("now");
        let events = Shared::of(
            call(
                world,
                "builtins:list",
                Args::new([world.get(&page.get(), "events").await?]),
            )
            .await?,
        );
        let authority = {
            let new_1 = NewDict::default();
            new_1.put(
                text("gateway_id"),
                world.get(&page.get(), "authority_gateway_id").await?,
            );
            new_1.put(
                text("epoch"),
                world.get(&page.get(), "authority_epoch").await?,
            );
            new_1.done()
        };
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_replicas:clock",
                Args::new([now.get()]),
            )
            .await?,
        );
        let write = world.closure("persistence.sqlite.gateway.hosted_room_replicas:SQLiteHostedRoomReplicaRepository.ingest_page.<locals>.write", &[], sqlite_hosted_room_replica_repository_ingest_page_write, vec![Param { name: "conn", kind: "", default: None }], &[("events", &events), ("members_json", &members_json), ("now", &now), ("page", &page), ("room_id", &room_id), ("room_name", &room_name)]);
        let mut new_last = Val::None;
        let mut ingested = Val::None;
        let mut latest_seq = Val::None;
        let scope_2 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_replicas:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            let [part_4, part_5, part_6] = unpack(
                world,
                &world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_write",
                        Args::new([placement.clone(), write.clone()])
                            .with("immediate", Val::Bool(true)),
                    )
                    .await?,
            )
            .await?;
            new_last = part_4;
            ingested = part_5;
            latest_seq = part_6;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_2, done_3).await?;
        Ok({
            let new_7 = NewDict::default();
            new_7.put(text("room_id"), room_id.get());
            new_7.put(text("stored_seq"), new_last.clone());
            new_7.put(text("ingested"), ingested.clone());
            new_7.put(text("authority"), authority.clone());
            new_7.put(
                text("caught_up"),
                Val::Bool(ordered(world, &new_last, &latest_seq, std::cmp::Ordering::is_ge).await?),
            );
            new_7.done()
        })
    })
}

/// `persistence.sqlite.gateway.hosted_room_replicas:SQLiteHostedRoomReplicaRepository.ingest_page.<locals>.write`
fn sqlite_hosted_room_replica_repository_ingest_page_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let events = locals.shared("events");
        let members_json = locals.shared("members_json");
        let now = locals.shared("now");
        let page = locals.shared("page");
        let room_id = locals.shared("room_id");
        let room_name = locals.shared("room_name");
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_replicas:_initialize_replica_schema",
            Args::new([conn.clone()]),
        )
        .await?;
        let [part_1, part_2, part_3, part_4] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.gateway.hosted_room_replicas:_replica_row_state",
                Args::new([conn.clone(), room_id.get()]),
            )
            .await?,
        )
        .await?;
        let row = part_1;
        let stored_epoch = part_2;
        let last_seq = part_3;
        let stored_bytes = part_4;
        if ordered(
            world,
            &world.get(&page.get(), "authority_epoch").await?,
            &stored_epoch,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_replicas:ReplicaEpochRegressionError",
                    Args::new([text(
                        "page authority epoch is older than the stored replica epoch",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let new_events = list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &events.get()).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let e = thing_7;
                if !(ordered(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_replicas:_as_int",
                        Args::new([item(world, &e, &text("seq")).await?]),
                    )
                    .await?,
                    &last_seq,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
                {
                    continue;
                }
                all_5.push(e.clone());
            }
            all_5
        });
        if world.is_true(&new_events).await?
            && (!equal(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_replicas:_as_int",
                    Args::new([item(
                        world,
                        &item(world, &new_events, &Val::Int(0)).await?,
                        &text("seq"),
                    )
                    .await?]),
                )
                .await?,
                &op(world, Op::Add, &last_seq, &Val::Int(1)).await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_replicas:ReplicaGapError",
                    Args::new([text("page skips sequences the replica has not stored")]),
                )
                .await?,
            )
            .await);
        }
        let mut added_bytes = Val::Int(0);
        let mut each_8 = Each::of(world, &new_events).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let event = thing_9;
            let event_dict = call(world, "builtins:dict", Args::new([event.clone()])).await?;
            let size = call(
                world,
                "persistence.sqlite.gateway.hosted_room_replicas:_event_bytes",
                Args::new([event_dict.clone()]),
            )
            .await?;
            if ordered(
                world,
                &op(
                    world,
                    Op::Add,
                    &op(world, Op::Add, &stored_bytes, &added_bytes).await?,
                    &size,
                )
                .await?,
                &world
                    .look_up(
                        "persistence.sqlite.gateway.hosted_room_replicas:MAX_REPLICA_EVENT_BYTES",
                    )
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_replicas:ReplicaError",
                        Args::new([text("replica event storage exhausted")]),
                    )
                    .await?,
                )
                .await);
            }
            world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.gateway.hosted_room_replicas:_INSERT_REPLICA_EVENT").await?, Val::tuple([room_id.get(), call(world, "persistence.sqlite.gateway.hosted_room_replicas:_as_int", Args::new([item(world, &event, &text("seq")).await?])).await?, item(world, &event, &text("event_id")).await?, item(world, &event, &text("kind")).await?, call(world, "persistence.sqlite.gateway.hosted_room_replicas:_actor_json", Args::new([item(world, &event, &text("actor")).await?])).await?, world.call(&event, "get", Args::new([text("authority_epoch")])).await?, call(world, "persistence.sqlite.gateway.hosted_room_replicas:_payload_json", Args::new([item(world, &event, &text("payload")).await?])).await?, call(world, "persistence.sqlite.gateway.hosted_room_replicas:_as_float", Args::new([world.call(&event, "get", Args::new([text("created_at")])).await?, now.get()])).await?])])).await?;
            added_bytes = change(world, Op::Add, &added_bytes, &size).await?;
        }
        let new_last = if world.is_true(&new_events).await? {
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_replicas:_as_int",
                Args::new([item(
                    world,
                    &item(world, &new_events, &Val::Int(-1)).await?,
                    &text("seq"),
                )
                .await?]),
            )
            .await?
        } else {
            last_seq.clone()
        };
        let latest_seq = call(
            world,
            "persistence.sqlite.gateway.hosted_room_replicas:_store_replica",
            Args::new([conn.clone()])
                .with("row", row.clone())
                .with("room_id", room_id.get())
                .with("room_name", room_name.get())
                .with("members_json", members_json.get())
                .with("page", page.get())
                .with("new_last", new_last.clone())
                .with("added_bytes", added_bytes.clone())
                .with("now", now.get()),
        )
        .await?;
        Ok(Val::tuple([
            new_last.clone(),
            call(world, "builtins:len", Args::new([new_events.clone()])).await?,
            latest_seq.clone(),
        ]))
    })
}

/// `persistence.sqlite.gateway.hosted_room_replicas:SQLiteHostedRoomReplicaRepository.promote_replica`
fn sqlite_hosted_room_replica_repository_promote_replica(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let local_gateway_id = locals.take("local_gateway_id");
        let reason = locals.shared("reason");
        let now = locals.shared("now");
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_replicas:clock",
                Args::new([now.get()]),
            )
            .await?,
        );
        let local_gateway = Shared::of(local_gateway_id.clone());
        let write = world.closure("persistence.sqlite.gateway.hosted_room_replicas:SQLiteHostedRoomReplicaRepository.promote_replica.<locals>.write", &[], sqlite_hosted_room_replica_repository_promote_replica_write, vec![Param { name: "conn", kind: "", default: None }], &[("local_gateway", &local_gateway), ("now", &now), ("reason", &reason), ("room_id", &room_id)]);
        let mut previous_gateway = Val::None;
        let mut previous_epoch = Val::None;
        let mut target_epoch = Val::None;
        let mut claim_seq = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_replicas:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4, part_5, part_6] = unpack(
                world,
                &world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_write",
                        Args::new([placement.clone(), write.clone()])
                            .with("immediate", Val::Bool(true)),
                    )
                    .await?,
            )
            .await?;
            previous_gateway = part_3;
            previous_epoch = part_4;
            target_epoch = part_5;
            claim_seq = part_6;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok({
            let new_7 = NewDict::default();
            new_7.put(text("room_id"), room_id.get());
            new_7.put(text("authority_gateway_id"), local_gateway.get());
            new_7.put(text("authority_epoch"), target_epoch.clone());
            new_7.put(text("previous_gateway_id"), previous_gateway.clone());
            new_7.put(text("previous_epoch"), previous_epoch.clone());
            new_7.put(text("claim_seq"), claim_seq.clone());
            new_7.put(text("latest_seq"), claim_seq.clone());
            new_7.done()
        })
    })
}

/// `persistence.sqlite.gateway.hosted_room_replicas:SQLiteHostedRoomReplicaRepository.promote_replica.<locals>.write`
fn sqlite_hosted_room_replica_repository_promote_replica_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let local_gateway = locals.shared("local_gateway");
        let now = locals.shared("now");
        let reason = locals.shared("reason");
        let room_id = locals.shared("room_id");
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_replicas:_initialize_replica_schema",
            Args::new([conn.clone()]),
        )
        .await?;
        let replica = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.gateway.hosted_room_replicas:_SELECT_REPLICA").await?, Val::tuple([room_id.get()])])).await?, "fetchone", Args::default()).await?;
        if replica.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_replicas:ReplicaError",
                    Args::new([text("replica not found")]),
                )
                .await?,
            )
            .await);
        }
        if equal(
            world,
            &item(world, &replica, &text("authority_gateway_id")).await?,
            &local_gateway.get(),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_replicas:ReplicaError",
                    Args::new([text("this gateway already holds the room authority")]),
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
                                    text("SELECT 1 FROM hosted_rooms WHERE room_id=?"),
                                    Val::tuple([room_id.get()]),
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
                    "persistence.sqlite.gateway.hosted_room_replicas:RoomConflictError",
                    Args::new([text(
                        "room_id already exists in the local authoritative store",
                    )]),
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
                                    text("SELECT 1 FROM hosted_room_retired_ids WHERE room_id=?"),
                                    Val::tuple([room_id.get()]),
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
                    "persistence.sqlite.gateway.hosted_room_replicas:RoomConflictError",
                    Args::new([text("room_id belongs to a disbanded room")]),
                )
                .await?,
            )
            .await);
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &replica, &text("authority_gateway_id")).await?]),
                )
                .await?,
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &replica, &text("authority_epoch")).await?]),
                )
                .await?,
            ]),
        )
        .await?;
        let previous_gateway = part_1;
        let previous_epoch = part_2;
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                op(world, Op::Add, &previous_epoch, &Val::Int(1)).await?,
                op(
                    world,
                    Op::Add,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &replica, &text("last_seq")).await?]),
                    )
                    .await?,
                    &Val::Int(1),
                )
                .await?,
            ]),
        )
        .await?;
        let target_epoch = part_3;
        let claim_seq = part_4;
        let claim = call(
            world,
            "persistence.sqlite.gateway.hosted_room_replicas:_control_event",
            Args::new([text("claimed"), target_epoch.clone(), {
                let new_5 = NewDict::default();
                new_5.put(text("previous_gateway_id"), previous_gateway.clone());
                new_5.put(text("authority_gateway_id"), local_gateway.get());
                new_5.put(text("authority_epoch"), target_epoch.clone());
                new_5.put(text("promoted_from_replica"), Val::Bool(true));
                new_5.put(text("reason"), reason.get());
                new_5.done()
            }]),
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("INSERT INTO hosted_rooms\n                   (room_id, name, members_json, authority_gateway_id, authority_epoch, next_seq, event_bytes,\n                    revision, created_at, updated_at, disbanded_at)\n                   VALUES (?, ?, ?, ?, ?, ?, ?, 1, ?, ?, NULL)"), Val::tuple([room_id.get(), item(world, &replica, &text("name")).await?, item(world, &replica, &text("members_json")).await?, local_gateway.get(), target_epoch.clone(), op(world, Op::Add, &claim_seq, &Val::Int(1)).await?, op(world, Op::Add, &call(world, "builtins:int", Args::new([item(world, &replica, &text("event_bytes")).await?])).await?, &call(world, "persistence.sqlite.gateway.hosted_room_replicas:utf8_len", Args::default().all(&claim, world).await?).await?).await?, now.get(), now.get()])])).await?;
        world.call(&conn, "execute", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("INSERT INTO hosted_room_events ");
shown_6 += &shown(world, &world.look_up("persistence.sqlite.gateway.hosted_room_replicas:_EVENT_COLUMNS").await?, ' ', "").await?;
shown_6.push_str("\n                   SELECT room_id, seq, event_id, kind, actor_json, authority_epoch, payload_json, created_at\n                     FROM hosted_room_replica_events WHERE room_id=?");
Val::from(shown_6) }, Val::tuple([room_id.get()])])).await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_replicas:_append_control_event",
            Args::new([
                conn.clone(),
                room_id.get(),
                claim_seq.clone(),
                target_epoch.clone(),
                claim.clone(),
                now.get(),
            ]),
        )
        .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("DELETE FROM hosted_room_replica_events WHERE room_id=?"),
                    Val::tuple([room_id.get()]),
                ]),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("DELETE FROM hosted_room_replicas WHERE room_id=?"),
                    Val::tuple([room_id.get()]),
                ]),
            )
            .await?;
        Ok(Val::tuple([
            previous_gateway.clone(),
            previous_epoch.clone(),
            target_epoch.clone(),
            claim_seq.clone(),
        ]))
    })
}

/// `persistence.sqlite.gateway.hosted_room_replicas:SQLiteHostedRoomReplicaRepository.demote_room`
fn sqlite_hosted_room_replica_repository_demote_room(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let observed_gateway_id = locals.shared("observed_gateway_id");
        let observed_epoch = locals.shared("observed_epoch");
        let local_gateway_id = locals.take("local_gateway_id");
        let now = locals.shared("now");
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_replicas:clock",
                Args::new([now.get()]),
            )
            .await?,
        );
        let local_gateway = Shared::of(local_gateway_id.clone());
        let write = world.closure("persistence.sqlite.gateway.hosted_room_replicas:SQLiteHostedRoomReplicaRepository.demote_room.<locals>.write", &[], sqlite_hosted_room_replica_repository_demote_room_write, vec![Param { name: "conn", kind: "", default: None }], &[("local_gateway", &local_gateway), ("now", &now), ("observed_epoch", &observed_epoch), ("observed_gateway_id", &observed_gateway_id), ("room_id", &room_id)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_replicas:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_room_files").await?,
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

/// `persistence.sqlite.gateway.hosted_room_replicas:SQLiteHostedRoomReplicaRepository.demote_room.<locals>.write`
fn sqlite_hosted_room_replica_repository_demote_room_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let local_gateway = locals.shared("local_gateway");
        let now = locals.shared("now");
        let observed_epoch = locals.shared("observed_epoch");
        let observed_gateway_id = locals.shared("observed_gateway_id");
        let room_id = locals.shared("room_id");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT authority_gateway_id, authority_epoch, next_seq\n                     FROM hosted_rooms WHERE room_id=? AND disbanded_at IS NULL"), Val::tuple([room_id.get()])])).await?, "fetchone", Args::default()).await?;
        if row.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_replicas:ReplicaError",
                    Args::new([text("room not found in the local authoritative store")]),
                )
                .await?,
            )
            .await);
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &row, &text("authority_gateway_id")).await?]),
                )
                .await?,
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &text("authority_epoch")).await?]),
                )
                .await?,
            ]),
        )
        .await?;
        let current_gateway = part_1;
        let current_epoch = part_2;
        if (equal(world, &current_gateway, &observed_gateway_id.get()).await?)
            && (equal(world, &current_epoch, &observed_epoch.get()).await?)
        {
            return Ok({
                let new_3 = NewDict::default();
                new_3.put(text("room_id"), room_id.get());
                new_3.put(text("authority_gateway_id"), current_gateway.clone());
                new_3.put(text("authority_epoch"), current_epoch.clone());
                new_3.put(text("idempotent"), Val::Bool(true));
                new_3.done()
            });
        }
        if ordered(
            world,
            &observed_epoch.get(),
            &current_epoch,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_replicas:ReplicaEpochRegressionError",
                    Args::new([text(
                        "observed epoch does not supersede the stored authority",
                    )]),
                )
                .await?,
            )
            .await);
        }
        if !equal(world, &current_gateway, &local_gateway.get()).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_replicas:ReplicaError",
                    Args::new([text("room is not locally authoritative; nothing to demote")]),
                )
                .await?,
            )
            .await);
        }
        let lost = call(
            world,
            "persistence.sqlite.gateway.hosted_room_replicas:_control_event",
            Args::new([text("lost"), observed_epoch.get(), {
                let new_4 = NewDict::default();
                new_4.put(text("previous_gateway_id"), current_gateway.clone());
                new_4.put(text("authority_gateway_id"), observed_gateway_id.get());
                new_4.put(text("authority_epoch"), observed_epoch.get());
                new_4.done()
            }]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_replicas:_append_control_event",
            Args::new([
                conn.clone(),
                room_id.get(),
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &text("next_seq")).await?]),
                )
                .await?,
                observed_epoch.get(),
                lost.clone(),
                now.get(),
            ]),
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("UPDATE hosted_rooms\n                      SET authority_gateway_id=?, authority_epoch=?, next_seq=next_seq+1, revision=revision+1, updated_at=?\n                    WHERE room_id=?"), Val::tuple([observed_gateway_id.get(), observed_epoch.get(), now.get(), room_id.get()])])).await?;
        Ok({
            let new_5 = NewDict::default();
            new_5.put(text("room_id"), room_id.get());
            new_5.put(text("authority_gateway_id"), observed_gateway_id.get());
            new_5.put(text("authority_epoch"), observed_epoch.get());
            new_5.put(text("idempotent"), Val::Bool(false));
            new_5.done()
        })
    })
}

/// `persistence.sqlite.gateway.hosted_room_replicas:SQLiteHostedRoomReplicaRepository.replica_state`
fn sqlite_hosted_room_replica_repository_replica_state(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_replicas:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
row = world.call(&world.get(&this, "_files").await?, "_hosted_read", Args::new([placement.clone(), world.closure("persistence.sqlite.gateway.hosted_room_replicas:SQLiteHostedRoomReplicaRepository.replica_state.<locals>.<lambda>", &[], sqlite_hosted_room_replica_repository_replica_state_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("room_id", &room_id)])])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        if row.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_replicas:ReplicaError",
                    Args::new([text("replica not found")]),
                )
                .await?,
            )
            .await);
        }
        Ok({
            let new_3 = NewDict::default();
            new_3.put(text("room_id"), item(world, &row, &text("room_id")).await?);
            new_3.put(text("name"), item(world, &row, &text("name")).await?);
            new_3.put(
                text("members"),
                call(
                    world,
                    "json:loads",
                    Args::new([item(world, &row, &text("members_json")).await?]),
                )
                .await?,
            );
            new_3.put(text("authority"), {
                let new_4 = NewDict::default();
                new_4.put(
                    text("gateway_id"),
                    item(world, &row, &text("authority_gateway_id")).await?,
                );
                new_4.put(
                    text("epoch"),
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &row, &text("authority_epoch")).await?]),
                    )
                    .await?,
                );
                new_4.done()
            });
            new_3.put(
                text("last_seq"),
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &text("last_seq")).await?]),
                )
                .await?,
            );
            new_3.put(
                text("latest_seq"),
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &text("latest_seq")).await?]),
                )
                .await?,
            );
            new_3.put(
                text("event_bytes"),
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &text("event_bytes")).await?]),
                )
                .await?,
            );
            new_3.put(
                text("created_at"),
                call(
                    world,
                    "builtins:float",
                    Args::new([item(world, &row, &text("created_at")).await?]),
                )
                .await?,
            );
            new_3.put(
                text("updated_at"),
                call(
                    world,
                    "builtins:float",
                    Args::new([item(world, &row, &text("updated_at")).await?]),
                )
                .await?,
            );
            new_3.done()
        })
    })
}

/// `persistence.sqlite.gateway.hosted_room_replicas:SQLiteHostedRoomReplicaRepository.replica_state.<locals>.<lambda>`
fn sqlite_hosted_room_replica_repository_replica_state_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.shared("room_id");
        Ok(world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.gateway.hosted_room_replicas:_SELECT_REPLICA").await?, Val::tuple([room_id.get()])])).await?, "fetchone", Args::default()).await?)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.gateway.hosted_room_replicas:_as_int",
        as_int
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_replicas:_as_float",
        as_float
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_replicas:_initialize_replica_schema",
        initialize_replica_schema
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_replicas:_replica_schema_ready",
        replica_schema_ready
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_replicas:<lambda>:72",
        lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_replicas:_append_control_event",
        append_control_event
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_replicas:_replica_row_state",
        replica_row_state
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_replicas:_store_replica",
        store_replica
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_replicas:SQLiteHostedRoomReplicaRepository.__init__",
        sqlite_hosted_room_replica_repository_init
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_replicas:SQLiteHostedRoomReplicaRepository.ingest_page",
        sqlite_hosted_room_replica_repository_ingest_page
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_replicas:SQLiteHostedRoomReplicaRepository.ingest_page.<locals>.write",
        sqlite_hosted_room_replica_repository_ingest_page_write
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_replicas:SQLiteHostedRoomReplicaRepository.promote_replica",
        sqlite_hosted_room_replica_repository_promote_replica
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_replicas:SQLiteHostedRoomReplicaRepository.promote_replica.<locals>.write",
        sqlite_hosted_room_replica_repository_promote_replica_write
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_replicas:SQLiteHostedRoomReplicaRepository.demote_room",
        sqlite_hosted_room_replica_repository_demote_room
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_replicas:SQLiteHostedRoomReplicaRepository.demote_room.<locals>.write",
        sqlite_hosted_room_replica_repository_demote_room_write
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_replicas:SQLiteHostedRoomReplicaRepository.replica_state",
        sqlite_hosted_room_replica_repository_replica_state
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_replicas:SQLiteHostedRoomReplicaRepository.replica_state.<locals>.<lambda>",
        sqlite_hosted_room_replica_repository_replica_state_lambda
    ),
];
