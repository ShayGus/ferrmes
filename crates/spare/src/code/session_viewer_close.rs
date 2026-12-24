//! `gateway.session_viewer_close` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_viewer_close:_busy`
fn busy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        let target = locals.take("target");
        world
            .call(
                &world
                    .get(
                        &call(
                            world,
                            "gateway.session_viewer_close:authority_persistence",
                            Args::new([authority.clone()]),
                        )
                        .await?,
                        "admissions",
                    )
                    .await?,
                "ledger_busy",
                Args::new([session_id.clone(), target.clone()]),
            )
            .await
    })
}

/// `gateway.session_viewer_close:close_viewer_session`
fn close_viewer_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        let reason = locals.take("reason");
        let reset_to = locals.take("reset_to");
        let live = item(
            world,
            &world.get(&authority, "sessions").await?,
            &session_id,
        )
        .await?;
        if world
            .is_true(&world.get(&live, "subscribers").await?)
            .await?
        {
            return Ok(Val::None);
        }
        if world
            .is_true(
                &call(
                    world,
                    "gateway.session_viewer_close:is_history_mount",
                    Args::new([live.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let interrupt_for_session = world
            .look_up("agent.subagents.background:interrupt_for_session")
            .await?;
        let refuse_for_session = world
            .look_up("agent.subagents.background:refuse_for_session")
            .await?;
        let route = world.get(&live, "route").await?;
        let parents = call(
            world,
            "builtins:tuple",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([Val::tuple([
                        session_id.clone(),
                        call(
                            world,
                            "gateway.session_viewer_close:_physical_target",
                            Args::new([authority.clone(), session_id.clone()]),
                        )
                        .await?,
                    ])]),
                )
                .await?]),
        )
        .await?;
        world
            .call(
                &refuse_for_session,
                "__call__",
                Args::new([Val::tuple([
                    world.get(&authority, "profile_id").await?,
                    session_id.clone(),
                ])])
                .with("session_key", route.clone())
                .with("parent_session_ids", parents.clone()),
            )
            .await?;
        let mut each_1 = Each::of(world, &parents).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let parent = thing_2;
            world
                .call(
                    &interrupt_for_session,
                    "__call__",
                    Args::default()
                        .with("session_key", route.clone())
                        .with("parent_session_id", parent.clone())
                        .with("reason", {
                            let mut shown_3 = String::new();
                            shown_3.push_str("viewer_close:");
                            shown_3 += &shown(world, &reason, ' ', "").await?;
                            Val::from(shown_3)
                        }),
                )
                .await?;
        }
        let value_4 = call(
            world,
            "gateway.session_viewer_close:_PendingClose",
            Args::new([reason.clone()]).with("reset_to", reset_to.clone()),
        )
        .await?;
        let new_5 = value_4.clone();
        put_item(
            world,
            &world.get(&authority, "pending_closes").await?,
            &session_id,
            new_5,
        )
        .await?;
        let close = value_4.clone();
        world
            .wait(
                call(
                    world,
                    "gateway.session_viewer_close:_store_and_settle",
                    Args::new([
                        authority.clone(),
                        session_id.clone(),
                        live.clone(),
                        close.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_viewer_close:rearm_persisted_closes`
fn rearm_persisted_closes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let stored = call(
            world,
            "gateway.session_viewer_close:persisted_closes",
            Args::new([authority.clone()]),
        )
        .await?;
        let armed = list(vec![]);
        let mut each_1 =
            Each::of(world, &world.call(&stored, "items", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let session_id = part_3;
            let record = part_4;
            let live = world
                .call(
                    &world.get(&authority, "sessions").await?,
                    "get",
                    Args::new([session_id.clone()]),
                )
                .await?;
            if live.is_none()
                || world
                    .is_true(
                        &call(
                            world,
                            "gateway.session_viewer_close:is_history_mount",
                            Args::new([live.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                continue;
            }
            if world
                .is_true(&world.get(&live, "subscribers").await?)
                .await?
            {
                call(
                    world,
                    "gateway.session_viewer_close:forget_persisted_close",
                    Args::new([authority.clone(), session_id.clone(), record.clone()]),
                )
                .await?;
                continue;
            }
            world
                .call(
                    &world.get(&authority, "pending_closes").await?,
                    "setdefault",
                    Args::new([
                        session_id.clone(),
                        world
                            .call(
                                &world
                                    .look_up("gateway.session_viewer_close:_PendingClose")
                                    .await?,
                                "from_record",
                                Args::new([record.clone()]),
                            )
                            .await?,
                    ]),
                )
                .await?;
            world
                .call(&armed, "append", Args::new([session_id.clone()]))
                .await?;
        }
        Ok(armed.clone())
    })
}

/// `gateway.session_viewer_close:forget_finished_closes`
fn forget_finished_closes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let mut forgotten = Val::None;
        let mut done_1 = block(async {
            forgotten = world
                .call(
                    &world
                        .get(
                            &call(
                                world,
                                "gateway.session_viewer_close:authority_persistence",
                                Args::new([authority.clone()]),
                            )
                            .await?,
                            "runtime",
                        )
                        .await?,
                    "forget_finished_viewer_closes",
                    Args::new([world.get(&authority, "epoch").await?]),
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
                    .look_up("gateway.session_viewer_close:AuthorityRefusal")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("gateway.session_viewer_close:logger").await?,
                            "info",
                            Args::new([
                                text("Finished stored closes left in place: %s"),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Int(0)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&forgotten).await? {
            world
                .call(
                    &world.look_up("gateway.session_viewer_close:logger").await?,
                    "info",
                    Args::new([
                        text("Dropped %d stored close(s) whose session had already ended"),
                        forgotten.clone(),
                    ]),
                )
                .await?;
        }
        Ok(forgotten.clone())
    })
}

/// `gateway.session_viewer_close:arm_orphan_close`
fn arm_orphan_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        let reason = locals.take("reason");
        let grace = locals.take("grace");
        let live = world
            .call(
                &world.get(&authority, "sessions").await?,
                "get",
                Args::new([session_id.clone()]),
            )
            .await?;
        if !world.is_true(&grace).await?
            || live.is_none()
            || world
                .is_true(&world.get(&live, "subscribers").await?)
                .await?
            || world
                .is_true(
                    &call(
                        world,
                        "gateway.session_viewer_close:is_history_mount",
                        Args::new([live.clone()]),
                    )
                    .await?,
                )
                .await?
            || world
                .is_true(
                    &call(
                        world,
                        "gateway.session_viewer_close:_retired",
                        Args::new([authority.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        call(
            world,
            "gateway.session_viewer_close:cancel_orphan_close",
            Args::new([authority.clone(), session_id.clone()]),
        )
        .await?;
        let new_1 = call(
            world,
            "gateway.session_viewer_close:_call_later",
            Args::new([
                call(world, "asyncio:get_running_loop", Args::default()).await?,
                grace.clone(),
                call(
                    world,
                    "gateway.session_viewer_close:partial",
                    Args::new([
                        world
                            .look_up("gateway.session_viewer_close:_fire_orphan_close")
                            .await?,
                        authority.clone(),
                        session_id.clone(),
                        reason.clone(),
                    ]),
                )
                .await?,
            ]),
        )
        .await?;
        put_item(
            world,
            &world.get(&authority, "orphan_closes").await?,
            &session_id,
            new_1,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_viewer_close:arm_detached_orphan_close`
fn arm_detached_orphan_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.shared("authority");
        let session_id = locals.shared("session_id");
        let grace = world.closure(
            "gateway.session_viewer_close:arm_detached_orphan_close.<locals>.grace",
            &[],
            arm_detached_orphan_close_grace,
            vec![],
            &[("authority", &authority), ("session_id", &session_id)],
        );
        call(
            world,
            "gateway.session_viewer_close:arm_orphan_close",
            Args::new([
                authority.get(),
                session_id.get(),
                text("ws_orphan_reap"),
                world
                    .wait(call(world, "asyncio:to_thread", Args::new([grace.clone()])).await?)
                    .await?,
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_viewer_close:arm_detached_orphan_close.<locals>.grace`
fn arm_detached_orphan_close_grace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.shared("authority");
        let session_id = locals.shared("session_id");
        Ok(
            if world
                .is_true(
                    &call(
                        world,
                        "gateway.session_viewer_close:orphan_candidate",
                        Args::new([authority.get(), session_id.get()]),
                    )
                    .await?,
                )
                .await?
            {
                call(
                    world,
                    "gateway.session_viewer_close:orphan_close_grace",
                    Args::new([authority.get()]),
                )
                .await?
            } else {
                Val::Int(0)
            },
        )
    })
}

/// `gateway.session_viewer_close:arm_startup_orphan_closes`
fn arm_startup_orphan_closes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_ids = locals.take("session_ids");
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &call(
                        world,
                        "gateway.session_viewer_close:startup_orphan_delays",
                        Args::new([authority.clone(), session_ids.clone()]),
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
            let session_id = part_3;
            let delay = part_4;
            if !contains(
                world,
                &world.get(&authority, "pending_closes").await?,
                &session_id,
            )
            .await?
            {
                call(
                    world,
                    "gateway.session_viewer_close:arm_orphan_close",
                    Args::new([
                        authority.clone(),
                        session_id.clone(),
                        text("startup_orphan_reap"),
                        delay.clone(),
                    ]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `gateway.session_viewer_close:_fire_orphan_close`
fn fire_orphan_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        let reason = locals.take("reason");
        world
            .call(
                &world.get(&authority, "orphan_closes").await?,
                "pop",
                Args::new([session_id.clone(), Val::None]),
            )
            .await?;
        let live = world
            .call(
                &world.get(&authority, "sessions").await?,
                "get",
                Args::new([session_id.clone()]),
            )
            .await?;
        if live.is_none()
            || world
                .is_true(&world.get(&live, "subscribers").await?)
                .await?
            || (contains(
                world,
                &world.get(&authority, "pending_closes").await?,
                &session_id,
            )
            .await?)
            || world
                .is_true(
                    &call(
                        world,
                        "gateway.session_viewer_close:_retired",
                        Args::new([authority.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let value_1 = call(
            world,
            "gateway.session_viewer_close:_PendingClose",
            Args::new([reason.clone()]),
        )
        .await?;
        let new_2 = value_1.clone();
        put_item(
            world,
            &world.get(&authority, "pending_closes").await?,
            &session_id,
            new_2,
        )
        .await?;
        let close = value_1.clone();
        let settle = call(
            world,
            "gateway.session_viewer_close:partial",
            Args::new([
                world
                    .look_up("gateway.session_viewer_close:_store_and_settle")
                    .await?,
                authority.clone(),
                session_id.clone(),
                live.clone(),
                close.clone(),
            ]),
        )
        .await?;
        if equal(world, &reason, &text("startup_orphan_reap")).await? {
            call(
                world,
                "gateway.session_viewer_close:queue_close",
                Args::new([
                    authority.clone(),
                    session_id.clone(),
                    close.clone(),
                    settle.clone(),
                ]),
            )
            .await?;
        } else {
            let track_mutation = world
                .look_up("gateway.session_runtime_workers:track_mutation")
                .await?;
            world
                .call(
                    &track_mutation,
                    "__call__",
                    Args::new([
                        authority.clone(),
                        world.call(&settle, "__call__", Args::default()).await?,
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_viewer_close:queue_close`
fn queue_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        let close = locals.take("close");
        let settle = locals.take("settle");
        world
            .call(
                &world.get(&authority, "queued_closes").await?,
                "append",
                Args::new([Val::tuple([
                    session_id.clone(),
                    close.clone(),
                    settle.clone(),
                ])]),
            )
            .await?;
        if (world.get(&authority, "close_worker").await?.is_none())
            || world
                .is_true(
                    &world
                        .call(
                            &world.get(&authority, "close_worker").await?,
                            "done",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
        {
            world
                .set(
                    &authority,
                    "close_worker",
                    call(
                        world,
                        "asyncio:create_task",
                        Args::new([call(
                            world,
                            "gateway.session_viewer_close:_work_queued_closes",
                            Args::new([authority.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_viewer_close:_resolve_abandoned_unknown`
fn resolve_abandoned_unknown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        let live = locals.take("live");
        let close = locals.take("close");
        let rows = world
            .wait(
                call(
                    world,
                    "asyncio:to_thread",
                    Args::new([world
                        .get(
                            &call(
                                world,
                                "gateway.session_viewer_close:authority_persistence",
                                Args::new([authority.clone()]),
                            )
                            .await?,
                            "admissions.list",
                        )
                        .await?])
                    .with("session_id", session_id.clone()),
                )
                .await?,
            )
            .await?;
        let unknown = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &rows).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row_2 = thing_3;
                if !(equal(world, &world.get(&row_2, "status").await?, &text("unknown")).await?) {
                    continue;
                }
                all_1.push(row_2.clone());
            }
            all_1
        });
        if !world.is_true(&unknown).await? {
            return Ok(Val::Bool(true));
        }
        if contains(
            world,
            &world
                .look_up("gateway.session_viewer_close:ORPHAN_REASONS")
                .await?,
            &world.get(&close, "reason").await?,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let sessionref = world.look_up("gateway.session_contract:SessionRef").await?;
        let ref_ = world
            .call(
                &sessionref,
                "__call__",
                Args::new([
                    world.get(&authority, "profile_id").await?,
                    session_id.clone(),
                ]),
            )
            .await?;
        let mut exc = Val::None;
        let mut each_4 = Each::of(world, &unknown).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let row = thing_5;
            if !(world
                .is_true(
                    &call(
                        world,
                        "gateway.session_viewer_close:_still_pending",
                        Args::new([
                            authority.clone(),
                            session_id.clone(),
                            live.clone(),
                            close.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?)
            {
                return Ok(Val::Bool(false));
            }
            let mut done_6 = block(async {
                world
                    .wait(
                        world
                            .call(
                                &authority,
                                "resolve_unknown_as_owner",
                                Args::new([
                                    ref_.clone(),
                                    world.get(&row, "admission_id").await?,
                                    world.get(&row, "generation").await?,
                                ]),
                            )
                            .await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(
                    world,
                    &error_7,
                    &world
                        .look_up("gateway.session_viewer_close:AuthorityRefusal")
                        .await?,
                )
                .await?
                {
                    exc = Val::from(error_7.clone());
                    done_6 = block(async {
                        world
                            .call(
                                &world.look_up("gateway.session_viewer_close:logger").await?,
                                "warning",
                                Args::new([
                                    text("Unknown turn %s on closed session %s left paused: %s"),
                                    world.get(&row, "admission_id").await?,
                                    session_id.clone(),
                                    world.get(&exc, "reason").await?,
                                ]),
                            )
                            .await?;
                        return Ok(Flow::Return(Val::Bool(false)));
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            world.call(&world.look_up("gateway.session_viewer_close:logger").await?, "info", Args::new([text("Unknown turn %s resolved interrupted: its session %s was closed by its last viewer"), world.get(&row, "admission_id").await?, session_id.clone()])).await?;
        }
        call(
            world,
            "gateway.session_viewer_close:_still_pending",
            Args::new([
                authority.clone(),
                session_id.clone(),
                live.clone(),
                close.clone(),
            ]),
        )
        .await
    })
}

/// `gateway.session_viewer_close:_requeue_if_busy`
fn requeue_if_busy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        let live = locals.take("live");
        let target = locals.take("target");
        let close = locals.take("close");
        if !(world
            .is_true(
                &world
                    .wait(
                        call(
                            world,
                            "asyncio:to_thread",
                            Args::new([
                                world.look_up("gateway.session_viewer_close:_busy").await?,
                                authority.clone(),
                                session_id.clone(),
                                target.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?,
            )
            .await?)
        {
            if !contains(
                world,
                &world.get(&authority, "pending_closes").await?,
                &session_id,
            )
            .await?
            {
                world
                    .wait(
                        call(
                            world,
                            "asyncio:to_thread",
                            Args::new([
                                world
                                    .look_up("gateway.session_viewer_close:forget_persisted_close")
                                    .await?,
                                authority.clone(),
                                session_id.clone(),
                                world.get(&close, "record").await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?;
            }
            return Ok(Val::None);
        }
        if world
            .is_true(&world.get(&live, "subscribers").await?)
            .await?
            || (contains(
                world,
                &world.get(&authority, "pending_closes").await?,
                &session_id,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let new_1 = close.clone();
        put_item(
            world,
            &world.get(&authority, "pending_closes").await?,
            &session_id,
            new_1,
        )
        .await?;
        world
            .wait(
                call(
                    world,
                    "gateway.session_viewer_close:settle_viewer_close",
                    Args::new([authority.clone(), session_id.clone()]),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("gateway.session_viewer_close:_busy", busy),
    code!(
        "gateway.session_viewer_close:close_viewer_session",
        close_viewer_session
    ),
    code!(
        "gateway.session_viewer_close:rearm_persisted_closes",
        rearm_persisted_closes
    ),
    code!(
        "gateway.session_viewer_close:forget_finished_closes",
        forget_finished_closes
    ),
    code!(
        "gateway.session_viewer_close:arm_orphan_close",
        arm_orphan_close
    ),
    code!(
        "gateway.session_viewer_close:arm_detached_orphan_close",
        arm_detached_orphan_close
    ),
    code!(
        "gateway.session_viewer_close:arm_startup_orphan_closes",
        arm_startup_orphan_closes
    ),
    code!(
        "gateway.session_viewer_close:_fire_orphan_close",
        fire_orphan_close
    ),
    code!("gateway.session_viewer_close:queue_close", queue_close),
    code!(
        "gateway.session_viewer_close:_resolve_abandoned_unknown",
        resolve_abandoned_unknown
    ),
    code!(
        "gateway.session_viewer_close:_requeue_if_busy",
        requeue_if_busy
    ),
];
