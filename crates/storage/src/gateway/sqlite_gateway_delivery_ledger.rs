//! `persistence.sqlite.gateway._delivery_ledger` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.gateway._delivery_ledger:_ensure_obligations_table`
fn ensure_obligations_table(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        world.call(&conn, "execute", Args::new([text("CREATE TABLE IF NOT EXISTS delivery_obligations (\n            obligation_id TEXT PRIMARY KEY,\n            session_key TEXT NOT NULL,\n            platform TEXT NOT NULL,\n            chat_id TEXT NOT NULL,\n            thread_id TEXT,\n            content TEXT NOT NULL,\n            state TEXT NOT NULL,\n            attempts INTEGER NOT NULL DEFAULT 0,\n            created_at REAL NOT NULL,\n            updated_at REAL NOT NULL,\n            owner_pid INTEGER,\n            owner_started_at INTEGER,\n            last_error TEXT,\n            adapter_profile TEXT,\n            routing_metadata TEXT\n        )")])).await?;
        let columns = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("PRAGMA table_info(delivery_obligations)")]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(item(world, &row, &Val::Int(1)).await?);
            }
            all_1
        })
        .await?;
        if !contains(world, &columns, &text("adapter_profile")).await? {
            call(
                world,
                "persistence.sqlite.gateway._delivery_ledger:add_column_if_missing",
                Args::new([
                    conn.clone(),
                    text("delivery_obligations"),
                    text("adapter_profile"),
                    text("adapter_profile TEXT"),
                ]),
            )
            .await?;
        }
        if !contains(world, &columns, &text("routing_metadata")).await? {
            call(
                world,
                "persistence.sqlite.gateway._delivery_ledger:add_column_if_missing",
                Args::new([
                    conn.clone(),
                    text("delivery_obligations"),
                    text("routing_metadata"),
                    text("routing_metadata TEXT"),
                ]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:_prune_unlocked`
fn prune_unlocked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let now = locals.take("now");
        world.call(&conn, "execute", Args::new([text("DELETE FROM delivery_obligations\n           WHERE state IN ('delivered', 'abandoned') AND updated_at < ?"), Val::tuple([op(world, Op::Sub, &now, &world.look_up("persistence.sqlite.gateway._delivery_ledger:OBLIGATION_RETENTION_SECONDS").await?).await?])])).await?;
        let total = item(
            world,
            &world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([text("SELECT COUNT(*) FROM delivery_obligations")]),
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
            &total,
            &world
                .look_up("persistence.sqlite.gateway._delivery_ledger:OBLIGATION_MAX_ROWS")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            world.call(&conn, "execute", Args::new([text("DELETE FROM delivery_obligations WHERE obligation_id IN (\n                 SELECT obligation_id FROM delivery_obligations\n                 ORDER BY CASE state\n                            WHEN 'delivered' THEN 0\n                            WHEN 'abandoned' THEN 1\n                            ELSE 2\n                          END, updated_at ASC\n                 LIMIT ?)"), Val::tuple([op(world, Op::Sub, &total, &world.look_up("persistence.sqlite.gateway._delivery_ledger:OBLIGATION_MAX_ROWS").await?).await?])])).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:_claimed_row`
fn claimed_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let oid = locals.take("oid");
        let session_key = locals.take("session_key");
        let platform = locals.take("platform");
        let chat_id = locals.take("chat_id");
        let thread_id = locals.take("thread_id");
        let content = locals.take("content");
        let attempts = locals.take("attempts");
        let profile = locals.take("profile");
        let needs_marker = locals.take("needs_marker");
        let runtime = locals.take("runtime");
        let flood = locals.take("flood");
        let last_error = locals.take("last_error");
        let routing_metadata = locals.take("routing_metadata");
        let marker = if world.is_true(&flood).await? {
            world
                .look_up("persistence.sqlite.gateway._delivery_ledger:OBLIGATION_FLOOD_MARKER")
                .await?
        } else {
            if world.is_true(&runtime).await? {
                world
                    .look_up(
                        "persistence.sqlite.gateway._delivery_ledger:OBLIGATION_RECONNECTED_MARKER",
                    )
                    .await?
            } else {
                Val::None
            }
        };
        call(
            world,
            "persistence.sqlite.gateway._delivery_ledger:ClaimedObligation",
            Args::default()
                .with("obligation_id", oid.clone())
                .with("session_key", session_key.clone())
                .with("platform", platform.clone())
                .with("chat_id", chat_id.clone())
                .with("thread_id", thread_id.clone())
                .with("content", content.clone())
                .with("needs_marker", needs_marker.clone())
                .with(
                    "marker",
                    if world.is_true(&needs_marker).await? && world.is_true(&marker).await? {
                        marker.clone()
                    } else {
                        Val::None
                    },
                )
                .with("profile", profile.clone())
                .with("runtime_recovery", runtime.clone())
                .with("last_error", {
                    let first_1 = last_error.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::None
                    }
                })
                .with(
                    "attempts",
                    op(world, Op::Add, &attempts, &Val::Int(1)).await?,
                )
                .with("routing_metadata", routing_metadata.clone()),
        )
        .await
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:_expected_profile`
fn expected_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        Ok(
            if !world.is_true(&profile).await? || (equal(world, &profile, &text("default")).await?)
            {
                text("default")
            } else {
                call(world, "builtins:str", Args::new([profile.clone()])).await?
            },
        )
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs._obligation_write`
fn delivery_obligation_verbs_obligation_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let fn_ = locals.take("fn");
        world
            .call(
                &this,
                "_ledger_setup",
                Args::new([world
                    .look_up(
                        "persistence.sqlite.gateway._delivery_ledger:_ensure_obligations_table",
                    )
                    .await?]),
            )
            .await?;
        world
            .call(&this, "_ledger_write", Args::new([fn_.clone()]))
            .await
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs._obligation_read`
fn delivery_obligation_verbs_obligation_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let read = locals.take("read");
        world
            .call(
                &this,
                "_ledger_setup",
                Args::new([world
                    .look_up(
                        "persistence.sqlite.gateway._delivery_ledger:_ensure_obligations_table",
                    )
                    .await?]),
            )
            .await?;
        world
            .call(&this, "_ledger_read", Args::new([read.clone()]))
            .await
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.record_delivery_obligation`
fn delivery_obligation_verbs_record_delivery_obligation(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let obligation_id = locals.shared("obligation_id");
        let session_key = locals.shared("session_key");
        let platform = locals.shared("platform");
        let chat_id = locals.shared("chat_id");
        let thread_id = locals.shared("thread_id");
        let content = locals.shared("content");
        let adapter_profile = locals.shared("adapter_profile");
        let owner = locals.take("owner");
        let routing_metadata = locals.shared("routing_metadata");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(world, "time:time", Args::default()).await?,
                Val::tuple([
                    world.get(&owner, "pid").await?,
                    world.get(&owner, "started_at").await?,
                ]),
            ]),
        )
        .await?;
        let now = Shared::of(part_1);
        let [part_3, part_4] = unpack(world, &part_2).await?;
        let pid = Shared::of(part_3);
        let started = Shared::of(part_4);
        let do_ = world.closure("persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.record_delivery_obligation.<locals>._do", &[], delivery_obligation_verbs_record_delivery_obligation_do, vec![Param { name: "conn", kind: "", default: None }], &[("adapter_profile", &adapter_profile), ("chat_id", &chat_id), ("content", &content), ("now", &now), ("obligation_id", &obligation_id), ("pid", &pid), ("platform", &platform), ("routing_metadata", &routing_metadata), ("session_key", &session_key), ("started", &started), ("thread_id", &thread_id)]);
        let scope_5 = call(
            world,
            "persistence.sqlite.gateway._delivery_ledger:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            world
                .call(&this, "_obligation_write", Args::new([do_.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_5, done_6).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.record_delivery_obligation.<locals>._do`
fn delivery_obligation_verbs_record_delivery_obligation_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let adapter_profile = locals.shared("adapter_profile");
        let chat_id = locals.shared("chat_id");
        let content = locals.shared("content");
        let now = locals.shared("now");
        let obligation_id = locals.shared("obligation_id");
        let pid = locals.shared("pid");
        let platform = locals.shared("platform");
        let routing_metadata = locals.shared("routing_metadata");
        let session_key = locals.shared("session_key");
        let started = locals.shared("started");
        let thread_id = locals.shared("thread_id");
        world.call(&conn, "execute", Args::new([text("INSERT OR REPLACE INTO delivery_obligations\n                   (obligation_id, session_key, platform, chat_id, thread_id,\n                    content, state, attempts, created_at, updated_at,\n                    owner_pid, owner_started_at, adapter_profile, routing_metadata)\n                   VALUES (?, ?, ?, ?, ?, ?, 'pending', 0, ?, ?, ?, ?, ?, ?)"), Val::tuple([obligation_id.get(), session_key.get(), platform.get(), call(world, "builtins:str", Args::new([chat_id.get()])).await?, if world.is_true(&thread_id.get()).await? { call(world, "builtins:str", Args::new([thread_id.get()])).await? } else { Val::None }, content.get(), now.get(), now.get(), pid.get(), started.get(), if world.is_true(&adapter_profile.get()).await? { world.call(&call(world, "builtins:str", Args::new([adapter_profile.get()])).await?, "strip", Args::default()).await? } else { text("default") }, routing_metadata.get()])])).await?;
        call(
            world,
            "persistence.sqlite.gateway._delivery_ledger:_prune_unlocked",
            Args::new([conn.clone(), now.get()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.record_crash_left_reply`
fn delivery_obligation_verbs_record_crash_left_reply(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let obligation_id = locals.shared("obligation_id");
        let session_key = locals.shared("session_key");
        let platform = locals.shared("platform");
        let chat_id = locals.shared("chat_id");
        let thread_id = locals.shared("thread_id");
        let content = locals.shared("content");
        let since = locals.shared("since");
        let adapter_profile = locals.shared("adapter_profile");
        let now = Shared::of(call(world, "time:time", Args::default()).await?);
        let do_ = world.closure("persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.record_crash_left_reply.<locals>._do", &[], delivery_obligation_verbs_record_crash_left_reply_do, vec![Param { name: "conn", kind: "", default: None }], &[("adapter_profile", &adapter_profile), ("chat_id", &chat_id), ("content", &content), ("now", &now), ("obligation_id", &obligation_id), ("platform", &platform), ("session_key", &session_key), ("since", &since), ("thread_id", &thread_id)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway._delivery_ledger:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(&this, "_obligation_write", Args::new([do_.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.record_crash_left_reply.<locals>._do`
fn delivery_obligation_verbs_record_crash_left_reply_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let adapter_profile = locals.shared("adapter_profile");
        let chat_id = locals.shared("chat_id");
        let content = locals.shared("content");
        let now = locals.shared("now");
        let obligation_id = locals.shared("obligation_id");
        let platform = locals.shared("platform");
        let session_key = locals.shared("session_key");
        let since = locals.shared("since");
        let thread_id = locals.shared("thread_id");
        world.call(&conn, "execute", Args::new([text("INSERT OR IGNORE INTO delivery_obligations\n                   (obligation_id, session_key, platform, chat_id, thread_id,\n                    content, state, attempts, created_at, updated_at,\n                    owner_pid, owner_started_at, adapter_profile)\n                   SELECT ?, ?, ?, ?, ?, ?, 'attempting', 0, ?, ?, NULL, NULL, ?\n                   WHERE NOT EXISTS (SELECT 1 FROM delivery_obligations\n                                     WHERE session_key = ? AND content = ? AND created_at >= ?)"), Val::tuple([obligation_id.get(), session_key.get(), platform.get(), call(world, "builtins:str", Args::new([chat_id.get()])).await?, if world.is_true(&thread_id.get()).await? { call(world, "builtins:str", Args::new([thread_id.get()])).await? } else { Val::None }, content.get(), now.get(), now.get(), if world.is_true(&adapter_profile.get()).await? { world.call(&call(world, "builtins:str", Args::new([adapter_profile.get()])).await?, "strip", Args::default()).await? } else { text("default") }, session_key.get(), content.get(), since.get()])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs._update_state`
fn delivery_obligation_verbs_update_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let obligation_id = locals.shared("obligation_id");
        let state = locals.shared("state");
        let error = locals.shared("error");
        let do_ = world.closure("persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs._update_state.<locals>._do", &[], delivery_obligation_verbs_update_state_do, vec![Param { name: "conn", kind: "", default: None }], &[("error", &error), ("obligation_id", &obligation_id), ("state", &state)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway._delivery_ledger:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(&this, "_obligation_write", Args::new([do_.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs._update_state.<locals>._do`
fn delivery_obligation_verbs_update_state_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let error = locals.shared("error");
        let obligation_id = locals.shared("obligation_id");
        let state = locals.shared("state");
        world.call(&conn, "execute", Args::new([text("UPDATE delivery_obligations\n                   SET state=?, updated_at=?, last_error=?\n                   WHERE obligation_id=?"), Val::tuple([state.get(), call(world, "time:time", Args::default()).await?, if world.is_true(&error.get()).await? { item(world, &error.get(), &slice(world, Val::None, Val::Int(500), Val::None).await?).await? } else { Val::None }, obligation_id.get()])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.mark_obligation_attempting`
fn delivery_obligation_verbs_mark_obligation_attempting(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let obligation_id = locals.take("obligation_id");
        world
            .call(
                &this,
                "_update_state",
                Args::new([obligation_id.clone(), text("attempting")]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.mark_obligation_delivered`
fn delivery_obligation_verbs_mark_obligation_delivered(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let obligation_id = locals.take("obligation_id");
        world
            .call(
                &this,
                "_update_state",
                Args::new([obligation_id.clone(), text("delivered")]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.mark_obligation_failed`
fn delivery_obligation_verbs_mark_obligation_failed(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let obligation_id = locals.take("obligation_id");
        let error = locals.take("error");
        world
            .call(
                &this,
                "_update_state",
                Args::new([obligation_id.clone(), text("failed")]).with("error", error.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.release_runtime_obligation_claim`
fn delivery_obligation_verbs_release_runtime_obligation_claim(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let obligation_id = locals.shared("obligation_id");
        let error = locals.shared("error");
        let owner = locals.take("owner");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world.get(&owner, "pid").await?,
                world.get(&owner, "started_at").await?,
            ]),
        )
        .await?;
        let pid = Shared::of(part_1);
        let started = Shared::of(part_2);
        if started.get().is_none() {
            return Ok(Val::Bool(false));
        }
        let do_ = world.closure("persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.release_runtime_obligation_claim.<locals>._do", &[], delivery_obligation_verbs_release_runtime_obligation_claim_do, vec![Param { name: "conn", kind: "", default: None }], &[("error", &error), ("obligation_id", &obligation_id), ("pid", &pid), ("started", &started)]);
        let scope_3 = call(
            world,
            "persistence.sqlite.gateway._delivery_ledger:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&this, "_obligation_write", Args::new([do_.clone()]))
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

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.release_runtime_obligation_claim.<locals>._do`
fn delivery_obligation_verbs_release_runtime_obligation_claim_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let error = locals.shared("error");
        let obligation_id = locals.shared("obligation_id");
        let pid = locals.shared("pid");
        let started = locals.shared("started");
        let cursor = world.call(&conn, "execute", Args::new([text("UPDATE delivery_obligations\n                   SET state='failed', attempts=CASE\n                           WHEN attempts > 0 THEN attempts - 1 ELSE 0 END,\n                       updated_at=?, last_error=?\n                   WHERE obligation_id=? AND state='attempting'\n                     AND owner_pid IS ? AND owner_started_at IS ?"), Val::tuple([call(world, "time:time", Args::default()).await?, if world.is_true(&error.get()).await? { item(world, &error.get(), &slice(world, Val::None, Val::Int(500), Val::None).await?).await? } else { Val::None }, obligation_id.get(), pid.get(), started.get()])])).await?;
        call(
            world,
            "builtins:bool",
            Args::new([world.get(&cursor, "rowcount").await?]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.sweep_recoverable_obligations`
fn delivery_obligation_verbs_sweep_recoverable_obligations(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let now = locals.shared("now");
        let deliverable_platforms = locals.shared("deliverable_platforms");
        let deliverable_targets = locals.shared("deliverable_targets");
        let owner = locals.take("owner");
        let dead_owners = locals.shared("dead_owners");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                if !now.get().is_none() {
                    now.get()
                } else {
                    call(world, "time:time", Args::default()).await?
                },
                Val::tuple([
                    world.get(&owner, "pid").await?,
                    world.get(&owner, "started_at").await?,
                ]),
            ]),
        )
        .await?;
        now.set(part_1);
        let [part_3, part_4] = unpack(world, &part_2).await?;
        let pid = Shared::of(part_3);
        let started = Shared::of(part_4);
        let do_ = world.closure("persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.sweep_recoverable_obligations.<locals>._do", &[], delivery_obligation_verbs_sweep_recoverable_obligations_do, vec![Param { name: "conn", kind: "", default: None }], &[("dead_owners", &dead_owners), ("deliverable_platforms", &deliverable_platforms), ("deliverable_targets", &deliverable_targets), ("now", &now), ("pid", &pid), ("started", &started)]);
        let scope_5 = call(
            world,
            "persistence.sqlite.gateway._delivery_ledger:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&this, "_obligation_write", Args::new([do_.clone()]))
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.sweep_recoverable_obligations.<locals>._do`
fn delivery_obligation_verbs_sweep_recoverable_obligations_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let dead_owners = locals.shared("dead_owners");
        let deliverable_platforms = locals.shared("deliverable_platforms");
        let deliverable_targets = locals.shared("deliverable_targets");
        let now = locals.shared("now");
        let pid = locals.shared("pid");
        let started = locals.shared("started");
        let claimed = list(vec![]);
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT obligation_id, session_key, platform, chat_id, thread_id,\n                          content, state, attempts, created_at,\n                          owner_pid, owner_started_at, adapter_profile, last_error, updated_at, routing_metadata\n                   FROM delivery_obligations\n                   WHERE state IN ('pending', 'attempting', 'failed')")])).await?, "fetchall", Args::default()).await?;
        let mut cursor = Val::None;
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [
                part_3,
                part_4,
                part_5,
                part_6,
                part_7,
                part_8,
                part_9,
                part_10,
                part_11,
                part_12,
                part_13,
                part_14,
                part_15,
                part_16,
                part_17,
            ] = unpack(world, &thing_2).await?;
            let oid = part_3;
            let session_key = part_4;
            let platform = part_5;
            let chat_id = part_6;
            let thread_id = part_7;
            let content = part_8;
            let state = part_9;
            let attempts = part_10;
            let created_at = part_11;
            let owner_pid = part_12;
            let owner_started_at = part_13;
            let adapter_profile = part_14;
            let last_error = part_15;
            let updated_at = part_16;
            let routing_metadata = part_17;
            if !contains(
                world,
                &dead_owners.get(),
                &call(
                    world,
                    "persistence.sqlite.gateway._delivery_ledger:RecordedOwner",
                    Args::default()
                        .with("pid", owner_pid.clone())
                        .with("started_at", owner_started_at.clone()),
                )
                .await?,
            )
            .await?
            {
                continue;
            }
            if (ordered(world, &attempts, &world.look_up("persistence.sqlite.gateway._delivery_ledger:OBLIGATION_MAX_ATTEMPTS").await?, std::cmp::Ordering::is_ge).await?) || (ordered(world, &op(world, Op::Sub, &now.get(), &created_at).await?, &world.look_up("persistence.sqlite.gateway._delivery_ledger:OBLIGATION_STALE_AFTER_SECONDS").await?, std::cmp::Ordering::is_gt).await?) {
world.call(&conn, "execute", Args::new([text("UPDATE delivery_obligations\n                           SET state='abandoned', updated_at=? WHERE obligation_id=?"), Val::tuple([now.get(), oid.clone()])])).await?;
continue;
}
            if (!deliverable_platforms.get().is_none()
                && (!contains(world, &deliverable_platforms.get(), &platform).await?))
                || (!deliverable_targets.get().is_none()
                    && (!contains(
                        world,
                        &deliverable_targets.get(),
                        &Val::tuple([platform.clone(), adapter_profile.clone()]),
                    )
                    .await?))
            {
                continue;
            }
            let flood_row = {
                let first_18 = Val::Bool(equal(world, &state, &text("failed")).await?);
                if world.is_true(&first_18).await? {
                    call(
                        world,
                        "persistence.sqlite.gateway._delivery_ledger:is_flood_error",
                        Args::new([last_error.clone()]),
                    )
                    .await?
                } else {
                    first_18
                }
            };
            if world.is_true(&flood_row).await?
                && (ordered(
                    world,
                    &now.get(),
                    &call(
                        world,
                        "persistence.sqlite.gateway._delivery_ledger:flood_not_before",
                        Args::new([updated_at.clone(), last_error.clone()]),
                    )
                    .await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                cursor = world.call(&conn, "execute", Args::new([text("UPDATE delivery_obligations\n                           SET owner_pid=?, owner_started_at=?,\n                               adapter_profile=COALESCE(adapter_profile, 'default')\n                           WHERE obligation_id=? AND (owner_pid IS ? OR owner_pid=?)"), Val::tuple([pid.get(), started.get(), oid.clone(), owner_pid.clone(), owner_pid.clone()])])).await?;
                if world
                    .is_true(&world.get(&cursor, "rowcount").await?)
                    .await?
                {
                    world.call(&claimed, "append", Args::new([call(world, "persistence.sqlite.gateway._delivery_ledger:ClaimedObligation", Args::default().with("obligation_id", oid.clone()).with("session_key", session_key.clone()).with("platform", platform.clone()).with("chat_id", chat_id.clone()).with("thread_id", thread_id.clone()).with("content", content.clone()).with("profile", { let first_19 = adapter_profile.clone();
if world.is_true(&first_19).await? { first_19 } else { text("default") } }).with("attempts", attempts.clone()).with("adopted", Val::Bool(true)).with("not_before", call(world, "persistence.sqlite.gateway._delivery_ledger:flood_not_before", Args::new([updated_at.clone(), last_error.clone()])).await?)).await?])).await?;
                }
                continue;
            }
            cursor = world.call(&conn, "execute", Args::new([text("UPDATE delivery_obligations\n                       SET owner_pid=?, owner_started_at=?, attempts=attempts+1, updated_at=?,\n                           adapter_profile=COALESCE(adapter_profile, 'default'), state='attempting',\n                           last_error=CASE WHEN ? THEN NULL ELSE last_error END\n                       WHERE obligation_id=? AND (owner_pid IS ? OR owner_pid=?)"), Val::tuple([pid.get(), started.get(), now.get(), if world.is_true(&flood_row).await? { Val::Int(1) } else { Val::Int(0) }, oid.clone(), owner_pid.clone(), owner_pid.clone()])])).await?;
            if world
                .is_true(&world.get(&cursor, "rowcount").await?)
                .await?
            {
                world
                    .call(
                        &claimed,
                        "append",
                        Args::new([call(
                            world,
                            "persistence.sqlite.gateway._delivery_ledger:_claimed_row",
                            Args::new([
                                oid.clone(),
                                session_key.clone(),
                                platform.clone(),
                                chat_id.clone(),
                                thread_id.clone(),
                                content.clone(),
                                attempts.clone(),
                                {
                                    let first_20 = adapter_profile.clone();
                                    if world.is_true(&first_20).await? {
                                        first_20
                                    } else {
                                        text("default")
                                    }
                                },
                            ])
                            .with(
                                "needs_marker",
                                Val::Bool(
                                    (!equal(world, &state, &text("pending")).await?)
                                        || (ordered(
                                            world,
                                            &attempts,
                                            &Val::Int(0),
                                            std::cmp::Ordering::is_gt,
                                        )
                                        .await?),
                                ),
                            )
                            .with("flood", flood_row.clone())
                            .with("last_error", last_error.clone())
                            .with("routing_metadata", routing_metadata.clone()),
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        call(world, "builtins:tuple", Args::new([claimed.clone()])).await
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.sweep_failed_obligations_for_runtime`
fn delivery_obligation_verbs_sweep_failed_obligations_for_runtime(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let platform = locals.shared("platform");
        let now = locals.shared("now");
        let profile = locals.take("profile");
        let owner = locals.take("owner");
        let due = locals.shared("due");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                if !now.get().is_none() {
                    now.get()
                } else {
                    call(world, "time:time", Args::default()).await?
                },
                Val::tuple([
                    world.get(&owner, "pid").await?,
                    world.get(&owner, "started_at").await?,
                ]),
            ]),
        )
        .await?;
        now.set(part_1);
        let [part_3, part_4] = unpack(world, &part_2).await?;
        let pid = Shared::of(part_3);
        let started = Shared::of(part_4);
        if started.get().is_none() {
            return Ok(Val::tuple([]));
        }
        let expected_profile = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway._delivery_ledger:_expected_profile",
                Args::new([profile.clone()]),
            )
            .await?,
        );
        let do_ = world.closure("persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.sweep_failed_obligations_for_runtime.<locals>._do", &[], delivery_obligation_verbs_sweep_failed_obligations_for_runtime_do, vec![Param { name: "conn", kind: "", default: None }], &[("due", &due), ("expected_profile", &expected_profile), ("now", &now), ("pid", &pid), ("platform", &platform), ("started", &started)]);
        let scope_5 = call(
            world,
            "persistence.sqlite.gateway._delivery_ledger:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&this, "_obligation_write", Args::new([do_.clone()]))
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.sweep_failed_obligations_for_runtime.<locals>._do`
fn delivery_obligation_verbs_sweep_failed_obligations_for_runtime_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let due = locals.shared("due");
        let expected_profile = locals.shared("expected_profile");
        let now = locals.shared("now");
        let pid = locals.shared("pid");
        let platform = locals.shared("platform");
        let started = locals.shared("started");
        let claimed = list(vec![]);
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT obligation_id, session_key, platform, chat_id, thread_id,\n                          content, attempts, created_at, owner_pid,\n                          owner_started_at, last_error, adapter_profile, updated_at, routing_metadata\n                   FROM delivery_obligations\n                   WHERE state='failed' AND platform=?"), Val::tuple([platform.get()])])).await?, "fetchall", Args::default()).await?;
        let current = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &rows).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row_2 = thing_3;
                new_1.put(item(world, &row_2, &Val::Int(0)).await?, row_2.clone());
            }
            new_1.done()
        };
        let mut each_4 = Each::of(world, &due.get()).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let item_ = thing_5;
            let row = world
                .call(
                    &current,
                    "get",
                    Args::new([world.get(&item_, "obligation_id").await?]),
                )
                .await?;
            if row.is_none() {
                continue;
            }
            let [
                part_6,
                part_7,
                part_8,
                part_9,
                part_10,
                part_11,
                part_12,
                part_13,
                part_14,
                part_15,
                part_16,
                part_17,
                part_18,
                part_19,
            ] = unpack(world, &row).await?;
            let oid = part_6;
            let session_key = part_7;
            let row_platform = part_8;
            let chat_id = part_9;
            let thread_id = part_10;
            let content = part_11;
            let attempts = part_12;
            let created_at = part_13;
            let owner_pid = part_14;
            let owner_started_at = part_15;
            let last_error = part_16;
            let adapter_profile = part_17;
            let updated_at = part_18;
            let routing_metadata = part_19;
            if (!equal(world, &adapter_profile, &expected_profile.get()).await?)
                || (!equal(world, &owner_pid, &pid.get()).await?)
                || (!equal(world, &owner_started_at, &started.get()).await?)
            {
                continue;
            }
            if !equal(
                world,
                &Val::tuple([updated_at.clone(), last_error.clone(), attempts.clone()]),
                &Val::tuple([
                    world.get(&item_, "updated_at").await?,
                    world.get(&item_, "last_error").await?,
                    world.get(&item_, "attempts").await?,
                ]),
            )
            .await?
            {
                continue;
            }
            let owner_guard = Val::tuple([
                now.get(),
                oid.clone(),
                owner_pid.clone(),
                owner_started_at.clone(),
            ]);
            if (ordered(world, &attempts, &world.look_up("persistence.sqlite.gateway._delivery_ledger:OBLIGATION_MAX_ATTEMPTS").await?, std::cmp::Ordering::is_ge).await?) || (ordered(world, &op(world, Op::Sub, &now.get(), &created_at).await?, &world.look_up("persistence.sqlite.gateway._delivery_ledger:OBLIGATION_STALE_AFTER_SECONDS").await?, std::cmp::Ordering::is_gt).await?) {
world.call(&conn, "execute", Args::new([text("UPDATE delivery_obligations\n                           SET state='abandoned', updated_at=?\n                           WHERE obligation_id=? AND state='failed'\n                             AND owner_pid IS ? AND owner_started_at IS ?"), owner_guard.clone()])).await?;
continue;
}
            if ordered(
                world,
                &now.get(),
                &world.get(&item_, "not_before").await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                continue;
            }
            let cursor = world.call(&conn, "execute", Args::new([text("UPDATE delivery_obligations\n                       SET state='attempting', attempts=attempts+1, updated_at=?, last_error=NULL\n                       WHERE obligation_id=? AND state='failed'\n                         AND owner_pid IS ? AND owner_started_at IS ?"), owner_guard.clone()])).await?;
            if world
                .is_true(&world.get(&cursor, "rowcount").await?)
                .await?
            {
                world
                    .call(
                        &claimed,
                        "append",
                        Args::new([call(
                            world,
                            "persistence.sqlite.gateway._delivery_ledger:_claimed_row",
                            Args::new([
                                oid.clone(),
                                session_key.clone(),
                                row_platform.clone(),
                                chat_id.clone(),
                                thread_id.clone(),
                                content.clone(),
                                attempts.clone(),
                                adapter_profile.clone(),
                            ])
                            .with("needs_marker", Val::Bool(true))
                            .with("runtime", Val::Bool(true))
                            .with(
                                "flood",
                                call(
                                    world,
                                    "persistence.sqlite.gateway._delivery_ledger:is_flood_error",
                                    Args::new([last_error.clone()]),
                                )
                                .await?,
                            )
                            .with("last_error", last_error.clone())
                            .with("routing_metadata", routing_metadata.clone()),
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        call(world, "builtins:tuple", Args::new([claimed.clone()])).await
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.list_owned_failed_obligations`
fn delivery_obligation_verbs_list_owned_failed_obligations(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let owner = locals.take("owner");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world.get(&owner, "pid").await?,
                world.get(&owner, "started_at").await?,
            ]),
        )
        .await?;
        let pid = Shared::of(part_1);
        let started = Shared::of(part_2);
        if started.get().is_none() {
            return Ok(Val::tuple([]));
        }
        let read = world.closure("persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.list_owned_failed_obligations.<locals>._read", &[], delivery_obligation_verbs_list_owned_failed_obligations_read, vec![Param { name: "conn", kind: "", default: None }], &[("pid", &pid), ("started", &started)]);
        let mut rows = Val::None;
        let scope_3 = call(
            world,
            "persistence.sqlite.gateway._delivery_ledger:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            rows = world
                .call(&this, "_obligation_read", Args::new([read.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_3, done_4).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(world, &rows).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let [part_8, part_9, part_10, part_11, part_12, part_13] =
                        unpack(world, &thing_7).await?;
                    let platform = part_8;
                    let adapter_profile = part_9;
                    let updated_at = part_10;
                    let last_error = part_11;
                    let attempts = part_12;
                    let created_at = part_13;
                    all_5.push(
                        call(
                            world,
                            "persistence.sqlite.gateway._delivery_ledger:FailedObligationRow",
                            Args::default()
                                .with("platform", platform.clone())
                                .with("adapter_profile", adapter_profile.clone())
                                .with("updated_at", updated_at.clone())
                                .with("last_error", last_error.clone())
                                .with("attempts", attempts.clone())
                                .with("created_at", created_at.clone()),
                        )
                        .await?,
                    );
                }
                all_5
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.list_owned_failed_obligations.<locals>._read`
fn delivery_obligation_verbs_list_owned_failed_obligations_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let pid = locals.shared("pid");
        let started = locals.shared("started");
        world.call(&world.call(&conn, "execute", Args::new([text("SELECT platform, adapter_profile, updated_at, last_error, attempts, created_at\n                   FROM delivery_obligations\n                   WHERE state='failed' AND owner_pid IS ? AND owner_started_at IS ?"), Val::tuple([pid.get(), started.get()])])).await?, "fetchall", Args::default()).await
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.list_obligation_owners`
fn delivery_obligation_verbs_list_obligation_owners(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let read = world.closure("persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.list_obligation_owners.<locals>._read", &[], delivery_obligation_verbs_list_obligation_owners_read, vec![Param { name: "conn", kind: "", default: None }], &[]);
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway._delivery_ledger:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = world
                .call(&this, "_obligation_read", Args::new([read.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &rows).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7] = unpack(world, &thing_5).await?;
                    let pid = part_6;
                    let started = part_7;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.gateway._delivery_ledger:RecordedOwner",
                            Args::default()
                                .with("pid", pid.clone())
                                .with("started_at", started.clone()),
                        )
                        .await?,
                    );
                }
                all_3
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.list_obligation_owners.<locals>._read`
fn delivery_obligation_verbs_list_obligation_owners_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        world.call(&world.call(&conn, "execute", Args::new([text("SELECT DISTINCT owner_pid, owner_started_at\n                   FROM delivery_obligations\n                   WHERE state IN ('pending', 'attempting', 'failed')")])).await?, "fetchall", Args::default()).await
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.list_runtime_retry_candidates`
fn delivery_obligation_verbs_list_runtime_retry_candidates(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let platform = locals.shared("platform");
        let profile = locals.take("profile");
        let owner = locals.take("owner");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world.get(&owner, "pid").await?,
                world.get(&owner, "started_at").await?,
            ]),
        )
        .await?;
        let pid = part_1;
        let started = part_2;
        if started.is_none() {
            return Ok(Val::tuple([]));
        }
        let expected_profile = call(
            world,
            "persistence.sqlite.gateway._delivery_ledger:_expected_profile",
            Args::new([profile.clone()]),
        )
        .await?;
        let read = world.closure("persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.list_runtime_retry_candidates.<locals>._read", &[], delivery_obligation_verbs_list_runtime_retry_candidates_read, vec![Param { name: "conn", kind: "", default: None }], &[("platform", &platform)]);
        let mut rows = Val::None;
        let scope_3 = call(
            world,
            "persistence.sqlite.gateway._delivery_ledger:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            rows = world
                .call(&this, "_obligation_read", Args::new([read.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_3, done_4).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(world, &rows).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let [
                        part_8,
                        part_9,
                        part_10,
                        part_11,
                        part_12,
                        part_13,
                        part_14,
                        part_15,
                        part_16,
                        part_17,
                        part_18,
                        part_19,
                        part_20,
                    ] = unpack(world, &thing_7).await?;
                    let oid = part_8;
                    let _session_key = part_9;
                    let _platform_2 = part_10;
                    let _chat_id = part_11;
                    let _thread_id = part_12;
                    let _content = part_13;
                    let attempts = part_14;
                    let _created_at = part_15;
                    let owner_pid = part_16;
                    let owner_started_at = part_17;
                    let last_error = part_18;
                    let adapter_profile = part_19;
                    let updated_at = part_20;
                    if !((equal(world, &adapter_profile, &expected_profile).await?)
                        && (equal(world, &owner_pid, &pid).await?)
                        && (equal(world, &owner_started_at, &started).await?))
                    {
                        continue;
                    }
                    all_5.push(
                        call(
                            world,
                            "persistence.sqlite.gateway._delivery_ledger:RetryCandidate",
                            Args::default()
                                .with("obligation_id", oid.clone())
                                .with("updated_at", updated_at.clone())
                                .with("last_error", last_error.clone())
                                .with("attempts", attempts.clone()),
                        )
                        .await?,
                    );
                }
                all_5
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.list_runtime_retry_candidates.<locals>._read`
fn delivery_obligation_verbs_list_runtime_retry_candidates_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let platform = locals.shared("platform");
        world.call(&world.call(&conn, "execute", Args::new([text("SELECT obligation_id, session_key, platform, chat_id, thread_id,\n                          content, attempts, created_at, owner_pid,\n                          owner_started_at, last_error, adapter_profile, updated_at\n                   FROM delivery_obligations\n                   WHERE state='failed' AND platform=?"), Val::tuple([platform.get()])])).await?, "fetchall", Args::default()).await
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.list_pending_obligation_sessions`
fn delivery_obligation_verbs_list_pending_obligation_sessions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let read = world.closure("persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.list_pending_obligation_sessions.<locals>._read", &[], delivery_obligation_verbs_list_pending_obligation_sessions_read, vec![Param { name: "conn", kind: "", default: None }], &[]);
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway._delivery_ledger:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = world
                .call(&this, "_ledger_probe_read", Args::new([read.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &rows).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6] = unpack(world, &thing_5).await?;
                    let key = part_6;
                    all_3.push(key.clone());
                }
                all_3
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.list_pending_obligation_sessions.<locals>._read`
fn delivery_obligation_verbs_list_pending_obligation_sessions_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        if !(world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM sqlite_master WHERE type='table' AND name='delivery_obligations'")])).await?, "fetchone", Args::default()).await?).await?) {
return Ok(Val::tuple([]));
}
        world.call(&world.call(&conn, "execute", Args::new([text("SELECT DISTINCT session_key FROM delivery_obligations\n                   WHERE state IN ('pending', 'attempting', 'failed')")])).await?, "fetchall", Args::default()).await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.gateway._delivery_ledger:_ensure_obligations_table",
        ensure_obligations_table
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:_prune_unlocked",
        prune_unlocked
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:_claimed_row",
        claimed_row
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:_expected_profile",
        expected_profile
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs._obligation_write",
        delivery_obligation_verbs_obligation_write
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs._obligation_read",
        delivery_obligation_verbs_obligation_read
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.record_delivery_obligation",
        delivery_obligation_verbs_record_delivery_obligation
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.record_delivery_obligation.<locals>._do",
        delivery_obligation_verbs_record_delivery_obligation_do
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.record_crash_left_reply",
        delivery_obligation_verbs_record_crash_left_reply
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.record_crash_left_reply.<locals>._do",
        delivery_obligation_verbs_record_crash_left_reply_do
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs._update_state",
        delivery_obligation_verbs_update_state
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs._update_state.<locals>._do",
        delivery_obligation_verbs_update_state_do
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.mark_obligation_attempting",
        delivery_obligation_verbs_mark_obligation_attempting
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.mark_obligation_delivered",
        delivery_obligation_verbs_mark_obligation_delivered
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.mark_obligation_failed",
        delivery_obligation_verbs_mark_obligation_failed
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.release_runtime_obligation_claim",
        delivery_obligation_verbs_release_runtime_obligation_claim
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.release_runtime_obligation_claim.<locals>._do",
        delivery_obligation_verbs_release_runtime_obligation_claim_do
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.sweep_recoverable_obligations",
        delivery_obligation_verbs_sweep_recoverable_obligations
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.sweep_recoverable_obligations.<locals>._do",
        delivery_obligation_verbs_sweep_recoverable_obligations_do
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.sweep_failed_obligations_for_runtime",
        delivery_obligation_verbs_sweep_failed_obligations_for_runtime
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.sweep_failed_obligations_for_runtime.<locals>._do",
        delivery_obligation_verbs_sweep_failed_obligations_for_runtime_do
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.list_owned_failed_obligations",
        delivery_obligation_verbs_list_owned_failed_obligations
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.list_owned_failed_obligations.<locals>._read",
        delivery_obligation_verbs_list_owned_failed_obligations_read
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.list_obligation_owners",
        delivery_obligation_verbs_list_obligation_owners
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.list_obligation_owners.<locals>._read",
        delivery_obligation_verbs_list_obligation_owners_read
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.list_runtime_retry_candidates",
        delivery_obligation_verbs_list_runtime_retry_candidates
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.list_runtime_retry_candidates.<locals>._read",
        delivery_obligation_verbs_list_runtime_retry_candidates_read
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.list_pending_obligation_sessions",
        delivery_obligation_verbs_list_pending_obligation_sessions
    ),
    code!(
        "persistence.sqlite.gateway._delivery_ledger:DeliveryObligationVerbs.list_pending_obligation_sessions.<locals>._read",
        delivery_obligation_verbs_list_pending_obligation_sessions_read
    ),
];
