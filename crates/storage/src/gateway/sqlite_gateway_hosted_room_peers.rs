//! `persistence.sqlite.gateway.hosted_room_peers` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.gateway.hosted_room_peers:_owe_revoke_locked`
fn owe_revoke_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let member_id = locals.take("member_id");
        let target_url = locals.take("target_url");
        let grant = locals.take("grant");
        let mut expires_at = locals.take("expires_at");
        let now = locals.take("now");
        let held = locals.take("held");
        expires_at = call(
            world,
            "builtins:min",
            Args::new([
                call(world, "builtins:float", Args::new([expires_at.clone()])).await?,
                op(
                    world,
                    Op::Add,
                    &now,
                    &world
                        .get(
                            &world
                                .look_up("persistence.sqlite.gateway.hosted_room_peers:_bounds")
                                .await?,
                            "MAX_OWED_REVOKE_SECONDS",
                        )
                        .await?,
                )
                .await?,
            ]),
        )
        .await?;
        let digest = call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:grant_digest",
            Args::new([grant.clone()]),
        )
        .await?;
        let member = Val::tuple([room_id.clone(), member_id.clone()]);
        if !world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM hosted_room_owed_revokes WHERE room_id=? AND member_id=? AND grant_digest=?"), Val::tuple({ let mut all_1 = Vec::new();
all_1.extend(world.items(&member).await?);
all_1.push(digest.clone());
all_1 })])).await?, "fetchone", Args::default()).await?.is_none() {
return Ok(Val::None);
}
        let owed = call(world, "builtins:int", Args::new([item(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT COUNT(*) FROM hosted_room_owed_revokes WHERE room_id=? AND member_id=?"), member.clone()])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?])).await?;
        if ordered(
            world,
            &owed,
            &world
                .get(
                    &world
                        .look_up("persistence.sqlite.gateway.hosted_room_peers:_bounds")
                        .await?,
                    "MAX_OWED_REVOKES_PER_MEMBER",
                )
                .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            if world.is_true(&held).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_peers:HostedRoomError",
                        Args::new([text("too many held group chat grant revokes")]),
                    )
                    .await?,
                )
                .await);
            }
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_peers:OwedRevokesFullError",
                    Args::new([text("too many owed revokes for this group chat member")]),
                )
                .await?,
            )
            .await);
        }
        if ordered(
            world,
            &call(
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
                                    Args::new([text(
                                        "SELECT COUNT(*) FROM hosted_room_owed_revokes",
                                    )]),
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
            .await?,
            &world
                .get(
                    &world
                        .look_up("persistence.sqlite.gateway.hosted_room_peers:_bounds")
                        .await?,
                    "MAX_OWED_REVOKES",
                )
                .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("DELETE FROM hosted_room_owed_revokes WHERE expires_at<=?"),
                        Val::tuple([now.clone()]),
                    ]),
                )
                .await?;
            if ordered(
                world,
                &call(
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
                                        Args::new([text(
                                            "SELECT COUNT(*) FROM hosted_room_owed_revokes",
                                        )]),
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
                .await?,
                &world
                    .get(
                        &world
                            .look_up("persistence.sqlite.gateway.hosted_room_peers:_bounds")
                            .await?,
                        "MAX_OWED_REVOKES",
                    )
                    .await?,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_peers:OwedRevokesFullError",
                        Args::new([text("too many owed room grant revokes")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    world
                        .look_up("persistence.sqlite.gateway.hosted_room_peers:_OWE_REVOKE")
                        .await?,
                    Val::tuple([
                        room_id.clone(),
                        member_id.clone(),
                        digest.clone(),
                        target_url.clone(),
                        grant.clone(),
                        expires_at.clone(),
                        now.clone(),
                        now.clone(),
                        call(world, "builtins:int", Args::new([held.clone()])).await?,
                    ]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:_reservation_superseded`
fn reservation_superseded(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let gateway_id = locals.take("gateway_id");
        let epoch = locals.take("epoch");
        let row_epoch = call(
            world,
            "builtins:int",
            Args::new([item(world, &row, &text("authority_epoch")).await?]),
        )
        .await?;
        Ok({
            let first_1 =
                Val::Bool(ordered(world, &row_epoch, &epoch, std::cmp::Ordering::is_gt).await?);
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Bool(
                    (equal(world, &row_epoch, &epoch).await?)
                        && (!equal(
                            world,
                            &call(
                                world,
                                "builtins:str",
                                Args::new(
                                    [item(world, &row, &text("authority_gateway_id")).await?],
                                ),
                            )
                            .await?,
                            &gateway_id,
                        )
                        .await?),
                )
            }
        })
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:_reservation_values`
fn reservation_values(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let claims = locals.take("claims");
        Ok(Val::tuple([
            world.get(&claims, "room_id").await?,
            world.get(&claims, "member_id").await?,
            world.get(&claims, "target_profile").await?,
            world.get(&claims, "authority_gateway_id").await?,
            call(
                world,
                "builtins:int",
                Args::new([{
                    let first_1 = world.get(&claims, "authority_epoch").await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::Int(0)
                    }
                }]),
            )
            .await?,
        ]))
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:_remote_run_identity`
fn remote_run_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        if world
            .is_instance(&record, &world.look_up("sqlite3:Row").await?)
            .await?
        {
            return call(world, "builtins:tuple", Args::new([list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.look_up("persistence.sqlite.gateway.hosted_room_peers:_REMOTE_RUN_IDENTITY_COLUMNS").await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let column = thing_3;
all_1.push(item(world, &record, &column).await?);
}
all_1 })])).await;
        }
        call(world, "builtins:tuple", Args::new([list({ let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &world.look_up("persistence.sqlite.gateway.hosted_room_peers:_REMOTE_RUN_IDENTITY_COLUMNS").await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let column = thing_6;
all_4.push(call(world, "builtins:getattr", Args::new([record.clone(), column.clone()])).await?);
}
all_4 })])).await
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.__init__`
fn sqlite_hosted_room_peer_repository_init(mut locals: Locals) -> BoxFuture<'static, Result> {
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
                    "persistence.sqlite.gateway.hosted_room_peers:HostedFiles",
                    Args::new([
                        store.clone(),
                        Val::tuple([world
                            .look_up("persistence.sqlite.gateway.hosted_room_peers:ROOMS_STEP")
                            .await?]),
                    ]),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.upsert_room_link_record`
fn sqlite_hosted_room_peer_repository_upsert_room_link_record(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let record = locals.shared("record");
        let max_links = locals.shared("max_links");
        let hold_replaced = locals.shared("hold_replaced");
        let write = world.closure("persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.upsert_room_link_record.<locals>.write", &[], sqlite_hosted_room_peer_repository_upsert_room_link_record_write, vec![Param { name: "conn", kind: "", default: None }], &[("hold_replaced", &hold_replaced), ("max_links", &max_links), ("record", &record)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:translated",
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
        if equal(world, &world.look_up("os:name").await?, &text("posix")).await? {
            let scope_3 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                world
                    .call(
                        &world
                            .call(
                                &world.get(&this, "_files").await?,
                                "path",
                                Args::new([placement.clone()]),
                            )
                            .await?,
                        "chmod",
                        Args::new([Val::Int(384)]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_3, done_4).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.upsert_room_link_record.<locals>.write`
fn sqlite_hosted_room_peer_repository_upsert_room_link_record_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let hold_replaced = locals.shared("hold_replaced");
        let max_links = locals.shared("max_links");
        let record = locals.shared("record");
        let existing = world.call(&world.call(&conn, "execute", Args::new([text("SELECT target_url, grant FROM hosted_room_links WHERE room_id=? AND member_id=?"), Val::tuple([world.get(&record.get(), "room_id").await?, world.get(&record.get(), "member_id").await?])])).await?, "fetchone", Args::default()).await?;
        if existing.is_none()
            && (ordered(
                world,
                &call(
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
                                        Args::new([text("SELECT COUNT(*) FROM hosted_room_links")]),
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
                .await?,
                &max_links.get(),
                std::cmp::Ordering::is_ge,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_peers:HostedRoomError",
                    Args::new([text("too many stored room links")]),
                )
                .await?,
            )
            .await);
        }
        if !existing.is_none()
            && world.is_true(&hold_replaced.get()).await?
            && (!equal(
                world,
                &item(world, &existing, &text("grant")).await?,
                &world.get(&record.get(), "grant").await?,
            )
            .await?)
            && (ordered(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_peers:room_grant_hard_expiry",
                    Args::new([call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &existing, &text("grant")).await?]),
                    )
                    .await?]),
                )
                .await?,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_peers:room_grant_hard_expiry",
                    Args::new([world.get(&record.get(), "grant").await?]),
                )
                .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_peers:_owe_revoke_locked",
                Args::new([conn.clone()])
                    .with("room_id", world.get(&record.get(), "room_id").await?)
                    .with("member_id", world.get(&record.get(), "member_id").await?)
                    .with(
                        "target_url",
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &existing, &text("target_url")).await?]),
                        )
                        .await?,
                    )
                    .with(
                        "grant",
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &existing, &text("grant")).await?]),
                        )
                        .await?,
                    )
                    .with(
                        "expires_at",
                        call(
                            world,
                            "persistence.sqlite.gateway.hosted_room_peers:room_grant_hard_expiry",
                            Args::new([call(
                                world,
                                "builtins:str",
                                Args::new([item(world, &existing, &text("grant")).await?]),
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .with(
                        "now",
                        call(
                            world,
                            "persistence.sqlite.gateway.hosted_room_peers:_now",
                            Args::new([Val::None]),
                        )
                        .await?,
                    )
                    .with("held", Val::Bool(true)),
            )
            .await?;
        }
        world.call(&conn, "execute", Args::new([text("INSERT INTO hosted_room_links(\n                       room_id, member_id, target_url, target_profile, grant,\n                       catalog_json, cancellation_scope_id, trace_id,\n                       transport_security, status, updated_at\n                   ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)\n                   ON CONFLICT(room_id, member_id) DO UPDATE SET\n                       target_url=excluded.target_url,\n                       target_profile=excluded.target_profile,\n                       grant=excluded.grant,\n                       catalog_json=excluded.catalog_json,\n                       cancellation_scope_id=excluded.cancellation_scope_id,\n                       trace_id=excluded.trace_id,\n                       transport_security=excluded.transport_security,\n                       status=excluded.status,\n                       updated_at=excluded.updated_at"), call(world, "builtins:tuple", Args::new([list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.look_up("persistence.sqlite.gateway.hosted_room_peers:_LINK_COLUMNS").await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let column = thing_3;
all_1.push(call(world, "builtins:getattr", Args::new([record.get(), column.clone()])).await?);
}
all_1 })])).await?])).await?;
        world.call(&conn, "execute", Args::new([text("DELETE FROM hosted_room_owed_revokes\n                    WHERE room_id=? AND member_id=? AND grant_digest=? AND held=1"), Val::tuple([world.get(&record.get(), "room_id").await?, world.get(&record.get(), "member_id").await?, call(world, "persistence.sqlite.gateway.hosted_room_peers:grant_digest", Args::new([world.get(&record.get(), "grant").await?])).await?])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.update_room_link_status`
fn sqlite_hosted_room_peer_repository_update_room_link_status(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let member_id = locals.shared("member_id");
        let status = locals.shared("status");
        let now = locals.shared("now");
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
return Ok(Flow::Return(world.call(&world.get(&this, "_files").await?, "_hosted_write", Args::new([placement.clone(), world.closure("persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.update_room_link_status.<locals>.<lambda>", &[], sqlite_hosted_room_peer_repository_update_room_link_status_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("member_id", &member_id), ("now", &now), ("room_id", &room_id), ("status", &status)])]).with("immediate", Val::Bool(true))).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.update_room_link_status.<locals>.<lambda>`
fn sqlite_hosted_room_peer_repository_update_room_link_status_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let member_id = locals.shared("member_id");
        let now = locals.shared("now");
        let room_id = locals.shared("room_id");
        let status = locals.shared("status");
        Ok(Val::Bool(equal(world, &world.get(&world.call(&conn, "execute", Args::new([text("UPDATE hosted_room_links SET status=?, updated_at=? WHERE room_id=? AND member_id=?"), Val::tuple([status.get(), call(world, "persistence.sqlite.gateway.hosted_room_peers:_now", Args::new([now.get()])).await?, room_id.get(), member_id.get()])])).await?, "rowcount").await?, &Val::Int(1)).await?))
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.delete_room_link_records`
fn sqlite_hosted_room_peer_repository_delete_room_link_records(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
return Ok(Flow::Return(world.call(&world.get(&this, "_files").await?, "_hosted_write", Args::new([placement.clone(), world.closure("persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.delete_room_link_records.<locals>.<lambda>", &[], sqlite_hosted_room_peer_repository_delete_room_link_records_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("room_id", &room_id)])]).with("immediate", Val::Bool(true))).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.delete_room_link_records.<locals>.<lambda>`
fn sqlite_hosted_room_peer_repository_delete_room_link_records_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.shared("room_id");
        Ok(world
            .get(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("DELETE FROM hosted_room_links WHERE room_id=?"),
                            Val::tuple([room_id.get()]),
                        ]),
                    )
                    .await?,
                "rowcount",
            )
            .await?)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.revoke_room_grant_scope`
fn sqlite_hosted_room_peer_repository_revoke_room_grant_scope(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let claims = locals.take("claims");
        let expires_at = locals.take("expires_at");
        let now = locals.take("now");
        let fields = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_peers:asdict",
                Args::new([claims.clone()]),
            )
            .await?,
        );
        let scope_key = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_peers:room_grant_scope_key",
                Args::new([fields.get()]),
            )
            .await?,
        );
        let timestamp = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_peers:_now",
                Args::new([now.clone()]),
            )
            .await?,
        );
        let expiry =
            Shared::of(call(world, "builtins:float", Args::new([expires_at.clone()])).await?);
        if ordered(
            world,
            &expiry.get(),
            &timestamp.get(),
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let write = world.closure("persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.revoke_room_grant_scope.<locals>.write", &[], sqlite_hosted_room_peer_repository_revoke_room_grant_scope_write, vec![Param { name: "conn", kind: "", default: None }], &[("expiry", &expiry), ("fields", &fields), ("scope_key", &scope_key), ("timestamp", &timestamp)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:translated",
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

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.revoke_room_grant_scope.<locals>.write`
fn sqlite_hosted_room_peer_repository_revoke_room_grant_scope_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let expiry = locals.shared("expiry");
        let fields = locals.shared("fields");
        let scope_key = locals.shared("scope_key");
        let timestamp = locals.shared("timestamp");
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("DELETE FROM hosted_room_revoked_grants WHERE expires_at<=?"),
                    Val::tuple([timestamp.get()]),
                ]),
            )
            .await?;
        world.call(&conn, "execute", Args::new([text("INSERT INTO hosted_room_revoked_grants(\n                       scope_key, expires_at, revoked_before\n                   ) VALUES (?, ?, ?)\n                   ON CONFLICT(scope_key) DO UPDATE SET\n                       expires_at=MAX(hosted_room_revoked_grants.expires_at,\n                                      excluded.expires_at),\n                       revoked_before=MAX(hosted_room_revoked_grants.revoked_before,\n                                          excluded.revoked_before)"), Val::tuple([scope_key.get(), expiry.get(), timestamp.get()])])).await?;
        world.call(&conn, "execute", Args::new([text("UPDATE hosted_room_peer_reservations SET revoked_at=?, updated_at=? WHERE room_id=?\n                    AND member_id=? AND target_profile=? AND authority_gateway_id=?\n                    AND authority_epoch=?"), Val::tuple({ let mut all_1 = Vec::new();
all_1.push(timestamp.get());
all_1.push(timestamp.get());
all_1.extend(world.items(&world.call(&call(world, "persistence.sqlite.gateway.hosted_room_peers:_claim_values", Args::new([fields.get(), Val::tuple([text("room_id"), text("member_id"), text("target_profile"), text("authority_gateway_id")])])).await?, "values", Args::default()).await?).await?);
all_1.push(call(world, "builtins:int", Args::new([{ let first_2 = world.call(&fields.get(), "get", Args::new([text("authority_epoch")])).await?;
if world.is_true(&first_2).await? { first_2 } else { Val::Int(0) } }])).await?);
all_1 })])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.reserve_peer_room`
fn sqlite_hosted_room_peer_repository_reserve_peer_room(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let claims = locals.take("claims");
        let expires_at = locals.take("expires_at");
        let now = locals.take("now");
        let timestamp = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_peers:_now",
                Args::new([now.clone()]),
            )
            .await?,
        );
        let expiry =
            Shared::of(call(world, "builtins:float", Args::new([expires_at.clone()])).await?);
        if ordered(
            world,
            &expiry.get(),
            &timestamp.get(),
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_peers:HostedRoomError",
                    Args::new([text("peer room reservation must expire in the future")]),
                )
                .await?,
            )
            .await);
        }
        let values = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_peers:_reservation_values",
                Args::new([claims.clone()]),
            )
            .await?,
        );
        let [part_1, part_2, part_3, part_4, part_5] = unpack(world, &values.get()).await?;
        let room_id = Shared::of(part_1);
        let _unused = part_2;
        let target_profile = Shared::of(part_3);
        let gateway_id = Shared::of(part_4);
        let epoch = Shared::of(part_5);
        let write = world.closure("persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.reserve_peer_room.<locals>.write", &[], sqlite_hosted_room_peer_repository_reserve_peer_room_write, vec![Param { name: "conn", kind: "", default: None }], &[("epoch", &epoch), ("expiry", &expiry), ("gateway_id", &gateway_id), ("room_id", &room_id), ("target_profile", &target_profile), ("timestamp", &timestamp), ("values", &values)]);
        let scope_6 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_6).await?;
        let done_7 = block(async {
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
        leave(world, &scope_6, done_7).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.reserve_peer_room.<locals>.write`
fn sqlite_hosted_room_peer_repository_reserve_peer_room_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.shared("epoch");
        let expiry = locals.shared("expiry");
        let gateway_id = locals.shared("gateway_id");
        let room_id = locals.shared("room_id");
        let target_profile = locals.shared("target_profile");
        let timestamp = locals.shared("timestamp");
        let values = locals.shared("values");
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("DELETE FROM hosted_room_peer_reservations WHERE expires_at<=?"),
                    Val::tuple([timestamp.get()]),
                ]),
            )
            .await?;
        let authority_rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT authority_gateway_id, authority_epoch\n                    FROM hosted_room_peer_reservations ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.gateway.hosted_room_peers:_LIVE_RESERVATION_WHERE").await?, ' ', "").await?;
Val::from(shown_1) }, Val::tuple([room_id.get(), target_profile.get(), timestamp.get()])])).await?, "fetchall", Args::default()).await?;
        if {
            let mut found_2 = false;
            let mut each_4 = Each::of(world, &authority_rows).await?;
            'search_3: while let Some(thing_5) = each_4.next(world).await? {
                let row = thing_5;
                if world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite.gateway.hosted_room_peers:_reservation_superseded",
                            Args::new([row.clone(), gateway_id.get(), epoch.get()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    found_2 = true;
                    break 'search_3;
                }
            }
            found_2
        } {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_peers:AuthorityConflictError",
                    Args::new([text("peer room reservation authority changed")]),
                )
                .await?,
            )
            .await);
        }
        world.call(&conn, "execute", Args::new([text("UPDATE hosted_room_peer_reservations SET revoked_at=?, updated_at=? WHERE room_id=?\n                    AND target_profile=? AND authority_epoch<? AND revoked_at IS NULL"), Val::tuple([timestamp.get(), timestamp.get(), room_id.get(), target_profile.get(), epoch.get()])])).await?;
        let existing = world.call(&world.call(&conn, "execute", Args::new([text("SELECT authority_gateway_id, authority_epoch FROM hosted_room_peer_reservations\n                    WHERE room_id=? AND member_id=? AND target_profile=?"), item(world, &values.get(), &slice(world, Val::None, Val::Int(3), Val::None).await?).await?])).await?, "fetchone", Args::default()).await?;
        if !existing.is_none()
            && world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_peers:_reservation_superseded",
                        Args::new([existing.clone(), gateway_id.get(), epoch.get()]),
                    )
                    .await?,
                )
                .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_peers:AuthorityConflictError",
                    Args::new([text("peer room reservation authority changed")]),
                )
                .await?,
            )
            .await);
        }
        world.call(&conn, "execute", Args::new([text("INSERT INTO hosted_room_peer_reservations(\n                       room_id, member_id, target_profile, authority_gateway_id,\n                       authority_epoch, expires_at, revoked_at, created_at, updated_at\n                   ) VALUES (?, ?, ?, ?, ?, ?, NULL, ?, ?)\n                   ON CONFLICT(room_id, member_id, target_profile) DO UPDATE SET\n                       authority_gateway_id=excluded.authority_gateway_id,\n                       authority_epoch=excluded.authority_epoch,\n                       expires_at=MAX(hosted_room_peer_reservations.expires_at,\n                                      excluded.expires_at),\n                       revoked_at=NULL,\n                       updated_at=excluded.updated_at"), Val::tuple({ let mut all_6 = Vec::new();
all_6.extend(world.items(&values.get()).await?);
all_6.push(expiry.get());
all_6.push(timestamp.get());
all_6.push(timestamp.get());
all_6 })])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.upsert_remote_run_receipt`
fn sqlite_hosted_room_peer_repository_upsert_remote_run_receipt(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let receipt = locals.shared("receipt");
        let now = locals.take("now");
        let timestamp = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_peers:_now",
                Args::new([now.clone()]),
            )
            .await?,
        );
        let identity = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_peers:_remote_run_identity",
                Args::new([receipt.get()]),
            )
            .await?,
        );
        let immutable = Shared::of(Val::tuple({
            let mut all_1 = Vec::new();
            all_1.extend(world.items(&identity.get()).await?);
            all_1.push(world.get(&receipt.get(), "run_id").await?);
            all_1.push(world.get(&receipt.get(), "session_id").await?);
            all_1
        }));
        let write = world.closure("persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.upsert_remote_run_receipt.<locals>.write", &[], sqlite_hosted_room_peer_repository_upsert_remote_run_receipt_write, vec![Param { name: "conn", kind: "", default: None }], &[("identity", &identity), ("immutable", &immutable), ("receipt", &receipt), ("timestamp", &timestamp)]);
        let scope_2 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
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
        leave(world, &scope_2, done_3).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.upsert_remote_run_receipt.<locals>.write`
fn sqlite_hosted_room_peer_repository_upsert_remote_run_receipt_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let identity = locals.shared("identity");
        let immutable = locals.shared("immutable");
        let receipt = locals.shared("receipt");
        let timestamp = locals.shared("timestamp");
        let existing = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.gateway.hosted_room_peers:_SELECT_REMOTE_RUN").await?, identity.get()])).await?, "fetchone", Args::default()).await?;
        if !existing.is_none() {
            if !equal(world, &Val::tuple({ let mut all_1 = Vec::new();
all_1.extend(world.items(&call(world, "persistence.sqlite.gateway.hosted_room_peers:_remote_run_identity", Args::new([existing.clone()])).await?).await?);
all_1.push(item(world, &existing, &text("run_id")).await?);
all_1.push(item(world, &existing, &text("session_id")).await?);
all_1 }), &immutable.get()).await? {
return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_peers:HostedRoomError", Args::new([text("remote run receipt conflicts with its logical task")])).await?).await);
}
            world.call(&conn, "execute", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("UPDATE hosted_room_remote_runs SET updated_at=? WHERE ");
shown_2 += &shown(world, &world.look_up("persistence.sqlite.gateway.hosted_room_peers:_REMOTE_RUN_WHERE").await?, ' ', "").await?;
Val::from(shown_2) }, Val::tuple({ let mut all_3 = Vec::new();
all_3.push(timestamp.get());
all_3.extend(world.items(&identity.get()).await?);
all_3 })])).await?;
            return Ok(Val::None);
        }
        world.call(&conn, "execute", Args::new([text("INSERT INTO hosted_room_remote_runs(\n                       room_id, home_install_id, authority_gateway_id,\n                       authority_epoch, member_id, target_install_id,\n                       target_profile, task_id, execution_generation, run_id,\n                       session_id, created_at, updated_at\n                   ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"), Val::tuple({ let mut all_4 = Vec::new();
all_4.extend(world.items(&immutable.get()).await?);
all_4.push(timestamp.get());
all_4.push(timestamp.get());
all_4 })])).await?;
        let capture_transition_locked = world
            .look_up("persistence.sqlite.gateway._hosted_work:capture_transition_locked")
            .await?;
        world
            .call(
                &capture_transition_locked,
                "__call__",
                Args::new([conn.clone(), world.get(&receipt.get(), "room_id").await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.retire_room_link_records`
fn sqlite_hosted_room_peer_repository_retire_room_link_records(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let owe_routes = locals.shared("owe_routes");
        let revoked_digests = locals.shared("revoked_digests");
        let now = locals.take("now");
        let timestamp = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_peers:_now",
                Args::new([now.clone()]),
            )
            .await?,
        );
        let write = world.closure("persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.retire_room_link_records.<locals>.write", &[], sqlite_hosted_room_peer_repository_retire_room_link_records_write, vec![Param { name: "conn", kind: "", default: None }], &[("owe_routes", &owe_routes), ("revoked_digests", &revoked_digests), ("room_id", &room_id), ("timestamp", &timestamp)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:translated",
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

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.retire_room_link_records.<locals>.write`
fn sqlite_hosted_room_peer_repository_retire_room_link_records_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let owe_routes = locals.shared("owe_routes");
        let revoked_digests = locals.shared("revoked_digests");
        let room_id = locals.shared("room_id");
        let timestamp = locals.shared("timestamp");
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT member_id, target_url, grant FROM hosted_room_links WHERE room_id=?"), Val::tuple([room_id.get()])])).await?, "fetchall", Args::default()).await?;
        let mut each_1 = Each::of(
            world,
            &if world.is_true(&owe_routes.get()).await? {
                rows.clone()
            } else {
                Val::tuple([])
            },
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            let grant = call(
                world,
                "builtins:str",
                Args::new([item(world, &row, &text("grant")).await?]),
            )
            .await?;
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_peers:_owe_revoke_locked",
                Args::new([conn.clone()])
                    .with("room_id", room_id.get())
                    .with(
                        "member_id",
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &row, &text("member_id")).await?]),
                        )
                        .await?,
                    )
                    .with(
                        "target_url",
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &row, &text("target_url")).await?]),
                        )
                        .await?,
                    )
                    .with("grant", grant.clone())
                    .with(
                        "expires_at",
                        call(
                            world,
                            "persistence.sqlite.gateway.hosted_room_peers:room_grant_hard_expiry",
                            Args::new([grant.clone()]),
                        )
                        .await?,
                    )
                    .with("now", timestamp.get()),
            )
            .await?;
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("DELETE FROM hosted_room_links WHERE room_id=?"),
                    Val::tuple([room_id.get()]),
                ]),
            )
            .await?;
        if !world.is_true(&owe_routes.get()).await? && !revoked_digests.get().is_none() {
            world.call(&conn, "executemany", Args::new([text("DELETE FROM hosted_room_owed_revokes\n                        WHERE room_id=? AND held=1 AND grant_digest=?"), list({ let mut all_3 = Vec::new();
let mut each_4 = Each::of(world, &revoked_digests.get()).await?;
while let Some(thing_5) = each_4.next(world).await? {
let digest = thing_5;
all_3.push(Val::tuple([room_id.get(), digest.clone()]));
}
all_3 })])).await?;
        } else if !world.is_true(&owe_routes.get()).await? {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("DELETE FROM hosted_room_owed_revokes WHERE room_id=? AND held=1"),
                        Val::tuple([room_id.get()]),
                    ]),
                )
                .await?;
        } else {
            world.call(&conn, "execute", Args::new([text("UPDATE hosted_room_owed_revokes SET held=0, next_attempt_at=? WHERE room_id=? AND held=1"), Val::tuple([timestamp.get(), room_id.get()])])).await?;
        }
        call(world, "builtins:len", Args::new([rows.clone()])).await
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.owe_room_grant_revoke`
fn sqlite_hosted_room_peer_repository_owe_room_grant_revoke(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let member_id = locals.shared("member_id");
        let target_url = locals.shared("target_url");
        let grant = locals.shared("grant");
        let expires_at = locals.shared("expires_at");
        let now = locals.take("now");
        let timestamp = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_peers:_now",
                Args::new([now.clone()]),
            )
            .await?,
        );
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
world.call(&world.get(&this, "_files").await?, "_hosted_write", Args::new([placement.clone(), world.closure("persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.owe_room_grant_revoke.<locals>.<lambda>", &[], sqlite_hosted_room_peer_repository_owe_room_grant_revoke_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("expires_at", &expires_at), ("grant", &grant), ("member_id", &member_id), ("room_id", &room_id), ("target_url", &target_url), ("timestamp", &timestamp)])]).with("immediate", Val::Bool(true))).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.owe_room_grant_revoke.<locals>.<lambda>`
fn sqlite_hosted_room_peer_repository_owe_room_grant_revoke_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let expires_at = locals.shared("expires_at");
        let grant = locals.shared("grant");
        let member_id = locals.shared("member_id");
        let room_id = locals.shared("room_id");
        let target_url = locals.shared("target_url");
        let timestamp = locals.shared("timestamp");
        Ok(call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:_owe_revoke_locked",
            Args::new([conn.clone()])
                .with("room_id", room_id.get())
                .with("member_id", member_id.get())
                .with("target_url", target_url.get())
                .with("grant", grant.get())
                .with("expires_at", expires_at.get())
                .with("now", timestamp.get()),
        )
        .await?)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.hold_room_grant_revoke`
fn sqlite_hosted_room_peer_repository_hold_room_grant_revoke(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let member_id = locals.shared("member_id");
        let target_url = locals.shared("target_url");
        let grant = locals.shared("grant");
        let expires_at = locals.shared("expires_at");
        let now = locals.take("now");
        let timestamp = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_peers:_now",
                Args::new([now.clone()]),
            )
            .await?,
        );
        let write = world.closure("persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.hold_room_grant_revoke.<locals>.write", &[], sqlite_hosted_room_peer_repository_hold_room_grant_revoke_write, vec![Param { name: "conn", kind: "", default: None }], &[("expires_at", &expires_at), ("grant", &grant), ("member_id", &member_id), ("room_id", &room_id), ("target_url", &target_url), ("timestamp", &timestamp)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:translated",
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

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.hold_room_grant_revoke.<locals>.write`
fn sqlite_hosted_room_peer_repository_hold_room_grant_revoke_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let expires_at = locals.shared("expires_at");
        let grant = locals.shared("grant");
        let member_id = locals.shared("member_id");
        let room_id = locals.shared("room_id");
        let target_url = locals.shared("target_url");
        let timestamp = locals.shared("timestamp");
        let room = call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:_room_row",
            Args::new([
                conn.clone(),
                text("SELECT disbanded_at FROM hosted_rooms WHERE room_id=?"),
                Val::tuple([room_id.get()]),
                room_id.get(),
            ]),
        )
        .await?;
        let mut done_1 = block(async {
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_peers:_owe_revoke_locked",
                Args::new([conn.clone()])
                    .with("room_id", room_id.get())
                    .with("member_id", member_id.get())
                    .with("target_url", target_url.get())
                    .with("grant", grant.get())
                    .with("expires_at", expires_at.get())
                    .with("now", timestamp.get())
                    .with(
                        "held",
                        Val::Bool(item(world, &room, &text("disbanded_at")).await?.is_none()),
                    ),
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
                &world
                    .look_up("persistence.sqlite.gateway.hosted_room_peers:OwedRevokesFullError")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    if item(world, &room, &text("disbanded_at")).await?.is_none() {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.gateway.hosted_room_peers:HostedRoomError",
                                Args::new([text("too many held group chat grant revokes")]),
                            )
                            .await?,
                            &exc,
                        )
                        .await);
                    }
                    return Err(error_2.clone());
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.settle_room_grant_revoke`
fn sqlite_hosted_room_peer_repository_settle_room_grant_revoke(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.take("room_id");
        let member_id = locals.take("member_id");
        let grant_digest = locals.take("grant_digest");
        let retry_at = locals.shared("retry_at");
        let key = Shared::of(Val::tuple([
            room_id.clone(),
            member_id.clone(),
            grant_digest.clone(),
        ]));
        let write = world.closure("persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.settle_room_grant_revoke.<locals>.write", &[], sqlite_hosted_room_peer_repository_settle_room_grant_revoke_write, vec![Param { name: "conn", kind: "", default: None }], &[("key", &key), ("retry_at", &retry_at)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:translated",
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

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.settle_room_grant_revoke.<locals>.write`
fn sqlite_hosted_room_peer_repository_settle_room_grant_revoke_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let key = locals.shared("key");
        let retry_at = locals.shared("retry_at");
        if retry_at.get().is_none() {
            world.call(&conn, "execute", Args::new([text("DELETE FROM hosted_room_owed_revokes WHERE room_id=? AND member_id=? AND grant_digest=?"), key.get()])).await?;
        } else {
            world.call(&conn, "execute", Args::new([text("UPDATE hosted_room_owed_revokes SET attempts=attempts+1, next_attempt_at=?\n                                 WHERE room_id=? AND member_id=? AND grant_digest=?"), Val::tuple({ let mut all_1 = Vec::new();
all_1.push(call(world, "builtins:float", Args::new([retry_at.get()])).await?);
all_1.extend(world.items(&key.get()).await?);
all_1 })])).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.drop_remote_run_receipt`
fn sqlite_hosted_room_peer_repository_drop_remote_run_receipt(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let identity = locals.shared("identity");
        let run_id = locals.shared("run_id");
        let write = world.closure("persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.drop_remote_run_receipt.<locals>.write", &[], sqlite_hosted_room_peer_repository_drop_remote_run_receipt_write, vec![Param { name: "conn", kind: "", default: None }], &[("identity", &identity), ("run_id", &run_id)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:translated",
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

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.drop_remote_run_receipt.<locals>.write`
fn sqlite_hosted_room_peer_repository_drop_remote_run_receipt_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let identity = locals.shared("identity");
        let run_id = locals.shared("run_id");
        let dropped = world.get(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("DELETE FROM hosted_room_remote_runs WHERE ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.gateway.hosted_room_peers:_REMOTE_RUN_WHERE").await?, ' ', "").await?;
shown_1.push_str(" AND run_id=?");
Val::from(shown_1) }, Val::tuple({ let mut all_2 = Vec::new();
all_2.extend(world.items(&call(world, "persistence.sqlite.gateway.hosted_room_peers:_remote_run_identity", Args::new([identity.get()])).await?).await?);
all_2.push(run_id.get());
all_2 })])).await?, "rowcount").await?;
        if world.is_true(&dropped).await? {
            let capture_transition_locked = world
                .look_up("persistence.sqlite.gateway._hosted_work:capture_transition_locked")
                .await?;
            world
                .call(
                    &capture_transition_locked,
                    "__call__",
                    Args::new([conn.clone(), world.get(&identity.get(), "room_id").await?]),
                )
                .await?;
        }
        call(world, "builtins:bool", Args::new([dropped.clone()])).await
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.room_has_peer_obligations`
fn sqlite_hosted_room_peer_repository_room_has_peer_obligations(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let now = locals.take("now");
        let timestamp = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_peers:_now",
                Args::new([now.clone()]),
            )
            .await?,
        );
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
return Ok(Flow::Return(Val::Bool(!world.call(&world.get(&this, "_files").await?, "_hosted_read", Args::new([placement.clone(), world.closure("persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.room_has_peer_obligations.<locals>.<lambda>", &[], sqlite_hosted_room_peer_repository_room_has_peer_obligations_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("room_id", &room_id), ("timestamp", &timestamp)])])).await?.is_none())));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.room_has_peer_obligations.<locals>.<lambda>`
fn sqlite_hosted_room_peer_repository_room_has_peer_obligations_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.shared("room_id");
        let timestamp = locals.shared("timestamp");
        Ok(world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM hosted_room_links WHERE room_id=?\n                UNION ALL SELECT 1 FROM hosted_room_owed_revokes WHERE room_id=? AND expires_at>? LIMIT 1"), Val::tuple([room_id.get(), room_id.get(), timestamp.get()])])).await?, "fetchone", Args::default()).await?)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.owes_room_grant_revokes`
fn sqlite_hosted_room_peer_repository_owes_room_grant_revokes(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
return Ok(Flow::Return(Val::Bool(!world.call(&world.get(&this, "_files").await?, "_hosted_read", Args::new([placement.clone(), world.closure("persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.owes_room_grant_revokes.<locals>.<lambda>", &[], sqlite_hosted_room_peer_repository_owes_room_grant_revokes_lambda, vec![Param { name: "conn", kind: "", default: None }], &[])])).await?.is_none())));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.owes_room_grant_revokes.<locals>.<lambda>`
fn sqlite_hosted_room_peer_repository_owes_room_grant_revokes_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        Ok(world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("SELECT 1 FROM hosted_room_owed_revokes LIMIT 1")]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.due_room_grant_revokes`
fn sqlite_hosted_room_peer_repository_due_room_grant_revokes(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let limit = locals.shared("limit");
        let now = locals.take("now");
        let timestamp = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_peers:_now",
                Args::new([now.clone()]),
            )
            .await?,
        );
        let read = world.closure("persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.due_room_grant_revokes.<locals>.read", &[], sqlite_hosted_room_peer_repository_due_room_grant_revokes_read, vec![Param { name: "conn", kind: "", default: None }], &[("limit", &limit), ("timestamp", &timestamp)]);
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let [part_3, part_4] = unpack(world, &world.call(&world.get(&this, "_files").await?, "_hosted_read", Args::new([placement.clone(), read.clone()])).await?).await?;
rows = part_3;
let expired = part_4;
if world.is_true(&expired).await? {
world.call(&world.get(&this, "_files").await?, "_hosted_write", Args::new([placement.clone(), world.closure("persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.due_room_grant_revokes.<locals>.<lambda>", &[], sqlite_hosted_room_peer_repository_due_room_grant_revokes_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("timestamp", &timestamp)])]).with("immediate", Val::Bool(true))).await?;
}
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &rows).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let row = thing_7;
                all_5.push(call(world, "builtins:dict", Args::new([row.clone()])).await?);
            }
            all_5
        }))
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.due_room_grant_revokes.<locals>.read`
fn sqlite_hosted_room_peer_repository_due_room_grant_revokes_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let limit = locals.shared("limit");
        let timestamp = locals.shared("timestamp");
        let rows = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.gateway.hosted_room_peers:_DUE_OWED_REVOKES").await?, Val::tuple([timestamp.get(), timestamp.get(), call(world, "builtins:int", Args::new([limit.get()])).await?])])).await?, "fetchall", Args::default()).await?;
        let expired = world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM hosted_room_owed_revokes WHERE expires_at<=? LIMIT 1"), Val::tuple([timestamp.get()])])).await?, "fetchone", Args::default()).await?;
        Ok(Val::tuple([rows.clone(), Val::Bool(!expired.is_none())]))
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.due_room_grant_revokes.<locals>.<lambda>`
fn sqlite_hosted_room_peer_repository_due_room_grant_revokes_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let timestamp = locals.shared("timestamp");
        Ok(world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("DELETE FROM hosted_room_owed_revokes WHERE expires_at<=?"),
                    Val::tuple([timestamp.get()]),
                ]),
            )
            .await?)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.held_room_grant_revokes`
fn sqlite_hosted_room_peer_repository_held_room_grant_revokes(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let now = locals.take("now");
        let timestamp = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_peers:_now",
                Args::new([now.clone()]),
            )
            .await?,
        );
        let write = world.closure("persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.held_room_grant_revokes.<locals>.write", &[], sqlite_hosted_room_peer_repository_held_room_grant_revokes_write, vec![Param { name: "conn", kind: "", default: None }], &[("room_id", &room_id), ("timestamp", &timestamp)]);
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = world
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
        Ok(list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &rows).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let row = thing_5;
                all_3.push(call(world, "builtins:dict", Args::new([row.clone()])).await?);
            }
            all_3
        }))
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.held_room_grant_revokes.<locals>.write`
fn sqlite_hosted_room_peer_repository_held_room_grant_revokes_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.shared("room_id");
        let timestamp = locals.shared("timestamp");
        world.call(&conn, "execute", Args::new([text("DELETE FROM hosted_room_owed_revokes WHERE room_id=? AND held=1 AND expires_at<=?"), Val::tuple([room_id.get(), timestamp.get()])])).await?;
        world.call(&world.call(&conn, "execute", Args::new([text("SELECT target_url, grant FROM hosted_room_owed_revokes\n                    WHERE room_id=? AND held=1 AND expires_at>?"), Val::tuple([room_id.get(), timestamp.get()])])).await?, "fetchall", Args::default()).await
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.list_room_link_records`
fn sqlite_hosted_room_peer_repository_list_room_link_records(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
rows = world.call(&world.get(&this, "_files").await?, "_hosted_read", Args::new([placement.clone(), world.closure("persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.list_room_link_records.<locals>.<lambda>", &[], sqlite_hosted_room_peer_repository_list_room_link_records_lambda, vec![Param { name: "conn", kind: "", default: None }], &[])])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &rows).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let row = thing_5;
                all_3.push(call(world, "builtins:dict", Args::new([row.clone()])).await?);
            }
            all_3
        }))
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.list_room_link_records.<locals>.<lambda>`
fn sqlite_hosted_room_peer_repository_list_room_link_records_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        Ok(world.call(&world.call(&conn, "execute", Args::new([text("SELECT room_id, member_id, target_url, target_profile, grant,\n                          catalog_json, cancellation_scope_id, trace_id,\n                          transport_security, status, updated_at\n                     FROM hosted_room_links\n                 ORDER BY room_id, member_id")])).await?, "fetchall", Args::default()).await?)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.room_grant_is_revoked`
fn sqlite_hosted_room_peer_repository_room_grant_is_revoked(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let claims = locals.take("claims");
        let now = locals.take("now");
        let timestamp = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_peers:_now",
                Args::new([now.clone()]),
            )
            .await?,
        );
        let scope_key = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_peers:room_grant_scope_key",
                Args::new([call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_peers:asdict",
                    Args::new([claims.clone()]),
                )
                .await?]),
            )
            .await?,
        );
        let issued_at = call(
            world,
            "builtins:float",
            Args::new([{
                let first_1 = world.get(&claims, "issued_at").await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::Int(0)
                }
            }]),
        )
        .await?;
        let mut row = Val::None;
        let scope_2 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
row = world.call(&world.get(&this, "_files").await?, "_hosted_read", Args::new([placement.clone(), world.closure("persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.room_grant_is_revoked.<locals>.<lambda>", &[], sqlite_hosted_room_peer_repository_room_grant_is_revoked_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("scope_key", &scope_key), ("timestamp", &timestamp)])])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_2, done_3).await?;
        Ok(Val::Bool(
            !row.is_none()
                && (ordered(
                    world,
                    &issued_at,
                    &call(
                        world,
                        "builtins:float",
                        Args::new([item(world, &row, &text("revoked_before")).await?]),
                    )
                    .await?,
                    std::cmp::Ordering::is_le,
                )
                .await?),
        ))
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.room_grant_is_revoked.<locals>.<lambda>`
fn sqlite_hosted_room_peer_repository_room_grant_is_revoked_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let scope_key = locals.shared("scope_key");
        let timestamp = locals.shared("timestamp");
        Ok(world.call(&world.call(&conn, "execute", Args::new([text("SELECT revoked_before FROM hosted_room_revoked_grants\n                WHERE scope_key=? AND expires_at>?"), Val::tuple([scope_key.get(), timestamp.get()])])).await?, "fetchone", Args::default()).await?)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.peer_room_grant_is_current`
fn sqlite_hosted_room_peer_repository_peer_room_grant_is_current(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let claims = locals.take("claims");
        let now = locals.take("now");
        let timestamp = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_peers:_now",
                Args::new([now.clone()]),
            )
            .await?,
        );
        let values = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_peers:_reservation_values",
                Args::new([claims.clone()]),
            )
            .await?,
        );
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
return Ok(Flow::Return(Val::Bool(!world.call(&world.get(&this, "_files").await?, "_hosted_read", Args::new([placement.clone(), world.closure("persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.peer_room_grant_is_current.<locals>.<lambda>", &[], sqlite_hosted_room_peer_repository_peer_room_grant_is_current_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("timestamp", &timestamp), ("values", &values)])])).await?.is_none())));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.peer_room_grant_is_current.<locals>.<lambda>`
fn sqlite_hosted_room_peer_repository_peer_room_grant_is_current_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let timestamp = locals.shared("timestamp");
        let values = locals.shared("values");
        Ok(world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM hosted_room_peer_reservations WHERE room_id=? AND member_id=?\n                AND target_profile=? AND authority_gateway_id=? AND authority_epoch=?\n                AND expires_at>? AND revoked_at IS NULL LIMIT 1"), Val::tuple({ let mut all_1 = Vec::new();
all_1.extend(world.items(&values.get()).await?);
all_1.push(timestamp.get());
all_1 })])).await?, "fetchone", Args::default()).await?)
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.probe_peer_room_reservation`
fn sqlite_hosted_room_peer_repository_probe_peer_room_reservation(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.take("room_id");
        let target_profile = locals.take("target_profile");
        let now = locals.take("now");
        let params = Val::tuple([
            room_id.clone(),
            target_profile.clone(),
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_peers:_now",
                Args::new([now.clone()]),
            )
            .await?,
        ]);
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:_probe",
            Args::new([
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "path",
                        Args::new([placement.clone()]),
                    )
                    .await?,
                text("hosted_room_peer_reservations"),
                world
                    .look_up(
                        "persistence.sqlite.gateway.hosted_room_peers:_SELECT_LIVE_RESERVATION",
                    )
                    .await?,
                params.clone(),
                text("peer room ownership is temporarily unavailable"),
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.remote_run_receipt`
fn sqlite_hosted_room_peer_repository_remote_run_receipt(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let identity = locals.shared("identity");
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_peers:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
row = world.call(&world.get(&this, "_files").await?, "_hosted_read", Args::new([placement.clone(), world.closure("persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.remote_run_receipt.<locals>.<lambda>", &[], sqlite_hosted_room_peer_repository_remote_run_receipt_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("identity", &identity)])])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(if !row.is_none() {
            call(world, "builtins:dict", Args::new([row.clone()])).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.remote_run_receipt.<locals>.<lambda>`
fn sqlite_hosted_room_peer_repository_remote_run_receipt_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let identity = locals.shared("identity");
        Ok(world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.gateway.hosted_room_peers:_SELECT_REMOTE_RUN").await?, call(world, "persistence.sqlite.gateway.hosted_room_peers:_remote_run_identity", Args::new([identity.get()])).await?])).await?, "fetchone", Args::default()).await?)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:_owe_revoke_locked",
        owe_revoke_locked
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:_reservation_superseded",
        reservation_superseded
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:_reservation_values",
        reservation_values
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:_remote_run_identity",
        remote_run_identity
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.__init__",
        sqlite_hosted_room_peer_repository_init
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.upsert_room_link_record",
        sqlite_hosted_room_peer_repository_upsert_room_link_record
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.upsert_room_link_record.<locals>.write",
        sqlite_hosted_room_peer_repository_upsert_room_link_record_write
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.update_room_link_status",
        sqlite_hosted_room_peer_repository_update_room_link_status
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.update_room_link_status.<locals>.<lambda>",
        sqlite_hosted_room_peer_repository_update_room_link_status_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.delete_room_link_records",
        sqlite_hosted_room_peer_repository_delete_room_link_records
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.delete_room_link_records.<locals>.<lambda>",
        sqlite_hosted_room_peer_repository_delete_room_link_records_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.revoke_room_grant_scope",
        sqlite_hosted_room_peer_repository_revoke_room_grant_scope
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.revoke_room_grant_scope.<locals>.write",
        sqlite_hosted_room_peer_repository_revoke_room_grant_scope_write
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.reserve_peer_room",
        sqlite_hosted_room_peer_repository_reserve_peer_room
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.reserve_peer_room.<locals>.write",
        sqlite_hosted_room_peer_repository_reserve_peer_room_write
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.upsert_remote_run_receipt",
        sqlite_hosted_room_peer_repository_upsert_remote_run_receipt
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.upsert_remote_run_receipt.<locals>.write",
        sqlite_hosted_room_peer_repository_upsert_remote_run_receipt_write
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.retire_room_link_records",
        sqlite_hosted_room_peer_repository_retire_room_link_records
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.retire_room_link_records.<locals>.write",
        sqlite_hosted_room_peer_repository_retire_room_link_records_write
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.owe_room_grant_revoke",
        sqlite_hosted_room_peer_repository_owe_room_grant_revoke
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.owe_room_grant_revoke.<locals>.<lambda>",
        sqlite_hosted_room_peer_repository_owe_room_grant_revoke_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.hold_room_grant_revoke",
        sqlite_hosted_room_peer_repository_hold_room_grant_revoke
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.hold_room_grant_revoke.<locals>.write",
        sqlite_hosted_room_peer_repository_hold_room_grant_revoke_write
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.settle_room_grant_revoke",
        sqlite_hosted_room_peer_repository_settle_room_grant_revoke
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.settle_room_grant_revoke.<locals>.write",
        sqlite_hosted_room_peer_repository_settle_room_grant_revoke_write
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.drop_remote_run_receipt",
        sqlite_hosted_room_peer_repository_drop_remote_run_receipt
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.drop_remote_run_receipt.<locals>.write",
        sqlite_hosted_room_peer_repository_drop_remote_run_receipt_write
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.room_has_peer_obligations",
        sqlite_hosted_room_peer_repository_room_has_peer_obligations
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.room_has_peer_obligations.<locals>.<lambda>",
        sqlite_hosted_room_peer_repository_room_has_peer_obligations_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.owes_room_grant_revokes",
        sqlite_hosted_room_peer_repository_owes_room_grant_revokes
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.owes_room_grant_revokes.<locals>.<lambda>",
        sqlite_hosted_room_peer_repository_owes_room_grant_revokes_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.due_room_grant_revokes",
        sqlite_hosted_room_peer_repository_due_room_grant_revokes
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.due_room_grant_revokes.<locals>.read",
        sqlite_hosted_room_peer_repository_due_room_grant_revokes_read
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.due_room_grant_revokes.<locals>.<lambda>",
        sqlite_hosted_room_peer_repository_due_room_grant_revokes_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.held_room_grant_revokes",
        sqlite_hosted_room_peer_repository_held_room_grant_revokes
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.held_room_grant_revokes.<locals>.write",
        sqlite_hosted_room_peer_repository_held_room_grant_revokes_write
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.list_room_link_records",
        sqlite_hosted_room_peer_repository_list_room_link_records
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.list_room_link_records.<locals>.<lambda>",
        sqlite_hosted_room_peer_repository_list_room_link_records_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.room_grant_is_revoked",
        sqlite_hosted_room_peer_repository_room_grant_is_revoked
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.room_grant_is_revoked.<locals>.<lambda>",
        sqlite_hosted_room_peer_repository_room_grant_is_revoked_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.peer_room_grant_is_current",
        sqlite_hosted_room_peer_repository_peer_room_grant_is_current
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.peer_room_grant_is_current.<locals>.<lambda>",
        sqlite_hosted_room_peer_repository_peer_room_grant_is_current_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.probe_peer_room_reservation",
        sqlite_hosted_room_peer_repository_probe_peer_room_reservation
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.remote_run_receipt",
        sqlite_hosted_room_peer_repository_remote_run_receipt
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_peers:SQLiteHostedRoomPeerRepository.remote_run_receipt.<locals>.<lambda>",
        sqlite_hosted_room_peer_repository_remote_run_receipt_lambda
    ),
];
