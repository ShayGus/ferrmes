//! `gateway.session_authority` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_authority:LiveSession.__post_init__`
fn live_session_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "controls",
                call(
                    world,
                    "gateway.session_authority:PendingControls",
                    Args::new([world.get(&this, "event_stream").await?]),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_authority:_log_drain_failure`
fn log_drain_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        if world
            .is_true(&world.call(&task, "cancelled", Args::default()).await?)
            .await?
            || (world
                .call(&task, "exception", Args::default())
                .await?
                .is_none())
        {
            return Ok(Val::None);
        }
        let logging = world.look_up("logging").await?;
        world
            .call(
                &world
                    .call(
                        &logging,
                        "getLogger",
                        Args::new([text("gateway.session_authority")]),
                    )
                    .await?,
                "error",
                Args::new([
                    text("Session drain task died: %r"),
                    world.call(&task, "exception", Args::default()).await?,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority.authorize`
fn session_authority_authorize(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let actor = locals.take("actor");
        let ref_ = locals.take("ref");
        let capability = locals.take("capability");
        let require_serving = world
            .look_up("gateway.session_authorities:require_serving")
            .await?;
        world
            .call(&require_serving, "__call__", Args::new([this.clone()]))
            .await?;
        if (!equal(
            world,
            &world.get(&actor, "profile_id").await?,
            &world.get(&this, "profile_id").await?,
        )
        .await?)
            || (!equal(
                world,
                &world.get(&ref_, "profile_id").await?,
                &world.get(&this, "profile_id").await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_authority:AuthorityRefusal",
                    Args::new([text("profile_mismatch")]),
                )
                .await?,
            )
            .await);
        }
        if !contains(
            world,
            &world.get(&actor, "capabilities").await?,
            &capability,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_authority:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        if !contains(
            world,
            &world.get(&this, "sessions").await?,
            &world.get(&ref_, "session_id").await?,
        )
        .await?
        {
            let store = call(
                world,
                "gateway.session_authority:authority_persistence",
                Args::new([this.clone()]),
            )
            .await?;
            let row = world
                .call(
                    &world.get(&store, "sessions").await?,
                    "get",
                    Args::new([world.get(&ref_, "session_id").await?]),
                )
                .await?;
            if row.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_authority:AuthorityRefusal",
                        Args::new([text("not_found")]),
                    )
                    .await?,
                )
                .await);
            }
            let marks = world
                .call(
                    &world.get(&store, "bindings").await?,
                    "binding_marks",
                    Args::new([world.get(&ref_, "session_id").await?]),
                )
                .await?;
            if world.is_true(&world.get(&marks, "policy").await?).await?
                || world.is_true(&world.get(&marks, "legacy").await?).await?
                || world
                    .is_true(
                        &world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_1 = world.get(&row, "chat_id").await?;
                                        if world.is_true(&first_1).await? {
                                            first_1
                                        } else {
                                            text("")
                                        }
                                    }]),
                                )
                                .await?,
                                "startswith",
                                Args::new([text("local-")]),
                            )
                            .await?,
                    )
                    .await?
            {
                let restore_local_session = world
                    .look_up("gateway.session_local_recovery:restore_local_session")
                    .await?;
                world
                    .call(
                        &restore_local_session,
                        "__call__",
                        Args::new([this.clone(), world.get(&ref_, "session_id").await?]),
                    )
                    .await?;
            } else {
                let restore_routed_session = world
                    .look_up("gateway.session_route_recovery:restore_routed_session")
                    .await?;
                let mount_history = world
                    .look_up("gateway.session_history_mount:mount_history")
                    .await?;
                if (world
                    .call(
                        &restore_routed_session,
                        "__call__",
                        Args::new([this.clone(), world.get(&ref_, "session_id").await?]),
                    )
                    .await?
                    .is_none())
                    && !(world
                        .is_true(
                            &world
                                .call(
                                    &mount_history,
                                    "__call__",
                                    Args::new([
                                        this.clone(),
                                        actor.clone(),
                                        world.get(&ref_, "session_id").await?,
                                    ]),
                                )
                                .await?,
                        )
                        .await?)
                {
                    let restore_api_session = world
                        .look_up("gateway.session_api:restore_api_session")
                        .await?;
                    world
                        .call(
                            &restore_api_session,
                            "__call__",
                            Args::new([this.clone(), world.get(&ref_, "session_id").await?]),
                        )
                        .await?;
                }
            }
        }
        let is_history_mount = world
            .look_up("gateway.session_history_mount:is_history_mount")
            .await?;
        let require_history_access = world
            .look_up("gateway.session_history_mount:require_history_access")
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &is_history_mount,
                        "__call__",
                        Args::new([item(
                            world,
                            &world.get(&this, "sessions").await?,
                            &world.get(&ref_, "session_id").await?,
                        )
                        .await?]),
                    )
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &require_history_access,
                    "__call__",
                    Args::new([
                        this.clone(),
                        actor.clone(),
                        world.get(&ref_, "session_id").await?,
                        capability.clone(),
                    ]),
                )
                .await?;
        }
        let platform = world.look_up("gateway.config:Platform").await?;
        let source = world
            .get(
                &item(
                    world,
                    &world.get(&this, "sessions").await?,
                    &world.get(&ref_, "session_id").await?,
                )
                .await?,
                "source",
            )
            .await?;
        let same_owner = world.look_up("gateway.owner_identity:same_owner").await?;
        if !source.is_none()
            && (equal(
                world,
                &world.get(&source, "platform").await?,
                &world.get(&platform, "LOCAL").await?,
            )
            .await?)
            && !(world
                .is_true(
                    &world
                        .call(
                            &same_owner,
                            "__call__",
                            Args::new([
                                world.get(&source, "user_id").await?,
                                world.get(&actor, "subject").await?,
                            ]),
                        )
                        .await?,
                )
                .await?)
            && (!contains(
                world,
                &world.get(&actor, "capabilities").await?,
                &text("session:operator"),
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_authority:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        let touch_restored = world
            .look_up("gateway.session_retirement:touch_restored")
            .await?;
        world
            .call(
                &touch_restored,
                "__call__",
                Args::new([this.clone(), world.get(&ref_, "session_id").await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority._require_admission_open`
fn session_authority_require_admission_open(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let queue_only = locals.take("queue_only");
        if world.is_true(&world.get(&this, "retiring").await?).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_authority:AuthorityRefusal",
                    Args::new([text("runtime_draining")]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_true(&world.get(&this, "runner._draining").await?)
            .await?
        {
            let restart_wait_open = world
                .look_up("gateway.drain_control:restart_wait_open")
                .await?;
            if !(world.is_true(&queue_only).await?
                && world
                    .is_true(
                        &world
                            .call(
                                &restart_wait_open,
                                "__call__",
                                Args::new([world.get(&this, "runner").await?]),
                            )
                            .await?,
                    )
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_authority:AuthorityRefusal",
                        Args::new([text("runtime_draining")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority.logical_owner`
fn session_authority_logical_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        if !world.is_true(&session_id).await? {
            return Ok(session_id.clone());
        }
        let lineage = world
            .call(
                &world
                    .get(
                        &call(
                            world,
                            "gateway.session_authority:authority_persistence",
                            Args::new([this.clone()]),
                        )
                        .await?,
                        "lineage",
                    )
                    .await?,
                "lineage",
                Args::new([session_id.clone()]),
            )
            .await?;
        Ok(if world.is_true(&lineage).await? {
            item(world, &lineage, &Val::Int(0)).await?
        } else {
            session_id.clone()
        })
    })
}

/// `gateway.session_authority:SessionAuthority._publish_route`
fn session_authority_publish_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let source = locals.take("source");
        let sid = locals.take("sid");
        let route = locals.take("route");
        world
            .call(&this, "_require_admission_open", Args::default())
            .await?;
        if !contains(world, &world.get(&this, "sessions").await?, &sid).await? {
            let new_1 = call(
                world,
                "gateway.session_authority:LiveSession",
                Args::new([source.clone(), route.clone()]),
            )
            .await?;
            put_item(world, &world.get(&this, "sessions").await?, &sid, new_1).await?;
        }
        world
            .call(
                &this,
                "name_lane",
                Args::new([route.clone(), sid.clone(), source.clone()]),
            )
            .await?;
        call(
            world,
            "gateway.session_authority:SessionRef",
            Args::new([world.get(&this, "profile_id").await?, sid.clone()]),
        )
        .await
    })
}

/// `gateway.session_authority:SessionAuthority.name_lane`
fn session_authority_name_lane(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let route = locals.take("route");
        let sid = locals.take("sid");
        let source = locals.take("source");
        let detach = world.look_up("gateway.session_detached:detach").await?;
        let forget_detached = world
            .look_up("gateway.session_detached:forget_detached")
            .await?;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world.get(&this, "sessions").await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let other_sid = part_3;
            let other = part_4;
            if (equal(world, &world.get(&other, "route").await?, &route).await?)
                && (!equal(world, &other_sid, &sid).await?)
            {
                world
                    .call(
                        &detach,
                        "__call__",
                        Args::new([this.clone(), other.clone(), other_sid.clone()]),
                    )
                    .await?;
            }
        }
        let mut live = Val::None;
        if (!{
            live = world
                .call(
                    &world.get(&this, "sessions").await?,
                    "get",
                    Args::new([sid.clone()]),
                )
                .await?;
            live.clone()
        }
        .is_none())
            && (!equal(world, &world.get(&live, "route").await?, &route).await?)
        {
            let left = if world.is_true(&world.get(&live, "detached").await?).await? {
                world.get(&live, "route").await?
            } else {
                Val::None
            };
            let [part_5, part_6] =
                unpack(world, &Val::tuple([source.clone(), route.clone()])).await?;
            world.set(&live, "source", part_5).await?;
            world.set(&live, "route", part_6).await?;
            call(
                world,
                "gateway.session_authority:release_if_not_local",
                Args::new([this.clone(), sid.clone(), source.clone()]),
            )
            .await?;
            if !left.is_none() {
                world
                    .call(
                        &forget_detached,
                        "__call__",
                        Args::new([this.clone(), left.clone()]),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority._handle`
fn session_authority_handle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ref_ = locals.take("ref");
        let row = world
            .call(
                &world
                    .get(
                        &call(
                            world,
                            "gateway.session_authority:authority_persistence",
                            Args::new([this.clone()]),
                        )
                        .await?,
                        "sessions",
                    )
                    .await?,
                "get",
                Args::new([world.get(&ref_, "session_id").await?]),
            )
            .await?;
        if row.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_authority:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        let pending = world
            .call(&this, "_pending_rows", Args::new([ref_.clone()]))
            .await?;
        let state = if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &pending).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let r = thing_4;
                if (equal(
                    world,
                    &item(world, &r, &text("status")).await?,
                    &text("unknown"),
                )
                .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            text("unknown")
        } else {
            if {
                let mut found_5 = false;
                let mut each_7 = Each::of(world, &pending).await?;
                'search_6: while let Some(thing_8) = each_7.next(world).await? {
                    let r = thing_8;
                    if (equal(
                        world,
                        &item(world, &r, &text("status")).await?,
                        &text("started"),
                    )
                    .await?)
                    {
                        found_5 = true;
                        break 'search_6;
                    }
                }
                found_5
            } {
                text("running")
            } else {
                text("idle")
            }
        };
        call(
            world,
            "gateway.session_authority:SessionHandle",
            Args::new([
                ref_.clone(),
                world.get(&this, "instance_id").await?,
                world.get(&this, "epoch").await?,
                world.get(&row, "runtime_revision").await?,
                world.get(&row, "runtime_generation").await?,
                state.clone(),
            ]),
        )
        .await
    })
}

/// `gateway.session_authority:SessionAuthority.unless_deleted`
fn session_authority_unless_deleted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ref_ = locals.take("ref");
        let read = locals.take("read");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world.call(&read, "__call__", Args::default()).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world
                    .look_up("gateway.session_authority:AuthorityRefusal")
                    .await?,
            )
            .await?
            {
                done_1 = block(async {
                    if world
                        .call(
                            &world
                                .get(
                                    &call(
                                        world,
                                        "gateway.session_authority:authority_persistence",
                                        Args::new([this.clone()]),
                                    )
                                    .await?,
                                    "sessions",
                                )
                                .await?,
                            "get",
                            Args::new([world.get(&ref_, "session_id").await?]),
                        )
                        .await?
                        .is_none()
                    {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "gateway.session_authority:AuthorityRefusal",
                                Args::new([text("not_found")]),
                            )
                            .await?,
                            &Val::None,
                        )
                        .await);
                    }
                    return Err(error_2.clone());
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority.attach`
fn session_authority_attach(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let actor = locals.take("actor");
        let ref_ = locals.shared("ref");
        let history = locals.take("history");
        let replay_from = locals.take("replay_from");
        world
            .call(
                &this.get(),
                "authorize",
                Args::new([actor.clone(), ref_.get(), text("session:read")]),
            )
            .await?;
        let prepare_history = world
            .look_up("gateway.session_local_recovery:prepare_history")
            .await?;
        let transcript_target = Shared::of(
            world
                .look_up("gateway.session_local_recovery:transcript_target")
                .await?,
        );
        let keep_from_discard = world
            .look_up("gateway.session_onboarding:keep_from_discard")
            .await?;
        let prepared = if world.is_true(&history).await? {
            world
                .wait(
                    world
                        .call(
                            &prepare_history,
                            "__call__",
                            Args::new([this.get(), ref_.get()]),
                        )
                        .await?,
                )
                .await?
        } else {
            Val::None
        };
        if !world.is_true(&history).await? {
            world
                .call(
                    &this.get(),
                    "unless_deleted",
                    Args::new([
                        ref_.get(),
                        world.closure(
                            "gateway.session_authority:SessionAuthority.attach.<locals>.<lambda>",
                            &[],
                            session_authority_attach_lambda,
                            vec![],
                            &[
                                ("ref", &ref_),
                                ("self", &this),
                                ("transcript_target", &transcript_target),
                            ],
                        ),
                    ]),
                )
                .await?;
        }
        let mut live = Val::None;
        let mut snapshot = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([world
                    .look_up("gateway.session_authority:READ_THEN_LOCK_READS")
                    .await?]),
            )
            .await?,
        )
        .await?;
        let is_ended_6 = 'whole_3: {
            while let Some(thing_2) = each_1.next(world).await? {
                let _unused = thing_2;
                world
                    .call(
                        &this.get(),
                        "authorize",
                        Args::new([actor.clone(), ref_.get(), text("session:read")]),
                    )
                    .await?;
                live = item(
                    world,
                    &world.get(&this.get(), "sessions").await?,
                    &world.get(&ref_.get(), "session_id").await?,
                )
                .await?;
                let fence = world
                    .call(
                        &world.get(&live, "event_stream").await?,
                        "durable_watermark",
                        Args::default(),
                    )
                    .await?;
                let facts = world
                    .wait(
                        world
                            .call(
                                &world
                                    .get(
                                        &call(
                                            world,
                                            "gateway.session_authority:authority_persistence",
                                            Args::new([this.get()]),
                                        )
                                        .await?,
                                        "aio",
                                    )
                                    .await?,
                                "call",
                                Args::new([
                                    world.get(&this.get(), "_read_attach").await?,
                                    ref_.get(),
                                    live.clone(),
                                    history.clone(),
                                    prepared.clone(),
                                ]),
                            )
                            .await?,
                    )
                    .await?;
                if world
                    .is_true(
                        &world
                            .wait(
                                world
                                    .call(
                                        &keep_from_discard,
                                        "__call__",
                                        Args::new([
                                            this.get(),
                                            world.get(&ref_.get(), "session_id").await?,
                                        ]),
                                    )
                                    .await?,
                            )
                            .await?,
                    )
                    .await?
                    || (!is_same(
                        &world
                            .call(
                                &world.get(&this.get(), "sessions").await?,
                                "get",
                                Args::new([world.get(&ref_.get(), "session_id").await?]),
                            )
                            .await?,
                        &live,
                    ))
                {
                    continue;
                }
                world
                    .call(
                        &this.get(),
                        "authorize",
                        Args::new([actor.clone(), ref_.get(), text("session:read")]),
                    )
                    .await?;
                let scope_4 = world.get(&live, "event_stream.lock").await?;
                enter(world, &scope_4).await?;
                let done_5 = block(async {
                    if equal(
                        world,
                        &world
                            .call(
                                &world.get(&live, "event_stream").await?,
                                "durable_watermark",
                                Args::default(),
                            )
                            .await?,
                        &fence,
                    )
                    .await?
                    {
                        snapshot = world
                            .call(
                                &this.get(),
                                "_join_viewer",
                                Args::new([
                                    actor.clone(),
                                    ref_.get(),
                                    live.clone(),
                                    replay_from.clone(),
                                ])
                                .all(&facts, world)
                                .await?,
                            )
                            .await?;
                        return Ok(Flow::Break);
                    }
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_4, done_5).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break 'whole_3 false,
                    Flow::Continue => continue,
                }
            }
            true
        };
        if is_ended_6 {
            return Err(raised_from(
                world,
                &call(
                    world,
                    "gateway.session_authority:AuthorityRefusal",
                    Args::new([text("storage_unavailable")]),
                )
                .await?,
                &call(
                    world,
                    "gateway.session_authority:Overtaken",
                    Args::default(),
                )
                .await?,
            )
            .await);
        }
        let cancel_persisted_close = world
            .look_up("gateway.session_viewer_close:cancel_persisted_close")
            .await?;
        world
            .wait(
                world
                    .call(
                        &world
                            .get(
                                &call(
                                    world,
                                    "gateway.session_authority:authority_persistence",
                                    Args::new([this.get()]),
                                )
                                .await?,
                                "aio",
                            )
                            .await?,
                        "call",
                        Args::new([
                            cancel_persisted_close.clone(),
                            this.get(),
                            world.get(&ref_.get(), "session_id").await?,
                        ]),
                    )
                    .await?,
            )
            .await?;
        let reask_on_attach = world
            .look_up("gateway.session_deferred_pick:reask_on_attach")
            .await?;
        world
            .wait(
                world
                    .call(
                        &reask_on_attach,
                        "__call__",
                        Args::new([this.get(), ref_.get(), live.clone()]),
                    )
                    .await?,
            )
            .await?;
        Ok(snapshot.clone())
    })
}

/// `gateway.session_authority:SessionAuthority.attach.<locals>.<lambda>`
fn session_authority_attach_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ref_ = locals.shared("ref");
        let this = locals.shared("self");
        let transcript_target = locals.shared("transcript_target");
        Ok(world
            .call(
                &transcript_target.get(),
                "__call__",
                Args::new([this.get(), ref_.get()]),
            )
            .await?)
    })
}

/// `gateway.session_authority:SessionAuthority._retire_overflowed`
fn session_authority_retire_overflowed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let transport = locals.take("transport");
        let live = item(world, &world.get(&this, "sessions").await?, &session_id).await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:list",
                Args::new([world
                    .call(
                        &world.get(&live, "subscribers").await?,
                        "items",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let subscription = part_3;
            let member = part_4;
            if is_same(
                &world
                    .call(
                        &world.get(&this, "events").await?,
                        "get",
                        Args::new([world.get(&member, "transport_id").await?]),
                    )
                    .await?,
                &transport,
            ) {
                remove_item(
                    world,
                    &world.get(&live, "subscribers").await?,
                    &subscription,
                )
                .await?;
            }
        }
        let detached = world.look_up("gateway.session_presence:detached").await?;
        world
            .call(
                &detached,
                "__call__",
                Args::new([this.clone(), transport.clone(), session_id.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority.detach`
fn session_authority_detach(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let actor = locals.take("actor");
        let subscription_id = locals.take("subscription_id");
        let end_reason = locals.take("end_reason");
        let orphaned = locals.take("orphaned");
        let reset_to = locals.take("reset_to");
        let mut transport = Val::None;
        let mut detached = Val::None;
        let mut release_editor_mcp = Val::None;
        let mut close_viewer_session = Val::None;
        let mut end_idle_acp_session = Val::None;
        let mut reopen_if_reattached = Val::None;
        let mut arm_detached_orphan_close = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world.get(&this, "sessions").await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let session_id = part_3;
            let live = part_4;
            if contains(
                world,
                &world.get(&live, "subscribers").await?,
                &subscription_id,
            )
            .await?
            {
                if !equal(
                    world,
                    &item(
                        world,
                        &world.get(&live, "subscribers").await?,
                        &subscription_id,
                    )
                    .await?,
                    &actor,
                )
                .await?
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "gateway.session_authority:AuthorityRefusal",
                            Args::new([text("permission_denied")]),
                        )
                        .await?,
                    )
                    .await);
                }
                remove_item(
                    world,
                    &world.get(&live, "subscribers").await?,
                    &subscription_id,
                )
                .await?;
                transport = world
                    .call(
                        &world.get(&this, "events").await?,
                        "get",
                        Args::new([world.get(&actor, "transport_id").await?]),
                    )
                    .await?;
                if !transport.is_none() {
                    world
                        .call(
                            &world.get(&live, "event_stream.fanout").await?,
                            "detach",
                            Args::new([transport.clone()]),
                        )
                        .await?;
                    detached = world.look_up("gateway.session_presence:detached").await?;
                    world
                        .call(
                            &detached,
                            "__call__",
                            Args::new([this.clone(), transport.clone(), session_id.clone()]),
                        )
                        .await?;
                }
                if !(world
                    .is_true(&world.get(&live, "subscribers").await?)
                    .await?)
                {
                    release_editor_mcp = world
                        .look_up("gateway.session_local_mcp:release_editor_mcp")
                        .await?;
                    let own_5 = live.clone();
                    let new = change(
                        world,
                        Op::Add,
                        &world.get(&own_5, "detaching").await?,
                        &Val::Int(1),
                    )
                    .await?;
                    world.set(&own_5, "detaching", new).await?;
                    let done_6 = block(async {
                        world
                            .wait(
                                call(
                                    world,
                                    "asyncio:to_thread",
                                    Args::new([
                                        release_editor_mcp.clone(),
                                        this.clone(),
                                        list(vec![session_id.clone()]),
                                    ]),
                                )
                                .await?,
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    let end_7 = block(async {
                        let own_8 = live.clone();
                        let new = change(
                            world,
                            Op::Sub,
                            &world.get(&own_8, "detaching").await?,
                            &Val::Int(1),
                        )
                        .await?;
                        world.set(&own_8, "detaching", new).await?;
                        Ok(Flow::Next)
                    })
                    .await?;
                    match end_7 {
                        Flow::Next => {}
                        Flow::Return(value) => return Ok(value),
                        Flow::Break => break,
                        Flow::Continue => continue,
                    }
                    match done_6? {
                        Flow::Next => {}
                        Flow::Return(value) => return Ok(value),
                        Flow::Break => break,
                        Flow::Continue => continue,
                    }
                    if world.is_true(&end_reason).await? {
                        close_viewer_session = world
                            .look_up("gateway.session_viewer_close:close_viewer_session")
                            .await?;
                        world
                            .wait(
                                world
                                    .call(
                                        &close_viewer_session,
                                        "__call__",
                                        Args::new([
                                            this.clone(),
                                            session_id.clone(),
                                            end_reason.clone(),
                                        ])
                                        .with("reset_to", reset_to.clone()),
                                    )
                                    .await?,
                            )
                            .await?;
                        return Ok(Val::None);
                    }
                    end_idle_acp_session = world
                        .look_up("gateway.session_acp_lifecycle:end_idle_acp_session")
                        .await?;
                    reopen_if_reattached = world
                        .look_up("gateway.session_acp_lifecycle:reopen_if_reattached")
                        .await?;
                    world
                        .wait(
                            call(
                                world,
                                "gateway.session_authority:tracked_write",
                                Args::new([
                                    this.clone(),
                                    call(
                                        world,
                                        "gateway.session_authority:partial",
                                        Args::new([
                                            end_idle_acp_session.clone(),
                                            this.clone(),
                                            session_id.clone(),
                                        ]),
                                    )
                                    .await?,
                                ])
                                .with(
                                    "then",
                                    call(
                                        world,
                                        "gateway.session_authority:partial",
                                        Args::new([
                                            reopen_if_reattached.clone(),
                                            this.clone(),
                                            session_id.clone(),
                                        ]),
                                    )
                                    .await?,
                                ),
                            )
                            .await?,
                        )
                        .await?;
                    if world.is_true(&orphaned).await? {
                        arm_detached_orphan_close = world
                            .look_up("gateway.session_viewer_close:arm_detached_orphan_close")
                            .await?;
                        world
                            .wait(
                                world
                                    .call(
                                        &arm_detached_orphan_close,
                                        "__call__",
                                        Args::new([this.clone(), session_id.clone()]),
                                    )
                                    .await?,
                            )
                            .await?;
                    }
                }
                return Ok(Val::None);
            }
        }
        return Err(raised(
            world,
            &call(
                world,
                "gateway.session_authority:AuthorityRefusal",
                Args::new([text("not_found")]),
            )
            .await?,
        )
        .await);
    })
}

/// `gateway.session_authority:SessionAuthority._schedule_pending_retry`
fn session_authority_schedule_pending_retry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let live = locals.shared("live");
        let ref_ = locals.shared("ref");
        let include_local_info = locals.take("include_local_info");
        let logging = Shared::of(world.look_up("logging").await?);
        world
            .call(
                &world
                    .call(
                        &logging.get(),
                        "getLogger",
                        Args::new([text("gateway.session_authority")]),
                    )
                    .await?,
                "warning",
                Args::new([
                    text("Snapshot publish for %s overtaken %d times; scheduling fresh publish"),
                    world.get(&ref_.get(), "session_id").await?,
                    world
                        .look_up("gateway.session_authority:READ_THEN_LOCK_READS")
                        .await?,
                ]),
            )
            .await?;
        let loop_ = Shared::of(Val::None);
        let mut done_1 = block(async {
            loop_.set(call(world, "asyncio:get_running_loop", Args::default()).await?);
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:RuntimeError")?).await? {
                done_1 = block(async {
                    loop_.set(
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([this.get(), text("_loop"), Val::None]),
                        )
                        .await?,
                    );
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if loop_.get().is_none()
            || world
                .is_true(
                    &world
                        .call(&loop_.get(), "is_closed", Args::default())
                        .await?,
                )
                .await?
            || world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([this.get(), text("_stopping"), Val::Bool(false)]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let scope_3 = world.get(&live.get(), "event_stream.lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([this.get(), text("_stopping"), Val::Bool(false)]),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            if world.is_true(&include_local_info).await? {
                let new_5 = Val::Bool(true);
                world
                    .set(&live.get(), "pending_retry_local_info", new_5)
                    .await?;
            } else {
                let new_6 = Val::Bool(true);
                world
                    .set(&live.get(), "pending_retry_pending", new_6)
                    .await?;
            }
            if world
                .is_true(&world.get(&live.get(), "pending_retry_scheduled").await?)
                .await?
                || (!world
                    .get(&live.get(), "pending_retry_task")
                    .await?
                    .is_none())
            {
                let new_7 = Val::Bool(true);
                world.set(&live.get(), "pending_retry_dirty", new_7).await?;
                return Ok(Flow::Return(Val::None));
            }
            let new_8 = Val::Bool(true);
            world
                .set(&live.get(), "pending_retry_scheduled", new_8)
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let retry = Shared::of(world.closure(
            "gateway.session_authority:SessionAuthority._schedule_pending_retry.<locals>.retry",
            &[],
            session_authority_schedule_pending_retry_retry,
            vec![],
            &[
                ("live", &live),
                ("logging", &logging),
                ("loop", &loop_),
                ("ref", &ref_),
                ("self", &this),
            ],
        ));
        let arm_timer = world.closure("gateway.session_authority:SessionAuthority._schedule_pending_retry.<locals>._arm_timer", &[], session_authority_schedule_pending_retry_arm_timer, vec![], &[("live", &live), ("loop", &loop_), ("ref", &ref_), ("retry", &retry), ("self", &this)]);
        let mut done_9 = block(async {
            world
                .call(
                    &loop_.get(),
                    "call_soon_threadsafe",
                    Args::new([arm_timer.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_10) = &done_9 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:RuntimeError")?).await? {
                done_9 = block(async {
                    let scope_11 = world.get(&live.get(), "event_stream.lock").await?;
                    enter(world, &scope_11).await?;
                    let done_12 = block(async {
                        let new_13 = Val::Bool(false);
                        world
                            .set(&live.get(), "pending_retry_scheduled", new_13)
                            .await?;
                        let new_14 = Val::Bool(false);
                        world
                            .set(&live.get(), "pending_retry_dirty", new_14)
                            .await?;
                        let new_15 = Val::Bool(false);
                        world
                            .set(&live.get(), "pending_retry_pending", new_15)
                            .await?;
                        let new_16 = Val::Bool(false);
                        world
                            .set(&live.get(), "pending_retry_local_info", new_16)
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_11, done_12).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_9? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority._schedule_pending_retry.<locals>.retry`
fn session_authority_schedule_pending_retry_retry(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let live = locals.shared("live");
        let logging = locals.shared("logging");
        let loop_ = locals.shared("loop");
        let ref_ = locals.shared("ref");
        let this = locals.shared("self");
        let mut task = Val::None;
        let scope_1 = world.get(&live.get(), "event_stream.lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let new_3 = Val::None;
world.set(&live.get(), "pending_retry_timer", new_3).await?;
let new_4 = Val::Bool(false);
world.set(&live.get(), "pending_retry_scheduled", new_4).await?;
let new_5 = Val::Bool(false);
world.set(&live.get(), "pending_retry_dirty", new_5).await?;
if world.is_true(&call(world, "builtins:getattr", Args::new([this.get(), text("_stopping"), Val::Bool(false)])).await?).await? || (!is_same(&world.call(&world.get(&this.get(), "sessions").await?, "get", Args::new([world.get(&ref_.get(), "session_id").await?])).await?, &live.get())) {
let new_6 = Val::Bool(false);
world.set(&live.get(), "pending_retry_pending", new_6).await?;
let new_7 = Val::Bool(false);
world.set(&live.get(), "pending_retry_local_info", new_7).await?;
return Ok(Flow::Return(Val::None));
}
let run_pending = Shared::of(world.get(&live.get(), "pending_retry_pending").await?);
let run_local = Shared::of(world.get(&live.get(), "pending_retry_local_info").await?);
let new_8 = Val::Bool(false);
world.set(&live.get(), "pending_retry_pending", new_8).await?;
let new_9 = Val::Bool(false);
world.set(&live.get(), "pending_retry_local_info", new_9).await?;
let run_tracked = world.closure("gateway.session_authority:SessionAuthority._schedule_pending_retry.<locals>.retry.<locals>._run_tracked", &["async"], session_authority_schedule_pending_retry_retry_run_tracked, vec![], &[("live", &live), ("loop", &loop_), ("ref", &ref_), ("run_local", &run_local), ("run_pending", &run_pending), ("self", &this)]);
task = call(world, "asyncio:create_task", Args::new([world.call(&run_tracked, "__call__", Args::default()).await?])).await?;
let new_10 = task.clone();
world.set(&live.get(), "pending_retry_task", new_10).await?;
world.call(&world.get(&this.get(), "_pending_retry_tasks").await?, "add", Args::new([task.clone()])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let done = world.closure("gateway.session_authority:SessionAuthority._schedule_pending_retry.<locals>.retry.<locals>._done", &[], session_authority_schedule_pending_retry_retry_done, vec![Param { name: "done_task", kind: "", default: None }], &[("live", &live), ("logging", &logging), ("ref", &ref_), ("self", &this)]);
        world
            .call(&task, "add_done_callback", Args::new([done.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority._schedule_pending_retry.<locals>.retry.<locals>._run_tracked`
fn session_authority_schedule_pending_retry_retry_run_tracked(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let live = locals.shared("live");
        let loop_ = locals.shared("loop");
        let ref_ = locals.shared("ref");
        let run_local = locals.shared("run_local");
        let run_pending = locals.shared("run_pending");
        let this = locals.shared("self");
        let track_owner_thread = world
            .look_up("gateway.session_runtime_workers:track_owner_thread")
            .await?;
        let untrack_owner_thread = world
            .look_up("gateway.session_runtime_workers:untrack_owner_thread")
            .await?;
        let done = Shared::of(
            world
                .call(&loop_.get(), "create_future", Args::default())
                .await?,
        );
        let worker = world.closure("gateway.session_authority:SessionAuthority._schedule_pending_retry.<locals>.retry.<locals>._run_tracked.<locals>._worker", &[], session_authority_schedule_pending_retry_retry_run_tracked_worker, vec![], &[("done", &done), ("live", &live), ("loop", &loop_), ("ref", &ref_), ("run_local", &run_local), ("run_pending", &run_pending), ("self", &this)]);
        let contextvars = world.look_up("contextvars").await?;
        let ctx = world
            .call(&contextvars, "copy_context", Args::default())
            .await?;
        let worker_2 = call(
            world,
            "threading:Thread",
            Args::default()
                .with("target", world.get(&ctx, "run").await?)
                .with("args", Val::tuple([worker.clone()]))
                .with("name", {
                    let mut shown_1 = String::new();
                    shown_1.push_str("pending-retry-");
                    shown_1 += &shown(
                        world,
                        &item(
                            world,
                            &world.get(&ref_.get(), "session_id").await?,
                            &slice(world, Val::None, Val::Int(12), Val::None).await?,
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_1)
                })
                .with("daemon", Val::Bool(true)),
        )
        .await?;
        world
            .call(
                &track_owner_thread,
                "__call__",
                Args::new([this.get(), worker_2.clone()]),
            )
            .await?;
        let mut done_2 = block(async {
            world.call(&worker_2, "start", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:BaseException")?).await? {
                done_2 = block(async {
                    world
                        .call(
                            &untrack_owner_thread,
                            "__call__",
                            Args::new([this.get(), worker_2.clone()]),
                        )
                        .await?;
                    return Err(error_3.clone());
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world.wait(done.get()).await?;
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority._schedule_pending_retry.<locals>.retry.<locals>._run_tracked.<locals>._worker`
fn session_authority_schedule_pending_retry_retry_run_tracked_worker(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let done = locals.shared("done");
        let live = locals.shared("live");
        let loop_ = locals.shared("loop");
        let ref_ = locals.shared("ref");
        let run_local = locals.shared("run_local");
        let run_pending = locals.shared("run_pending");
        let this = locals.shared("self");
        let mut done_1 = block(async {
            if world.is_true(&run_pending.get()).await? {
                world
                    .call(&this.get(), "_publish_pending", Args::new([ref_.get()]))
                    .await?;
            }
            if world.is_true(&run_local.get()).await? {
                let publish_local_session_info = world
                    .look_up("gateway.session_local:publish_local_session_info")
                    .await?;
                world
                    .call(
                        &publish_local_session_info,
                        "__call__",
                        Args::new([this.get(), ref_.get()]).with("live", live.get()),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:BaseException")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
if !(world.is_true(&world.call(&loop_.get(), "is_closed", Args::default()).await?).await?) {
world.call(&loop_.get(), "call_soon_threadsafe", Args::new([world.closure("gateway.session_authority:SessionAuthority._schedule_pending_retry.<locals>.retry.<locals>._run_tracked.<locals>._worker.<locals>.<lambda>", &[], session_authority_schedule_pending_retry_retry_run_tracked_worker_lambda, vec![Param { name: "e", kind: "", default: Some(exc.clone()) }], &[("done", &done)])])).await?;
}
Ok(Flow::Next)
}).await;
            }
        } else if matches!(done_1, Ok(Flow::Next)) {
            done_1 = block(async {
if !(world.is_true(&world.call(&loop_.get(), "is_closed", Args::default()).await?).await?) {
world.call(&loop_.get(), "call_soon_threadsafe", Args::new([world.closure("gateway.session_authority:SessionAuthority._schedule_pending_retry.<locals>.retry.<locals>._run_tracked.<locals>._worker.<locals>.<lambda>", &[], session_authority_schedule_pending_retry_retry_run_tracked_worker_lambda_2, vec![], &[("done", &done)])])).await?;
}
Ok(Flow::Next)
}).await;
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority._schedule_pending_retry.<locals>.retry.<locals>._run_tracked.<locals>._worker.<locals>.<lambda>`
fn session_authority_schedule_pending_retry_retry_run_tracked_worker_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let e = locals.take("e");
        let done = locals.shared("done");
        Ok({
            let first_1 = Val::Bool(
                !(world
                    .is_true(&world.call(&done.get(), "done", Args::default()).await?)
                    .await?),
            );
            if world.is_true(&first_1).await? {
                world
                    .call(&done.get(), "set_exception", Args::new([e.clone()]))
                    .await?
            } else {
                first_1
            }
        })
    })
}

/// `gateway.session_authority:SessionAuthority._schedule_pending_retry.<locals>.retry.<locals>._run_tracked.<locals>._worker.<locals>.<lambda>`
fn session_authority_schedule_pending_retry_retry_run_tracked_worker_lambda_2(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let done = locals.shared("done");
        Ok({
            let first_1 = Val::Bool(
                !(world
                    .is_true(&world.call(&done.get(), "done", Args::default()).await?)
                    .await?),
            );
            if world.is_true(&first_1).await? {
                world
                    .call(&done.get(), "set_result", Args::new([Val::None]))
                    .await?
            } else {
                first_1
            }
        })
    })
}

/// `gateway.session_authority:SessionAuthority._schedule_pending_retry.<locals>.retry.<locals>._done`
fn session_authority_schedule_pending_retry_retry_done(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let done_task = locals.take("done_task");
        let live = locals.shared("live");
        let logging = locals.shared("logging");
        let ref_ = locals.shared("ref");
        let this = locals.shared("self");
        world
            .call(
                &world.get(&this.get(), "_pending_retry_tasks").await?,
                "discard",
                Args::new([done_task.clone()]),
            )
            .await?;
        let mut rerun_local = Val::Bool(false);
        let mut rerun_pending = Val::Bool(false);
        let scope_1 = world.get(&live.get(), "event_stream.lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if is_same(
                &world.get(&live.get(), "pending_retry_task").await?,
                &done_task,
            ) {
                let new_3 = Val::None;
                world.set(&live.get(), "pending_retry_task", new_3).await?;
            }
            if !(world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([this.get(), text("_stopping"), Val::Bool(false)]),
                    )
                    .await?,
                )
                .await?)
                && world
                    .is_true(&world.get(&live.get(), "pending_retry_dirty").await?)
                    .await?
                && (is_same(
                    &world
                        .call(
                            &world.get(&this.get(), "sessions").await?,
                            "get",
                            Args::new([world.get(&ref_.get(), "session_id").await?]),
                        )
                        .await?,
                    &live.get(),
                ))
            {
                let new_4 = Val::Bool(false);
                world.set(&live.get(), "pending_retry_dirty", new_4).await?;
                rerun_local = world.get(&live.get(), "pending_retry_local_info").await?;
                rerun_pending = world.get(&live.get(), "pending_retry_pending").await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_true(&world.call(&done_task, "cancelled", Args::default()).await?)
            .await?)
            && (!world
                .call(&done_task, "exception", Args::default())
                .await?
                .is_none())
        {
            world
                .call(
                    &world
                        .call(
                            &logging.get(),
                            "getLogger",
                            Args::new([text("gateway.session_authority")]),
                        )
                        .await?,
                    "warning",
                    Args::new([
                        text("Pending snapshot retry failed for %s: %r"),
                        world.get(&ref_.get(), "session_id").await?,
                        world.call(&done_task, "exception", Args::default()).await?,
                    ]),
                )
                .await?;
        }
        if world.is_true(&rerun_pending).await? {
            world
                .call(
                    &this.get(),
                    "_schedule_pending_retry",
                    Args::new([live.get(), ref_.get()]),
                )
                .await?;
        } else if world.is_true(&rerun_local).await? {
            world
                .call(
                    &this.get(),
                    "_schedule_pending_retry",
                    Args::new([live.get(), ref_.get()]).with("include_local_info", Val::Bool(true)),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority._schedule_pending_retry.<locals>._arm_timer`
fn session_authority_schedule_pending_retry_arm_timer(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let live = locals.shared("live");
        let loop_ = locals.shared("loop");
        let ref_ = locals.shared("ref");
        let retry = locals.shared("retry");
        let this = locals.shared("self");
        let scope_1 = world.get(&live.get(), "event_stream.lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([this.get(), text("_stopping"), Val::Bool(false)]),
                    )
                    .await?,
                )
                .await?
                || (!is_same(
                    &world
                        .call(
                            &world.get(&this.get(), "sessions").await?,
                            "get",
                            Args::new([world.get(&ref_.get(), "session_id").await?]),
                        )
                        .await?,
                    &live.get(),
                ))
            {
                let new_3 = Val::Bool(false);
                world
                    .set(&live.get(), "pending_retry_scheduled", new_3)
                    .await?;
                let new_4 = Val::Bool(false);
                world.set(&live.get(), "pending_retry_dirty", new_4).await?;
                let new_5 = Val::Bool(false);
                world
                    .set(&live.get(), "pending_retry_pending", new_5)
                    .await?;
                let new_6 = Val::Bool(false);
                world
                    .set(&live.get(), "pending_retry_local_info", new_6)
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            let new_7 = world
                .call(
                    &loop_.get(),
                    "call_later",
                    Args::new([Val::Float(0.05), retry.get()]),
                )
                .await?;
            world.set(&live.get(), "pending_retry_timer", new_7).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority._schedule`
fn session_authority_schedule(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let ref_ = locals.take("ref");
        let restore_retired = world
            .look_up("gateway.session_retirement:restore_retired")
            .await?;
        world
            .call(
                &restore_retired,
                "__call__",
                Args::new([this.get(), world.get(&ref_, "session_id").await?]),
            )
            .await?;
        let live = item(
            world,
            &world.get(&this.get(), "sessions").await?,
            &world.get(&ref_, "session_id").await?,
        )
        .await?;
        world.set(&live, "rescan", Val::Bool(true)).await?;
        if contains(
            world,
            &world.get(&this.get(), "detached_resume_slots").await?,
            &world.get(&ref_, "session_id").await?,
        )
        .await?
        {
            let start_detached_resumes = world
                .look_up("gateway.run_runtime:_start_detached_resumes")
                .await?;
            world
                .call(
                    &start_detached_resumes,
                    "__call__",
                    Args::new([world.get(&this.get(), "runner").await?, this.get()]),
                )
                .await?;
            return Ok(Val::None);
        }
        if !call(
            world,
            "builtins:getattr",
            Args::new([live.clone(), text("background_wait"), Val::None]),
        )
        .await?
        .is_none()
        {
            let wake_background_wait = world
                .look_up("gateway.run_plugin_injection:wake_background_wait")
                .await?;
            world
                .call(
                    &wake_background_wait,
                    "__call__",
                    Args::new([this.get(), ref_.clone()]),
                )
                .await?;
        }
        if (world.get(&live, "task").await?.is_none())
            || world
                .is_true(
                    &world
                        .call(&world.get(&live, "task").await?, "done", Args::default())
                        .await?,
                )
                .await?
        {
            world
                .set(
                    &live,
                    "task",
                    call(
                        world,
                        "asyncio:create_task",
                        Args::new([world
                            .call(&this.get(), "_drain", Args::new([ref_.clone()]))
                            .await?]),
                    )
                    .await?,
                )
                .await?;
            world
                .call(
                    &world.get(&live, "task").await?,
                    "add_done_callback",
                    Args::new([world
                        .look_up("gateway.session_authority:_log_drain_failure")
                        .await?]),
                )
                .await?;
            let persist_work_count = Shared::of(
                world
                    .look_up("gateway.session_runtime_workers:persist_work_count")
                    .await?,
            );
            world
                .call(
                    &world.get(&live, "task").await?,
                    "add_done_callback",
                    Args::new([world.closure(
                        "gateway.session_authority:SessionAuthority._schedule.<locals>.<lambda>",
                        &[],
                        session_authority_schedule_lambda,
                        vec![Param {
                            name: "task",
                            kind: "",
                            default: None,
                        }],
                        &[("persist_work_count", &persist_work_count), ("self", &this)],
                    )]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority._schedule.<locals>.<lambda>`
fn session_authority_schedule_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let persist_work_count = locals.shared("persist_work_count");
        let this = locals.shared("self");
        Ok(world
            .call(
                &persist_work_count.get(),
                "__call__",
                Args::new([this.get(), task.clone()]),
            )
            .await?)
    })
}

/// `gateway.session_authority:SessionAuthority.check_relay_arrival`
fn session_authority_check_relay_arrival(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let route = locals.take("route");
        let arrival = locals.take("arrival");
        if ordered(
            world,
            &item(
                world,
                &world
                    .call(
                        &world.get(&this, "_route_epochs").await?,
                        "get",
                        Args::new([route.clone(), Val::tuple([Val::Int(0), Val::Int(0)])]),
                    )
                    .await?,
                &Val::Int(1),
            )
            .await?,
            &arrival,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_authority:AuthorityRefusal",
                    Args::new([text("stale_generation")])
                        .with("field", text("route"))
                        .with(
                            "detail",
                            text("a /stop or /new of this chat came after this message"),
                        ),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority.fence_route`
fn session_authority_fence_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let route = locals.take("route");
        let arrival = locals.take("arrival");
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &world.get(&this, "_route_epochs").await?,
                    "get",
                    Args::new([route.clone(), Val::tuple([Val::Int(0), Val::Int(0)])]),
                )
                .await?,
        )
        .await?;
        let epoch = part_1;
        let cutoff = part_2;
        let stop = if arrival.is_none() {
            call(
                world,
                "builtins:next",
                Args::new([world
                    .look_up("gateway.session_authority:route_order")
                    .await?]),
            )
            .await?
        } else {
            arrival.clone()
        };
        let new_3 = Val::tuple([
            op(world, Op::Add, &epoch, &Val::Int(1)).await?,
            call(
                world,
                "builtins:max",
                Args::new([cutoff.clone(), stop.clone()]),
            )
            .await?,
        ]);
        put_item(
            world,
            &world.get(&this, "_route_epochs").await?,
            &route,
            new_3,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority._admit_native`
fn session_authority_admit_native(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let event = locals.shared("event");
        let fence = locals.take("fence");
        let after_prepare = locals.take("after_prepare");
        let json = world.look_up("json").await?;
        let prepare_native = world
            .look_up("gateway.session_envelope:prepare_native")
            .await?;
        let restore_native_source = world
            .look_up("gateway.session_envelope:restore_native_source")
            .await?;
        world
            .call(&this.get(), "_require_admission_open", Args::default())
            .await?;
        let payload = world
            .wait(
                world
                    .call(
                        &prepare_native,
                        "__call__",
                        Args::new([world.get(&this.get(), "runner").await?, event.get()]),
                    )
                    .await?,
            )
            .await?;
        if !after_prepare.is_none() {
            world
                .call(
                    &after_prepare,
                    "__call__",
                    Args::new([world.get(&this.get(), "runner").await?, event.get()]),
                )
                .await?;
        }
        let mut fingerprint = Val::None;
        if world
            .is_true(&{
                fingerprint = call(
                    world,
                    "builtins:getattr",
                    Args::new([event.get(), text("_ingress_sha256"), Val::None]),
                )
                .await?;
                fingerprint.clone()
            })
            .await?
        {
            let new_1 = fingerprint.clone();
            put_item(
                world,
                &item(world, &payload, &text("native_text_v1")).await?,
                &text("ingress_sha256"),
                new_1,
            )
            .await?;
        }
        let stamp_moa_turn = world
            .look_up("gateway.session_moa_turn:stamp_moa_turn")
            .await?;
        world
            .call(
                &stamp_moa_turn,
                "__call__",
                Args::new([
                    event.get(),
                    item(world, &payload, &text("native_text_v1")).await?,
                ]),
            )
            .await?;
        world
            .call(&this.get(), "_require_admission_open", Args::default())
            .await?;
        let source = world
            .call(
                &restore_native_source,
                "__call__",
                Args::new([payload.clone()]),
            )
            .await?;
        let ref_ = Shared::of(
            world
                .call(
                    &this.get(),
                    "_publish_route",
                    Args::new([source.clone()])
                        .all(
                            &world
                                .wait(
                                    call(
                                        world,
                                        "gateway.session_authority:tracked_write",
                                        Args::new([
                                            this.get(),
                                            call(
                                                world,
                                                "gateway.session_authority:partial",
                                                Args::new([
                                                    world
                                                        .get(&this.get(), "_reserve_route")
                                                        .await?,
                                                    source.clone(),
                                                ]),
                                            )
                                            .await?,
                                        ]),
                                    )
                                    .await?,
                                )
                                .await?,
                            world,
                        )
                        .await?,
                )
                .await?,
        );
        let identity = world
            .call(
                &json,
                "dumps",
                Args::new([list(vec![
                    world.get(&source, "profile").await?,
                    world.get(&source, "platform.value").await?,
                    world.get(&source, "chat_id").await?,
                    world.get(&source, "thread_id").await?,
                    world.get(&source, "user_id").await?,
                ])])
                .with("separators", Val::tuple([text(","), text(":")])),
            )
            .await?;
        let mut request_id = call(
            world,
            "builtins:str",
            Args::new([{
                let first_2 = item(
                    world,
                    &item(
                        world,
                        &item(world, &payload, &text("native_text_v1")).await?,
                        &text("event"),
                    )
                    .await?,
                    &text("message_id"),
                )
                .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    world
                        .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                        .await?
                }
            }]),
        )
        .await?;
        let mut revision = Val::None;
        if world
            .is_true(&{
                revision = world
                    .call(
                        &item(
                            world,
                            &item(world, &payload, &text("native_text_v1")).await?,
                            &text("event"),
                        )
                        .await?,
                        "get",
                        Args::new([text("edit_revision")]),
                    )
                    .await?;
                revision.clone()
            })
            .await?
        {
            request_id = change(
                world,
                Op::Add,
                &request_id,
                &op(world, Op::Add, &text(":edit:"), &revision).await?,
            )
            .await?;
        }
        let committed = Shared::of(list(vec![ref_.get()]));
        let session_retry_admission = world.look_up("gateway.session_retry_admission").await?;
        let rewrite = Shared::of(
            world
                .call(
                    &session_retry_admission,
                    "take",
                    Args::new([
                        event.get(),
                        call(
                            world,
                            "gateway.session_authority:authority_persistence",
                            Args::new([this.get()]),
                        )
                        .await?,
                    ]),
                )
                .await?,
        );
        let admitted = world.closure(
            "gateway.session_authority:SessionAuthority._admit_native.<locals>.admitted",
            &[],
            session_authority_admit_native_admitted,
            vec![Param {
                name: "row",
                kind: "",
                default: None,
            }],
            &[
                ("committed", &committed),
                ("event", &event),
                ("ref", &ref_),
                ("rewrite", &rewrite),
                ("self", &this),
            ],
        );
        let lease_scope = world
            .look_up("gateway.session_ingress_media:_lease_scope")
            .await?;
        let mut scope = Val::None;
        if !{
            scope = world.call(&lease_scope, "get", Args::default()).await?;
            scope.clone()
        }
        .is_none()
        {
            world.set(&scope, "write_started", Val::Bool(true)).await?;
        }
        world
            .call(
                &world
                    .look_up("gateway.session_authority:native_write_started")
                    .await?,
                "set",
                Args::new([Val::Bool(true)]),
            )
            .await?;
        let refused = world.closure(
            "gateway.session_authority:SessionAuthority._admit_native.<locals>.refused",
            &["async"],
            session_authority_admit_native_refused,
            vec![Param {
                name: "exc",
                kind: "",
                default: None,
            }],
            &[("ref", &ref_), ("self", &this)],
        );
        let raw = call(
            world,
            "builtins:getattr",
            Args::new([event.get(), text("raw_message"), Val::None]),
        )
        .await?;
        let opted = call(
            world,
            "builtins:callable",
            Args::new([call(
                world,
                "builtins:getattr",
                Args::new([
                    call(
                        world,
                        "builtins:type",
                        Args::new([world
                            .call(
                                &world.get(&this.get(), "runner").await?,
                                "_adapter_for_source",
                                Args::new([source.clone()]),
                            )
                            .await?]),
                    )
                    .await?,
                    text("claim_admission_turn"),
                    Val::None,
                ]),
            )
            .await?]),
        )
        .await?;
        world.wait(call(world, "gateway.session_authority:tracked_write", Args::new([this.get(), call(world, "gateway.session_authority:partial", Args::new([world.get(&this.get(), "_admit_native_write").await?]).with("principal_id", op(world, Op::Add, &text("messaging:"), &identity).await?).with("session_id", world.get(&ref_.get(), "session_id").await?).with("request_id", request_id.clone()).with("payload", payload.clone()).with("fence", fence.clone()).with("rewrite", rewrite.get()).with("raw", raw.clone()).with("owner_raw", if world.is_true(&opted).await? { raw.clone() } else { Val::None }).with("relay_arrival", call(world, "builtins:getattr", Args::new([event.get(), text("_relay_arrival"), Val::None])).await?)).await?]).with("then", admitted.clone()).with("ordered", Val::Bool(true)).with("after", world.closure("gateway.session_authority:SessionAuthority._admit_native.<locals>.<lambda>", &[], session_authority_admit_native_lambda, vec![Param { name: "_receipt", kind: "", default: None }], &[("committed", &committed), ("self", &this)])).with("refused", refused.clone())).await?).await
    })
}

/// `gateway.session_authority:SessionAuthority._admit_native.<locals>.admitted`
fn session_authority_admit_native_admitted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let committed = locals.shared("committed");
        let event = locals.shared("event");
        let ref_ = locals.shared("ref");
        let rewrite = locals.shared("rewrite");
        let this = locals.shared("self");
        let new_2 = call(
            world,
            "gateway.session_authority:SessionRef",
            Args::new([world.get(&this.get(), "profile_id").await?, {
                let first_1 = world
                    .call(&row, "get", Args::new([text("target_session_id")]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    world.get(&ref_.get(), "session_id").await?
                }
            }]),
        )
        .await?;
        put_item(world, &committed.get(), &Val::Int(0), new_2).await?;
        if !rewrite.get().is_none()
            && world
                .is_true(&world.get(&rewrite.get(), "applied").await?)
                .await?
        {
            world
                .call(&rewrite.get(), "on_commit", Args::default())
                .await?;
        }
        world
            .call(
                &this.get(),
                "_admitted",
                Args::new([
                    item(world, &committed.get(), &Val::Int(0)).await?,
                    event.get(),
                    row.clone(),
                ]),
            )
            .await
    })
}

/// `gateway.session_authority:SessionAuthority._admit_native.<locals>.refused`
fn session_authority_admit_native_refused(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let ref_ = locals.shared("ref");
        let this = locals.shared("self");
        if equal(
            world,
            &call(
                world,
                "builtins:getattr",
                Args::new([exc.clone(), text("reason"), Val::None]),
            )
            .await?,
            &text("queue_full"),
        )
        .await?
        {
            let sid = if contains(
                world,
                &world.get(&this.get(), "rotated_owners").await?,
                &world.get(&ref_.get(), "session_id").await?,
            )
            .await?
            {
                world
                    .wait(
                        world
                            .call(
                                &world
                                    .get(
                                        &call(
                                            world,
                                            "gateway.session_authority:authority_persistence",
                                            Args::new([this.get()]),
                                        )
                                        .await?,
                                        "aio",
                                    )
                                    .await?,
                                "call",
                                Args::new([
                                    world.get(&this.get(), "_current_owner").await?,
                                    world.get(&ref_.get(), "session_id").await?,
                                ]),
                            )
                            .await?,
                    )
                    .await?
            } else {
                world.get(&ref_.get(), "session_id").await?
            };
            world
                .call(
                    &this.get(),
                    "_wake_full_fifo",
                    Args::new([call(
                        world,
                        "gateway.session_authority:SessionRef",
                        Args::new([world.get(&this.get(), "profile_id").await?, sid.clone()]),
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority._admit_native.<locals>.<lambda>`
fn session_authority_admit_native_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let committed = locals.shared("committed");
        let this = locals.shared("self");
        Ok(world
            .call(
                &this.get(),
                "_schedule_admitted",
                Args::new([item(world, &committed.get(), &Val::Int(0)).await?]),
            )
            .await?)
    })
}

/// `gateway.session_authority:SessionAuthority._admit_native_write`
fn session_authority_admit_native_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let principal_id = locals.take("principal_id");
        let mut session_id = locals.take("session_id");
        let request_id = locals.take("request_id");
        let mut payload = locals.take("payload");
        let fence = locals.take("fence");
        let rewrite = locals.take("rewrite");
        let raw = locals.take("raw");
        let owner_raw = locals.take("owner_raw");
        let relay_arrival = locals.take("relay_arrival");
        let drop_capture_lease = world
            .look_up("gateway.session_ingress_media:drop_capture_lease")
            .await?;
        let reconcile_native_retry = world
            .look_up("gateway.session_ingress_media:reconcile_native_retry")
            .await?;
        let release_unheld_media = world
            .look_up("gateway.session_ingress_media:release_unheld_media")
            .await?;
        let fresh = world
            .call(
                &world
                    .call(
                        &payload,
                        "get",
                        Args::new([text("native_text_v1"), NewDict::default().done()]),
                    )
                    .await?,
                "get",
                Args::new([text("media"), list(vec![])]),
            )
            .await?;
        session_id = world
            .call(&this, "_current_owner", Args::new([session_id.clone()]))
            .await?;
        let store = call(
            world,
            "gateway.session_authority:authority_persistence",
            Args::new([this.clone()]),
        )
        .await?;
        let publishing = Val::Bool(!owner_raw.is_none() || !relay_arrival.is_none());
        if world.is_true(&publishing).await? {
            let scope_1 = world.get(&this, "_raw_lock").await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                let own_3 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_3, "_raw_publishing").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_3, "_raw_publishing", new).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let mut done_4 = block(async {
            payload = world
                .call(
                    &reconcile_native_retry,
                    "__call__",
                    Args::new([store.clone()])
                        .with("principal_id", principal_id.clone())
                        .with("session_id", session_id.clone())
                        .with("request_id", request_id.clone())
                        .with("payload", payload.clone())
                        .with("raw", raw.clone()),
                )
                .await?;
            let [part_5, part_6] = unpack(
                world,
                &world
                    .call(
                        &world.get(&store, "admissions").await?,
                        "admit",
                        Args::default()
                            .with("epoch", world.get(&this, "epoch").await?)
                            .with("principal_id", principal_id.clone())
                            .with("session_id", session_id.clone())
                            .with("request_id", request_id.clone())
                            .with("payload", payload.clone())
                            .with(
                                "gate",
                                world
                                    .call(&this, "gate_refusal", Args::new([fence.clone()]))
                                    .await?,
                            )
                            .with(
                                "rewrite",
                                if !rewrite.is_none() {
                                    world.get(&rewrite, "rewrite").await?
                                } else {
                                    Val::None
                                },
                            ),
                    )
                    .await?,
            )
            .await?;
            let row = part_5;
            let created = part_6;
            if !rewrite.is_none() {
                world.set(&rewrite, "applied", created.clone()).await?;
            }
            if world.is_true(&created).await? && world.is_true(&publishing).await? {
                let scope_7 = world.get(&this, "_raw_lock").await?;
                enter(world, &scope_7).await?;
                let done_8 = block(async {
                    if !contains(
                        world,
                        &world.get(&this, "_raw_taken").await?,
                        &world.get(&row, "admission_id").await?,
                    )
                    .await?
                    {
                        if !owner_raw.is_none() {
                            let new_9 = owner_raw.clone();
                            put_item(
                                world,
                                &world.get(&this, "admission_raw").await?,
                                &world.get(&row, "admission_id").await?,
                                new_9,
                            )
                            .await?;
                        }
                        if !relay_arrival.is_none() {
                            let new_10 = relay_arrival.clone();
                            put_item(
                                world,
                                &world.get(&this, "_queued_relay_arrivals").await?,
                                &world.get(&row, "admission_id").await?,
                                new_10,
                            )
                            .await?;
                        }
                    }
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_7, done_8).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            }
            return Ok(Flow::Return(
                call(
                    world,
                    "gateway.session_authority:admission_row",
                    Args::new([row.clone()]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_11) = &done_4 {
            let error_11 = error_11.clone();
            if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                done_4 = block(async {
                    world
                        .call(&drop_capture_lease, "__call__", Args::default())
                        .await?;
                    world
                        .call(
                            &release_unheld_media,
                            "__call__",
                            Args::new([store.clone(), fresh.clone()])
                                .with("retain_history", Val::Bool(false)),
                        )
                        .await?;
                    return Err(error_11.clone());
                })
                .await;
            }
        }
        let end_12 = block(async {
            if world.is_true(&publishing).await? {
                let scope_13 = world.get(&this, "_raw_lock").await?;
                enter(world, &scope_13).await?;
                let done_14 = block(async {
                    let own_15 = this.clone();
                    let new = change(
                        world,
                        Op::Sub,
                        &world.get(&own_15, "_raw_publishing").await?,
                        &Val::Int(1),
                    )
                    .await?;
                    world.set(&own_15, "_raw_publishing", new).await?;
                    if !(world
                        .is_true(&world.get(&this, "_raw_publishing").await?)
                        .await?)
                    {
                        world
                            .call(
                                &world.get(&this, "_raw_taken").await?,
                                "clear",
                                Args::default(),
                            )
                            .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_13, done_14).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_12 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority.queued_after_relay_command`
fn session_authority_queued_after_relay_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let admission_id = locals.take("admission_id");
        let arrival = locals.take("arrival");
        let scope_1 = world.get(&this, "_raw_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(Val::Bool(
                ordered(
                    world,
                    &world
                        .call(
                            &world.get(&this, "_queued_relay_arrivals").await?,
                            "get",
                            Args::new([admission_id.clone(), Val::Int(0)]),
                        )
                        .await?,
                    &arrival,
                    std::cmp::Ordering::is_gt,
                )
                .await?,
            )));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority.take_admission_raw`
fn session_authority_take_admission_raw(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let admission_id = locals.take("admission_id");
        let scope_1 = world.get(&this, "_raw_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world.get(&this, "_queued_relay_arrivals").await?,
                    "pop",
                    Args::new([admission_id.clone(), Val::None]),
                )
                .await?;
            let raw = world
                .call(
                    &world.get(&this, "admission_raw").await?,
                    "pop",
                    Args::new([admission_id.clone(), Val::None]),
                )
                .await?;
            if raw.is_none()
                && world
                    .is_true(&world.get(&this, "_raw_publishing").await?)
                    .await?
            {
                world
                    .call(
                        &world.get(&this, "_raw_taken").await?,
                        "add",
                        Args::new([admission_id.clone()]),
                    )
                    .await?;
            }
            return Ok(Flow::Return(raw.clone()));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority._admitted`
fn session_authority_admitted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ref_ = locals.take("ref");
        let event = locals.take("event");
        let row = locals.take("row");
        if !event.is_none() {
            world
                .set(&event, "_gateway_accepted", Val::Bool(true))
                .await?;
            let mut committed = Val::None;
            if (equal(
                world,
                &item(world, &row, &text("status")).await?,
                &text("queued"),
            )
            .await?)
                && (!{
                    committed = call(
                        world,
                        "builtins:getattr",
                        Args::new([event.clone(), text("_on_commit"), Val::None]),
                    )
                    .await?;
                    committed.clone()
                }
                .is_none())
            {
                world.call(&committed, "__call__", Args::default()).await?;
            }
            call(
                world,
                "gateway.session_authority:mark_producer_admission",
                Args::new([this.clone(), event.clone(), row.clone()]),
            )
            .await?;
        }
        world
            .call(&this, "_publish_pending", Args::new([ref_.clone()]))
            .await?;
        world
            .call(&this, "_receipt", Args::new([row.clone()]))
            .await
    })
}

/// `gateway.session_authority:SessionAuthority.submit`
fn session_authority_submit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let actor = locals.take("actor");
        let request = locals.take("request");
        let queue_while_restarting = locals.take("queue_while_restarting");
        let kanban_card = locals.take("_kanban_card");
        let replaces = locals.take("replaces");
        let supersedes = locals.take("supersedes");
        let api_target = locals.take("api_target");
        let hosted = locals.take("hosted");
        let resumes_hold = locals.take("resumes_hold");
        let received = call(
            world,
            "gateway.session_authority:TurnTrace",
            Args::default().with("session_id", world.get(&request, "ref.session_id").await?),
        )
        .await?;
        world
            .call(
                &this,
                "authorize",
                Args::new([
                    actor.clone(),
                    world.get(&request, "ref").await?,
                    text("session:submit"),
                ]),
            )
            .await?;
        if world
            .is_true(&world.get(&request, "interrupt_admission_id").await?)
            .await?
        {
            world
                .call(
                    &this,
                    "authorize",
                    Args::new([
                        actor.clone(),
                        world.get(&request, "ref").await?,
                        text("session:control"),
                    ]),
                )
                .await?;
        }
        let mut transport = Val::None;
        if !{
            transport = world
                .call(
                    &world.get(&this, "events").await?,
                    "get",
                    Args::new([world.get(&actor, "transport_id").await?]),
                )
                .await?;
            transport.clone()
        }
        .is_none()
        {
            call(
                world,
                "gateway.session_authority:note_device_connection",
                Args::new([
                    this.clone(),
                    world.get(&request, "ref.session_id").await?,
                    transport.clone(),
                ]),
            )
            .await?;
        }
        let scope_1 = world
            .get(
                &item(
                    world,
                    &world.get(&this, "sessions").await?,
                    &world.get(&request, "ref.session_id").await?,
                )
                .await?,
                "mutation_lock",
            )
            .await?;
        enter_async(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &this,
                    "authorize",
                    Args::new([
                        actor.clone(),
                        world.get(&request, "ref").await?,
                        text("session:submit"),
                    ]),
                )
                .await?;
            let capture_lease = world
                .look_up("gateway.session_ingress_media:capture_lease")
                .await?;
            let scope_3 = world
                .call(&capture_lease, "__call__", Args::default())
                .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                return Ok(Flow::Return(
                    world
                        .wait(
                            world
                                .call(
                                    &this,
                                    "_submit",
                                    Args::new([actor.clone(), request.clone()])
                                        .with(
                                            "queue_only",
                                            Val::Bool(matches!(
                                                queue_while_restarting.clone(),
                                                Val::Bool(true)
                                            )),
                                        )
                                        .with("_kanban_card", kanban_card.clone())
                                        .with("replaces", replaces.clone())
                                        .with("supersedes", supersedes.clone())
                                        .with("api_target", api_target.clone())
                                        .with("hosted", hosted.clone())
                                        .with("resumes_hold", resumes_hold.clone())
                                        .with("_trace", received.clone()),
                                )
                                .await?,
                        )
                        .await?,
                ));
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave_async(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority._submit`
fn session_authority_submit_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let actor = locals.shared("actor");
        let request = locals.shared("request");
        let queue_only = locals.shared("queue_only");
        let kanban_card = locals.take("_kanban_card");
        let replaces = locals.shared("replaces");
        let supersedes = locals.shared("supersedes");
        let api_target = locals.shared("api_target");
        let hosted = locals.shared("hosted");
        let resumes_hold = locals.shared("resumes_hold");
        let trace = locals.shared("_trace");
        world
            .call(
                &this.get(),
                "_require_admission_open",
                Args::default().with("queue_only", queue_only.get()),
            )
            .await?;
        if (!equal(
            world,
            &world.get(&request.get(), "intent").await?,
            &text("queue"),
        )
        .await?)
            || !('compare: {
                let side_3 = set(world, vec![text("text")]).await?;
                let side_1 = call(
                    world,
                    "builtins:set",
                    Args::new([world.get(&request.get(), "payload").await?]),
                )
                .await?;
                if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_2 = set(
                    world,
                    vec![
                        text("text"),
                        text("attachments"),
                        text("finite"),
                        text("unattended"),
                        text("hermes_launched"),
                        text("surface"),
                        text("voice_context"),
                        text("interrupted"),
                        text("voice_turn"),
                        text("voice_aside"),
                        text("display_kind"),
                        text("title_preview"),
                        text("reply_to"),
                        text("turn_author"),
                        text("api_text"),
                        text("goal_resume"),
                        text("model_override"),
                        text("clarify_batch"),
                        text("client"),
                    ],
                )
                .await?;
                if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            })
            || !(world
                .is_instance(
                    &item(
                        world,
                        &world.get(&request.get(), "payload").await?,
                        &text("text"),
                    )
                    .await?,
                    &world.name("builtins:str")?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_authority:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let admit_attachments = world
            .look_up("gateway.session_ingress_media:admit_attachments")
            .await?;
        let admit_finite = world.look_up("gateway.session_finite:admit_finite").await?;
        let admit_surface = world
            .look_up("gateway.session_surface:admit_surface")
            .await?;
        let admit_display = world
            .look_up("gateway.session_display:admit_display")
            .await?;
        let admit_cli_turn = world
            .look_up("gateway.session_cli_turn:admit_cli_turn")
            .await?;
        let finite = world
            .call(
                &admit_finite,
                "__call__",
                Args::new([world.get(&request.get(), "payload").await?]),
            )
            .await?;
        let store = Shared::of(
            call(
                world,
                "gateway.session_authority:authority_persistence",
                Args::new([this.get()]),
            )
            .await?,
        );
        let mut admitted = world.closure(
            "gateway.session_authority:SessionAuthority._submit.<locals>.admitted",
            &[],
            session_authority_submit_admitted,
            vec![],
            &[("actor", &actor), ("request", &request), ("store", &store)],
        );
        let payload = Shared::of({
            let new_4 = NewDict::default();
            new_4.put(
                text("text"),
                item(
                    world,
                    &world.get(&request.get(), "payload").await?,
                    &text("text"),
                )
                .await?,
            );
            new_4.all(&finite, world).await?;
            new_4
                .all(
                    &world
                        .call(
                            &admit_surface,
                            "__call__",
                            Args::new([world.get(&request.get(), "payload").await?]),
                        )
                        .await?,
                    world,
                )
                .await?;
            new_4
                .all(
                    &world
                        .call(
                            &admit_display,
                            "__call__",
                            Args::new([world.get(&request.get(), "payload").await?]),
                        )
                        .await?,
                    world,
                )
                .await?;
            new_4
                .all(
                    &world
                        .call(
                            &admit_cli_turn,
                            "__call__",
                            Args::new([world.get(&request.get(), "payload").await?]),
                        )
                        .await?,
                    world,
                )
                .await?;
            new_4
                .all(
                    &world
                        .call(
                            &admit_attachments,
                            "__call__",
                            Args::new([world
                                .call(
                                    &world.get(&request.get(), "payload").await?,
                                    "get",
                                    Args::new([text("attachments")]),
                                )
                                .await?])
                            .with("admitted", admitted.clone()),
                        )
                        .await?,
                    world,
                )
                .await?;
            new_4.done()
        });
        if !kanban_card.is_none() {
            let new_5 = kanban_card.clone();
            put_item(world, &payload.get(), &text("kanban_card_v1"), new_5).await?;
        }
        let source = world
            .get(
                &item(
                    world,
                    &world.get(&this.get(), "sessions").await?,
                    &world.get(&request.get(), "ref.session_id").await?,
                )
                .await?,
                "source",
            )
            .await?;
        let same_owner = world.look_up("gateway.owner_identity:same_owner").await?;
        if !source.is_none()
            && !(world
                .is_true(
                    &world
                        .call(
                            &same_owner,
                            "__call__",
                            Args::new([
                                world.get(&source, "user_id").await?,
                                world.get(&actor.get(), "subject").await?,
                            ]),
                        )
                        .await?,
                )
                .await?)
        {
            let new_7 = {
                let new_6 = NewDict::default();
                new_6.put(
                    text("profile_id"),
                    world.get(&this.get(), "profile_id").await?,
                );
                new_6.put(
                    text("session_id"),
                    world.get(&request.get(), "ref.session_id").await?,
                );
                new_6.put(
                    text("principal_id"),
                    world.get(&actor.get(), "subject").await?,
                );
                new_6.done()
            };
            put_item(world, &payload.get(), &text("local_operator_v1"), new_7).await?;
        }
        let admit = world.closure(
            "gateway.session_authority:SessionAuthority._submit.<locals>.admit",
            &[],
            session_authority_submit_admit,
            vec![],
            &[
                ("actor", &actor),
                ("api_target", &api_target),
                ("hosted", &hosted),
                ("payload", &payload),
                ("queue_only", &queue_only),
                ("replaces", &replaces),
                ("request", &request),
                ("resumes_hold", &resumes_hold),
                ("self", &this),
                ("store", &store),
                ("supersedes", &supersedes),
            ],
        );
        let stops = Shared::of(Val::None);
        admitted = world.closure(
            "gateway.session_authority:SessionAuthority._submit.<locals>.admitted",
            &["async"],
            session_authority_submit_admitted_2,
            vec![Param {
                name: "result",
                kind: "",
                default: None,
            }],
            &[
                ("_trace", &trace),
                ("actor", &actor),
                ("request", &request),
                ("resumes_hold", &resumes_hold),
                ("self", &this),
                ("stops", &stops),
            ],
        );
        let refused = world.closure(
            "gateway.session_authority:SessionAuthority._submit.<locals>.refused",
            &[],
            session_authority_submit_refused,
            vec![Param {
                name: "exc",
                kind: "",
                default: None,
            }],
            &[("request", &request), ("self", &this)],
        );
        stops.set(
            world
                .get(
                    &item(
                        world,
                        &world.get(&this.get(), "sessions").await?,
                        &world.get(&request.get(), "ref.session_id").await?,
                    )
                    .await?,
                    "hold_stops",
                )
                .await?,
        );
        world
            .wait(
                call(
                    world,
                    "gateway.session_authority:tracked_write",
                    Args::new([this.get(), admit.clone()])
                        .with("then", admitted.clone())
                        .with("ordered", Val::Bool(true))
                        .with(
                            "after",
                            call(
                                world,
                                "gateway.session_authority:partial",
                                Args::new([
                                    world.get(&this.get(), "_schedule_admitted").await?,
                                    world.get(&request.get(), "ref").await?,
                                ]),
                            )
                            .await?,
                        )
                        .with("refused", refused.clone()),
                )
                .await?,
            )
            .await
    })
}

/// `gateway.session_authority:SessionAuthority._submit.<locals>.admitted`
fn session_authority_submit_admitted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let actor = locals.shared("actor");
        let request = locals.shared("request");
        let store = locals.shared("store");
        call(
            world,
            "gateway.session_authority:admission_row",
            Args::new([world
                .call(
                    &world.get(&store.get(), "admissions").await?,
                    "find",
                    Args::default()
                        .with("principal_id", world.get(&actor.get(), "subject").await?)
                        .with(
                            "session_id",
                            world.get(&request.get(), "ref.session_id").await?,
                        )
                        .with("request_id", world.get(&request.get(), "request_id").await?),
                )
                .await?]),
        )
        .await
    })
}

/// `gateway.session_authority:SessionAuthority._submit.<locals>.admit`
fn session_authority_submit_admit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let actor = locals.shared("actor");
        let api_target = locals.shared("api_target");
        let hosted = locals.shared("hosted");
        let payload = locals.shared("payload");
        let queue_only = locals.shared("queue_only");
        let replaces = locals.shared("replaces");
        let request = locals.shared("request");
        let resumes_hold = locals.shared("resumes_hold");
        let this = locals.shared("self");
        let store = locals.shared("store");
        let supersedes = locals.shared("supersedes");
        let decision = call(
            world,
            "gateway.session_authority:AdmissionHold",
            Args::default(),
        )
        .await?;
        let mut done_1 = block(async {
            let [part_2, part_3] = unpack(
                world,
                &world
                    .call(
                        &world.get(&store.get(), "admissions").await?,
                        "admit",
                        Args::default()
                            .with("epoch", world.get(&this.get(), "epoch").await?)
                            .with("principal_id", world.get(&actor.get(), "subject").await?)
                            .with(
                                "session_id",
                                world.get(&request.get(), "ref.session_id").await?,
                            )
                            .with("request_id", world.get(&request.get(), "request_id").await?)
                            .with("payload", payload.get())
                            .with(
                                "intent",
                                if world
                                    .is_true(
                                        &world
                                            .get(&request.get(), "interrupt_admission_id")
                                            .await?,
                                    )
                                    .await?
                                {
                                    text("redirect")
                                } else {
                                    world.get(&request.get(), "intent").await?
                                },
                            )
                            .with(
                                "gate",
                                world
                                    .call(
                                        &this.get(),
                                        "gate_refusal",
                                        Args::default().with("queue_only", queue_only.get()),
                                    )
                                    .await?,
                            )
                            .with("replaces", replaces.get())
                            .with("supersedes", supersedes.get())
                            .with("api_target", api_target.get())
                            .with("hosted", hosted.get())
                            .with(
                                "resumes_hold",
                                call(world, "builtins:bool", Args::new([resumes_hold.get()]))
                                    .await?,
                            )
                            .with("hold_result", decision.clone()),
                    )
                    .await?,
            )
            .await?;
            let row = part_2;
            let created = part_3;
            return Ok(Flow::Return(Val::tuple([
                call(
                    world,
                    "gateway.session_authority:admission_row",
                    Args::new([row.clone()]),
                )
                .await?,
                created.clone(),
                world.get(&decision, "kept").await?,
            ])));
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &this.get(),
                            "_release_refused_capture",
                            Args::new([request.get(), payload.get()]),
                        )
                        .await?;
                    return Err(error_4.clone());
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority._submit.<locals>.admitted`
fn session_authority_submit_admitted_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let result = locals.take("result");
        let trace = locals.shared("_trace");
        let actor = locals.shared("actor");
        let request = locals.shared("request");
        let resumes_hold = locals.shared("resumes_hold");
        let this = locals.shared("self");
        let stops = locals.shared("stops");
        let [part_1, part_2, part_3] = unpack(world, &result).await?;
        let row = part_1;
        let created = part_2;
        let kept = part_3;
        world
            .call(
                &world
                    .look_up("gateway.session_authority:session_queue_hold")
                    .await?,
                "retire",
                Args::new([
                    this.get(),
                    world.get(&request.get(), "ref").await?,
                    world.get(&request.get(), "request_id").await?,
                ])
                .with("committed", created.clone()),
            )
            .await?;
        if world.is_true(&created).await? && !trace.get().is_none() && !row.is_none() {
            call(
                world,
                "gateway.session_authority:park_turn_trace",
                Args::new([
                    item(world, &row, &text("admission_id")).await?,
                    world
                        .call(&trace.get(), "mark", Args::new([text("admitted")]))
                        .await?,
                ]),
            )
            .await?;
        }
        if world.is_true(&resumes_hold.get()).await? && world.is_true(&created).await? {
            world
                .wait(
                    call(
                        world,
                        "gateway.session_authority:accept_person_input",
                        Args::new([this.get(), actor.get(), request.get()])
                            .with("stops", stops.get())
                            .with("kept", kept.clone()),
                    )
                    .await?,
                )
                .await?;
        }
        world
            .call(
                &this.get(),
                "_admitted",
                Args::new([
                    world.get(&request.get(), "ref").await?,
                    Val::None,
                    row.clone(),
                ]),
            )
            .await
    })
}

/// `gateway.session_authority:SessionAuthority._submit.<locals>.refused`
fn session_authority_submit_refused(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let request = locals.shared("request");
        let this = locals.shared("self");
        world
            .call(
                &world
                    .look_up("gateway.session_authority:session_queue_hold")
                    .await?,
                "retire",
                Args::new([
                    this.get(),
                    world.get(&request.get(), "ref").await?,
                    world.get(&request.get(), "request_id").await?,
                ]),
            )
            .await?;
        world
            .call(
                &this.get(),
                "_wake_full_fifo",
                Args::new([world.get(&request.get(), "ref").await?, exc.clone()]),
            )
            .await
    })
}

/// `gateway.session_authority:SessionAuthority.cancel_or_claimed`
fn session_authority_cancel_or_claimed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let actor = locals.take("actor");
        let ref_ = locals.take("ref");
        let admission_id = locals.take("admission_id");
        let mut done_1 = block(async {
            world
                .wait(
                    world
                        .call(
                            &this,
                            "cancel_queued",
                            Args::new([actor.clone(), ref_.clone(), admission_id.clone()]),
                        )
                        .await?,
                )
                .await?;
            return Ok(Flow::Return(Val::None));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world
                    .look_up("gateway.session_authority:AuthorityRefusal")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    if !equal(
                        world,
                        &world.get(&exc, "reason").await?,
                        &text("stale_generation"),
                    )
                    .await?
                    {
                        return Err(error_2.clone());
                    }
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let row = call(
            world,
            "gateway.session_authority:admission_row",
            Args::new([world
                .wait(
                    world
                        .call(
                            &world
                                .get(
                                    &call(
                                        world,
                                        "gateway.session_authority:authority_persistence",
                                        Args::new([this.clone()]),
                                    )
                                    .await?,
                                    "aio.admissions",
                                )
                                .await?,
                            "get",
                            Args::default().with("admission_id", admission_id.clone()),
                        )
                        .await?,
                )
                .await?]),
        )
        .await?;
        if row.is_none()
            || (!equal(
                world,
                &item(world, &row, &text("status")).await?,
                &text("started"),
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_authority:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        Ok(row.clone())
    })
}

/// `gateway.session_authority:SessionAuthority._settle_cancelled`
fn session_authority_settle_cancelled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ref_ = locals.take("ref");
        let admission_id = locals.take("admission_id");
        let outcome = locals.take("outcome");
        let restore_retired = world
            .look_up("gateway.session_retirement:restore_retired")
            .await?;
        world
            .call(
                &restore_retired,
                "__call__",
                Args::new([this.clone(), world.get(&ref_, "session_id").await?]),
            )
            .await?;
        let live = item(
            world,
            &world.get(&this, "sessions").await?,
            &world.get(&ref_, "session_id").await?,
        )
        .await?;
        world
            .call(&this, "_publish_pending", Args::new([ref_.clone()]))
            .await?;
        let scope_1 = world.get(&live, "event_stream.lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let running = world.get(&live, "event_stream.execution").await?;
            let new_4 = {
                let new_3 = NewDict::default();
                new_3.put(text("authority_epoch"), world.get(&this, "epoch").await?);
                new_3.put(text("admission_id"), admission_id.clone());
                new_3.done()
            };
            world
                .set(&world.get(&live, "event_stream").await?, "execution", new_4)
                .await?;
            let done_5 = block(async {
                world
                    .call(
                        &world.get(&live, "event_stream").await?,
                        "publish",
                        Args::new([world.get(&ref_, "session_id").await?, {
                            let new_6 = NewDict::default();
                            new_6.put(text("text"), text(""));
                            new_6.put(text("content"), text(""));
                            new_6.put(text("admission_id"), admission_id.clone());
                            new_6.put(text("outcome"), outcome.clone());
                            new_6.done()
                        }]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            let end_7 = block(async {
                let new_8 = running.clone();
                world
                    .set(&world.get(&live, "event_stream").await?, "execution", new_8)
                    .await?;
                Ok(Flow::Next)
            })
            .await?;
            match end_7 {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            match done_5? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(
                &world.get(&this, "cancel_obligations").await?,
                "discard",
                Args::new([admission_id.clone()]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "native_waiters").await?,
                "discard",
                Args::new([admission_id.clone()]),
            )
            .await?;
        world
            .call(
                &this,
                "take_admission_raw",
                Args::new([admission_id.clone()]),
            )
            .await?;
        call(
            world,
            "gateway.session_authority:drop_producer_turn",
            Args::new([this.clone(), admission_id.clone()]),
        )
        .await?;
        let waiter = world
            .call(
                &world.get(&this, "waiters").await?,
                "pop",
                Args::new([admission_id.clone(), Val::None]),
            )
            .await?;
        if !waiter.is_none()
            && !(world
                .is_true(&world.call(&waiter, "done", Args::default()).await?)
                .await?)
        {
            world
                .call(&waiter, "set_result", Args::new([Val::None]))
                .await?;
        }
        world
            .call(&this, "_schedule", Args::new([ref_.clone()]))
            .await?;
        call(
            world,
            "gateway.session_authority:busy_row_settled",
            Args::new([admission_id.clone(), outcome.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority.resolve_unknown_as_owner`
fn session_authority_resolve_unknown_as_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ref_ = locals.take("ref");
        let mut admission_id = locals.take("admission_id");
        let generation = locals.take("generation");
        let notice = locals.take("notice");
        let owner_settle = locals.take("owner_settle");
        let on_commit = locals.take("on_commit");
        let unknown_group = world
            .look_up("gateway.session_queue_batch:unknown_group")
            .await?;
        let store = call(
            world,
            "gateway.session_authority:authority_persistence",
            Args::new([this.clone()]),
        )
        .await?;
        let group = world
            .wait(
                world
                    .call(
                        &unknown_group,
                        "__call__",
                        Args::new([
                            store.clone(),
                            ref_.clone(),
                            admission_id.clone(),
                            generation.clone(),
                        ]),
                    )
                    .await?,
            )
            .await?;
        let requested = admission_id.clone();
        if world.is_true(&group).await? {
            admission_id = world
                .get(&item(world, &group, &Val::Int(0)).await?, "admission_id")
                .await?;
        }
        let captured = world
            .call(
                &world.get(&this, "pending_results").await?,
                "get",
                Args::new([admission_id.clone()]),
            )
            .await?;
        let mut prepared = Val::None;
        if !captured.is_none() && world.is_true(&group).await? {
            let prepare_result = world
                .look_up("gateway.session_results:prepare_result")
                .await?;
            let row = call(
                world,
                "gateway.session_authority:admission_row",
                Args::new([item(world, &group, &Val::Int(0)).await?]),
            )
            .await?;
            prepared = world
                .call(
                    &prepare_result,
                    "__call__",
                    Args::new([
                        row.clone(),
                        {
                            let first_1 = world
                                .call(
                                    &item(world, &captured, &text("result")).await?,
                                    "get",
                                    Args::new([text("final_response")]),
                                )
                                .await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        },
                        text("completed"),
                        captured.clone(),
                    ]),
                )
                .await?;
        }
        let capturedresult = world
            .look_up("persistence.authority.admissions:CapturedResult")
            .await?;
        world
            .wait(
                call(
                    world,
                    "gateway.session_authority:tracked_write",
                    Args::new([
                        this.clone(),
                        call(
                            world,
                            "gateway.session_authority:partial",
                            Args::new([world.get(&store, "admissions.resolve_unknown").await?])
                                .with("epoch", world.get(&this, "epoch").await?)
                                .with("admission_id", admission_id.clone())
                                .with("generation", generation.clone())
                                .with(
                                    "captured",
                                    if prepared.is_none() {
                                        Val::None
                                    } else {
                                        world
                                            .call(
                                                &capturedresult,
                                                "__call__",
                                                Args::default().all(&prepared, world).await?,
                                            )
                                            .await?
                                    },
                                )
                                .with("notice", notice.clone())
                                .with("owner_settle", owner_settle.clone()),
                        )
                        .await?,
                    ])
                    .with(
                        "then",
                        call(
                            world,
                            "gateway.session_authority:partial",
                            Args::new([
                                world.get(&this, "_resolved_unknown").await?,
                                ref_.clone(),
                                requested.clone(),
                                group.clone(),
                                prepared.clone(),
                                captured.clone(),
                            ])
                            .with("on_commit", on_commit.clone()),
                        )
                        .await?,
                    ),
                )
                .await?,
            )
            .await
    })
}

/// `gateway.session_authority:SessionAuthority._resolved_unknown`
fn session_authority_resolved_unknown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ref_ = locals.take("ref");
        let requested = locals.take("requested");
        let group = locals.take("group");
        let prepared = locals.take("prepared");
        let captured = locals.take("captured");
        let record = locals.take("record");
        let on_commit = locals.take("on_commit");
        if !on_commit.is_none() {
            world
                .call(&on_commit, "__call__", Args::new([record.clone()]))
                .await?;
        }
        let admission_id = world.get(&record, "admission_id").await?;
        let mut row = call(
            world,
            "gateway.session_authority:admission_row",
            Args::new([record.clone()]),
        )
        .await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([group.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            let compile_claim = world
                .look_up("gateway.session_queue_batch:compile_claim")
                .await?;
            row = world
                .call(
                    &compile_claim,
                    "__call__",
                    Args::new([
                        row.clone(),
                        list({
                            let mut all_1 = Vec::new();
                            let mut each_2 = Each::of(world, &group).await?;
                            while let Some(thing_3) = each_2.next(world).await? {
                                let r = thing_3;
                                all_1.push(
                                    call(
                                        world,
                                        "gateway.session_authority:admission_row",
                                        Args::new([r.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_1
                        }),
                    ]),
                )
                .await?;
        }
        world
            .wait(
                call(
                    world,
                    "asyncio:to_thread",
                    Args::new([
                        world
                            .look_up("gateway.session_authority:reconcile_local_replies")
                            .await?,
                        call(
                            world,
                            "gateway.session_authority:authority_persistence",
                            Args::new([this.clone()]),
                        )
                        .await?,
                        world
                            .call(&this, "physical_target", Args::new([ref_.clone()]))
                            .await?,
                    ]),
                )
                .await?,
            )
            .await?;
        world
            .call(
                &world.get(&this, "pending_results").await?,
                "pop",
                Args::new([admission_id.clone(), Val::None]),
            )
            .await?;
        let mut live = world
            .call(
                &world.get(&this, "sessions").await?,
                "get",
                Args::new([world.get(&ref_, "session_id").await?]),
            )
            .await?;
        if live.is_none() {
            let restore_retired = world
                .look_up("gateway.session_retirement:restore_retired")
                .await?;
            world
                .call(
                    &restore_retired,
                    "__call__",
                    Args::new([this.clone(), world.get(&ref_, "session_id").await?]),
                )
                .await?;
            live = world
                .call(
                    &world.get(&this, "sessions").await?,
                    "get",
                    Args::new([world.get(&ref_, "session_id").await?]),
                )
                .await?;
        }
        let drain_owns = Val::Bool(
            !live.is_none()
                && (equal(
                    world,
                    &world
                        .call(
                            &world.get(&live, "event_stream.execution").await?,
                            "get",
                            Args::new([text("admission_id")]),
                        )
                        .await?,
                    &admission_id,
                )
                .await?),
        );
        if !live.is_none() {
            world
                .call(
                    &world.get(&live, "controls").await?,
                    "settle_restored",
                    Args::new([
                        world.get(&ref_, "session_id").await?,
                        world.get(&record, "generation").await?,
                    ]),
                )
                .await?;
        }
        if !world.is_true(&drain_owns).await? {
            let deliver_resolved = world
                .look_up("gateway.session_ingress:deliver_resolved")
                .await?;
            let publish_completion = world
                .look_up("gateway.session_settlement_recovery:_publish_completion")
                .await?;
            let release_media_after_delivery = world
                .look_up("gateway.session_settlement_recovery:release_media_after_delivery")
                .await?;
            let done_4 = block(async {
                if !prepared.is_none()
                    && (equal(
                        world,
                        &item(world, &row, &text("owner_epoch")).await?,
                        &world.get(&this, "epoch").await?,
                    )
                    .await?)
                    && !(world
                        .is_true(
                            &world
                                .call(&captured, "get", Args::new([text("shown")]))
                                .await?,
                        )
                        .await?)
                {
                    live = item(
                        world,
                        &world.get(&this, "sessions").await?,
                        &world.get(&ref_, "session_id").await?,
                    )
                    .await?;
                    let scope_5 = world.get(&live, "event_stream.lock").await?;
                    enter(world, &scope_5).await?;
                    let done_6 = block(async {
                        world
                            .call(
                                &publish_completion,
                                "__call__",
                                Args::new([
                                    this.clone(),
                                    live.clone(),
                                    ref_.clone(),
                                    row.clone(),
                                    row.clone(),
                                    {
                                        let first_7 = world
                                            .call(
                                                &item(world, &captured, &text("result")).await?,
                                                "get",
                                                Args::new([text("final_response")]),
                                            )
                                            .await?;
                                        if world.is_true(&first_7).await? {
                                            first_7
                                        } else {
                                            text("")
                                        }
                                    },
                                    captured.clone(),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_5, done_6).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                }
                world
                    .wait(
                        world
                            .call(
                                &deliver_resolved,
                                "__call__",
                                Args::new([this.clone(), admission_id.clone()]).with(
                                    "owed",
                                    Val::Bool(
                                        !prepared.is_none()
                                            && (equal(
                                                world,
                                                &item(world, &row, &text("owner_epoch")).await?,
                                                &world.get(&this, "epoch").await?,
                                            )
                                            .await?),
                                    ),
                                ),
                            )
                            .await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            let end_8 = block(async {
                world
                    .call(
                        &release_media_after_delivery,
                        "__call__",
                        Args::new([this.clone(), row.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await?;
            match end_8 {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            match done_4? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        } else {
            let hand_collection_to_drain = world
                .look_up("gateway.session_settlement_recovery:hand_collection_to_drain")
                .await?;
            world
                .call(
                    &hand_collection_to_drain,
                    "__call__",
                    Args::new([this.clone(), admission_id.clone()]),
                )
                .await?;
        }
        world
            .call(&this, "_publish_pending", Args::new([ref_.clone()]))
            .await?;
        world
            .call(&this, "_schedule", Args::new([ref_.clone()]))
            .await?;
        if !equal(world, &requested, &admission_id).await? {
            row = call(
                world,
                "gateway.session_authority:admission_row",
                Args::new([world
                    .wait(
                        world
                            .call(
                                &world
                                    .get(
                                        &call(
                                            world,
                                            "gateway.session_authority:authority_persistence",
                                            Args::new([this.clone()]),
                                        )
                                        .await?,
                                        "aio.admissions",
                                    )
                                    .await?,
                                "get",
                                Args::default().with("admission_id", requested.clone()),
                            )
                            .await?,
                    )
                    .await?]),
            )
            .await?;
        }
        world
            .call(&this, "_receipt", Args::new([row.clone()]))
            .await
    })
}

/// `gateway.session_authority:SessionAuthority.interrupt`
fn session_authority_interrupt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let actor = locals.take("actor");
        let ref_ = locals.take("ref");
        let generation = locals.take("generation");
        world
            .call(
                &this,
                "authorize",
                Args::new([actor.clone(), ref_.clone(), text("session:control")]),
            )
            .await?;
        let handle = world
            .call(&this, "_handle", Args::new([ref_.clone()]))
            .await?;
        if !equal(
            world,
            &world.get(&handle, "execution_generation").await?,
            &generation,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_authority:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                item(
                    world,
                    &world.get(&this, "sessions").await?,
                    &world.get(&ref_, "session_id").await?,
                )
                .await?,
                Val::None,
            ]),
        )
        .await?;
        let live = part_1;
        let mut agent = part_2;
        if (equal(
            world,
            &world.get(&handle, "execution_state").await?,
            &text("running"),
        )
        .await?)
            && (equal(
                world,
                &world.get(&live, "handed_off_generation").await?,
                &generation,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_authority:AuthorityRefusal",
                    Args::new([text("runtime_draining")]),
                )
                .await?,
            )
            .await);
        }
        if equal(
            world,
            &world.get(&handle, "execution_state").await?,
            &text("running"),
        )
        .await?
        {
            let scope_3 = world.get(&live, "event_stream.lock").await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                let [part_5, part_6] = unpack(
                    world,
                    &world
                        .call(
                            &world.get(&this, "adopted").await?,
                            "get",
                            Args::new([
                                world.get(&ref_, "session_id").await?,
                                Val::tuple([Val::None, Val::None]),
                            ]),
                        )
                        .await?,
                )
                .await?;
                let adopted_generation = part_5;
                agent = part_6;
                if !equal(world, &adopted_generation, &generation).await? {
                    let returned = Val::Bool(
                        (equal(
                            world,
                            &world
                                .call(
                                    &world.get(&live, "event_stream.execution").await?,
                                    "get",
                                    Args::new([text("execution_generation")]),
                                )
                                .await?,
                            &generation,
                        )
                        .await?)
                            && (!equal(
                                world,
                                &world
                                    .call(
                                        &world.get(&this, "executing").await?,
                                        "get",
                                        Args::new([world.get(&ref_, "session_id").await?]),
                                    )
                                    .await?,
                                &generation,
                            )
                            .await?),
                    );
                    agent = if world.is_true(&returned).await? {
                        Val::None
                    } else {
                        world
                            .call(&this, "agent", Args::new([ref_.clone()]))
                            .await?
                    };
                    if !world.is_true(&returned).await?
                        && !(world
                            .is_true(
                                &world
                                    .call(&this, "_runs_own_agent", Args::new([ref_.clone()]))
                                    .await?,
                            )
                            .await?)
                    {
                        let new_7 = generation.clone();
                        put_item(
                            world,
                            &world.get(&this, "pending_stops").await?,
                            &world.get(&ref_, "session_id").await?,
                            new_7,
                        )
                        .await?;
                    }
                }
                if !agent.is_none() {
                    let new_8 = generation.clone();
                    put_item(
                        world,
                        &world.get(&this, "delivered_stops").await?,
                        &world.get(&ref_, "session_id").await?,
                        new_8,
                    )
                    .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            let wait_for_hold_stop = world
                .look_up("gateway.session_managed_worker:wait_for_hold_stop")
                .await?;
            world
                .wait(
                    world
                        .call(
                            &wait_for_hold_stop,
                            "__call__",
                            Args::new([
                                this.clone(),
                                world.get(&ref_, "session_id").await?,
                                generation.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?;
        }
        let request_hard_interrupt = world
            .look_up("agent.interrupt_compat:request_hard_interrupt")
            .await?;
        let wake_background_wait = world
            .look_up("gateway.run_plugin_injection:wake_background_wait")
            .await?;
        world
            .call(
                &wake_background_wait,
                "__call__",
                Args::new([this.clone(), ref_.clone()]).with("person_input", Val::Bool(true)),
            )
            .await?;
        if !agent.is_none() {
            world
                .call(
                    &request_hard_interrupt,
                    "__call__",
                    Args::new([agent.clone()]),
                )
                .await?;
        }
        world
            .call(&this, "_handle", Args::new([ref_.clone()]))
            .await
    })
}

/// `gateway.session_authority:SessionAuthority._classic_turn_holds`
fn session_authority_classic_turn_holds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let route = locals.take("route");
        let runner = world.get(&this, "runner").await?;
        let running = call(
            world,
            "builtins:getattr",
            Args::new([runner.clone(), text("_is_session_running"), Val::None]),
        )
        .await?;
        if running.is_none()
            || !(world
                .is_true(
                    &world
                        .call(&running, "__call__", Args::new([route.clone()]))
                        .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let time = world.look_up("time").await?;
        let now = world.call(&time, "monotonic", Args::default()).await?;
        if ordered(
            world,
            &op(
                world,
                Op::Sub,
                &now,
                &world
                    .call(
                        &world.get(&this, "_classic_evict_at").await?,
                        "get",
                        Args::new([route.clone(), Val::Float(0.0)]),
                    )
                    .await?,
            )
            .await?,
            &Val::Float(1.0),
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            let new_1 = now.clone();
            put_item(
                world,
                &world.get(&this, "_classic_evict_at").await?,
                &route,
                new_1,
            )
            .await?;
            world
                .call(
                    &runner,
                    "_hm_evict_idle_stale_agent",
                    Args::new([route.clone()]),
                )
                .await?;
            if world
                .is_true(
                    &world
                        .call(&running, "__call__", Args::new([route.clone()]))
                        .await?,
                )
                .await?
            {
                world
                    .wait(
                        call(
                            world,
                            "gateway.session_authority:evict_reaped_agent_off_loop",
                            Args::new([runner.clone(), route.clone()]),
                        )
                        .await?,
                    )
                    .await?;
            }
        }
        world
            .call(&running, "__call__", Args::new([route.clone()]))
            .await
    })
}

/// `gateway.session_authority:SessionAuthority.adopt_agent`
fn session_authority_adopt_agent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let agent = locals.take("agent");
        let live = world
            .call(
                &world.get(&this, "sessions").await?,
                "get",
                Args::new([session_id.clone()]),
            )
            .await?;
        let scope_1 = if !live.is_none() {
            world.get(&live, "event_stream.lock").await?
        } else {
            call(world, "contextlib:nullcontext", Args::default()).await?
        };
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let new_3 = Val::tuple([generation.clone(), agent.clone()]);
            put_item(
                world,
                &world.get(&this, "adopted").await?,
                &session_id,
                new_3,
            )
            .await?;
            let clear = call(
                world,
                "builtins:getattr",
                Args::new([agent.clone(), text("clear_interrupt"), Val::None]),
            )
            .await?;
            if (!equal(
                world,
                &world
                    .call(
                        &world.get(&this, "delivered_stops").await?,
                        "pop",
                        Args::new([session_id.clone(), generation.clone()]),
                    )
                    .await?,
                &generation,
            )
            .await?)
                && !clear.is_none()
            {
                world.call(&clear, "__call__", Args::default()).await?;
            }
            if equal(
                world,
                &world
                    .call(
                        &world.get(&this, "pending_stops").await?,
                        "get",
                        Args::new([session_id.clone()]),
                    )
                    .await?,
                &generation,
            )
            .await?
            {
                remove_item(
                    world,
                    &world.get(&this, "pending_stops").await?,
                    &session_id,
                )
                .await?;
                let fire_latched_stop = world
                    .look_up("gateway.run_runtime:fire_latched_stop")
                    .await?;
                world
                    .call(
                        &fire_latched_stop,
                        "__call__",
                        Args::new([
                            this.clone(),
                            session_id.clone(),
                            generation.clone(),
                            agent.clone(),
                        ]),
                    )
                    .await?;
            }
            let [part_4, part_5] = unpack(
                world,
                &world
                    .call(
                        &world.get(&this, "pending_steers").await?,
                        "pop",
                        Args::new([session_id.clone(), Val::tuple([Val::None, Val::tuple([])])]),
                    )
                    .await?,
            )
            .await?;
            let latched = part_4;
            let steers = part_5;
            if (equal(world, &latched, &generation).await?) && world.is_true(&steers).await? {
                let deliver_latched_steers = world
                    .look_up("gateway.session_busy_controls:deliver_latched_steers")
                    .await?;
                world
                    .call(
                        &deliver_latched_steers,
                        "__call__",
                        Args::new([
                            this.clone(),
                            session_id.clone(),
                            agent.clone(),
                            steers.clone(),
                        ]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority.check_approval_generation`
fn session_authority_check_approval_generation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let handle = world
            .call(
                &this,
                "_handle",
                Args::new([call(
                    world,
                    "gateway.session_authority:SessionRef",
                    Args::new([world.get(&this, "profile_id").await?, session_id.clone()]),
                )
                .await?]),
            )
            .await?;
        if (!equal(
            world,
            &world.get(&handle, "execution_generation").await?,
            &generation,
        )
        .await?)
            || (!equal(
                world,
                &world.get(&handle, "execution_state").await?,
                &text("running"),
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_authority:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority.with_running_generation`
fn session_authority_with_running_generation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let session_id = locals.shared("session_id");
        let generation = locals.shared("generation");
        let apply = locals.shared("apply");
        let live = item(
            world,
            &world.get(&this.get(), "sessions").await?,
            &session_id.get(),
        )
        .await?;
        let scope_1 = world.get(&live, "event_stream.lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if equal(
                world,
                &world
                    .call(
                        &world.get(&this.get(), "executing").await?,
                        "get",
                        Args::new([session_id.get()]),
                    )
                    .await?,
                &generation.get(),
            )
            .await?
            {
                return Ok(Flow::Return(
                    world
                        .call(&apply.get(), "__call__", Args::default())
                        .await?,
                ));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_3 = block(async {
return Ok(Flow::Return(world.call(&world.get(&live, "event_stream").await?, "read_then_lock", Args::new([world.closure("gateway.session_authority:SessionAuthority.with_running_generation.<locals>.<lambda>", &[], session_authority_with_running_generation_lambda, vec![], &[("generation", &generation), ("self", &this), ("session_id", &session_id)]), world.closure("gateway.session_authority:SessionAuthority.with_running_generation.<locals>.<lambda>", &[], session_authority_with_running_generation_lambda_2, vec![Param { name: "_", kind: "", default: None }], &[("apply", &apply)])])).await?));
}).await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &world.look_up("gateway.session_authority:Overtaken").await?,
            )
            .await?
            {
                done_3 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "gateway.session_authority:AuthorityRefusal",
                            Args::new([text("storage_unavailable")]),
                        )
                        .await?,
                        &Val::None,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority.with_running_generation.<locals>.<lambda>`
fn session_authority_with_running_generation_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let generation = locals.shared("generation");
        let this = locals.shared("self");
        let session_id = locals.shared("session_id");
        Ok(world
            .call(
                &this.get(),
                "check_approval_generation",
                Args::new([session_id.get(), generation.get()]),
            )
            .await?)
    })
}

/// `gateway.session_authority:SessionAuthority.with_running_generation.<locals>.<lambda>`
fn session_authority_with_running_generation_lambda_2(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let apply = locals.shared("apply");
        Ok(world
            .call(&apply.get(), "__call__", Args::default())
            .await?)
    })
}

/// `gateway.session_authority:SessionAuthority.with_running_generation_async`
fn session_authority_with_running_generation_async(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let session_id = locals.shared("session_id");
        let generation = locals.shared("generation");
        let apply = locals.shared("apply");
        let live = item(
            world,
            &world.get(&this.get(), "sessions").await?,
            &session_id.get(),
        )
        .await?;
        let scope_1 = world.get(&live, "event_stream.lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if equal(
                world,
                &world
                    .call(
                        &world.get(&this.get(), "executing").await?,
                        "get",
                        Args::new([session_id.get()]),
                    )
                    .await?,
                &generation.get(),
            )
            .await?
            {
                return Ok(Flow::Return(
                    world
                        .call(&apply.get(), "__call__", Args::default())
                        .await?,
                ));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_3 = block(async {
return Ok(Flow::Return(world.wait(world.call(&world.get(&live, "event_stream").await?, "read_then_lock_async", Args::new([world.closure("gateway.session_authority:SessionAuthority.with_running_generation_async.<locals>.<lambda>", &[], session_authority_with_running_generation_async_lambda, vec![], &[("generation", &generation), ("self", &this), ("session_id", &session_id)]), world.closure("gateway.session_authority:SessionAuthority.with_running_generation_async.<locals>.<lambda>", &[], session_authority_with_running_generation_async_lambda_2, vec![Param { name: "_", kind: "", default: None }], &[("apply", &apply)])])).await?).await?));
}).await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &world.look_up("gateway.session_authority:Overtaken").await?,
            )
            .await?
            {
                done_3 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "gateway.session_authority:AuthorityRefusal",
                            Args::new([text("storage_unavailable")]),
                        )
                        .await?,
                        &Val::None,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority.with_running_generation_async.<locals>.<lambda>`
fn session_authority_with_running_generation_async_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let generation = locals.shared("generation");
        let this = locals.shared("self");
        let session_id = locals.shared("session_id");
        Ok(world
            .call(
                &this.get(),
                "check_approval_generation",
                Args::new([session_id.get(), generation.get()]),
            )
            .await?)
    })
}

/// `gateway.session_authority:SessionAuthority.with_running_generation_async.<locals>.<lambda>`
fn session_authority_with_running_generation_async_lambda_2(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let apply = locals.shared("apply");
        Ok(world
            .call(&apply.get(), "__call__", Args::default())
            .await?)
    })
}

/// `gateway.session_authority:SessionAuthority.publish_execution`
fn session_authority_publish_execution(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let event_type = locals.take("event_type");
        let mut payload = locals.take("payload");
        let live = world
            .call(
                &world.get(&this, "sessions").await?,
                "get",
                Args::new([session_id.clone()]),
            )
            .await?;
        if live.is_none() {
            return Ok(Val::Bool(false));
        }
        let scope_1 = world.get(&live, "event_stream.lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !equal(
                world,
                &world
                    .call(
                        &world.get(&this, "executing").await?,
                        "get",
                        Args::new([session_id.clone()]),
                    )
                    .await?,
                &generation,
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let segments = world.get(&live, "event_stream.turn_segments").await?;
            if !segments.is_none()
                && (equal(
                    world,
                    &item(world, &segments, &Val::Int(0)).await?,
                    &generation,
                )
                .await?)
            {
                let stamp_reply_frame = world
                    .look_up("tui_gateway.stream_segments:stamp_reply_frame")
                    .await?;
                payload = world
                    .call(
                        &stamp_reply_frame,
                        "__call__",
                        Args::new([
                            item(world, &segments, &Val::Int(1)).await?,
                            event_type.clone(),
                            payload.clone(),
                        ]),
                    )
                    .await?;
            }
            world
                .call(
                    &world.get(&live, "event_stream").await?,
                    "note_progress",
                    Args::new([generation.clone(), event_type.clone(), payload.clone()]),
                )
                .await?;
            let delivered = world
                .call(
                    &world.get(&live, "event_stream").await?,
                    "publish",
                    Args::new([session_id.clone(), payload.clone()])
                        .with("event_type", event_type.clone()),
                )
                .await?;
            let publish_api_event = world
                .look_up("gateway.session_api_turn:publish_api_event")
                .await?;
            let observed = world
                .call(
                    &publish_api_event,
                    "__call__",
                    Args::new([
                        this.clone(),
                        session_id.clone(),
                        event_type.clone(),
                        payload.clone(),
                    ]),
                )
                .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([{
                        let first_3 = delivered.clone();
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            observed.clone()
                        }
                    }]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority.respond`
fn session_authority_respond(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let actor = locals.shared("actor");
        let ref_ = locals.shared("ref");
        let generation = locals.shared("generation");
        let prompt_id = locals.shared("prompt_id");
        let response = locals.shared("response");
        let kind = locals.shared("kind");
        let capability = world
            .call(
                &{
                    let new_1 = NewDict::default();
                    new_1.put(text("approval"), text("session:approve"));
                    new_1.put(text("clarify"), text("session:respond"));
                    new_1.done()
                },
                "get",
                Args::new([kind.get()]),
            )
            .await?;
        if capability.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_authority:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &this.get(),
                "authorize",
                Args::new([actor.get(), ref_.get(), capability.clone()]),
            )
            .await?;
        let live = Shared::of(
            item(
                world,
                &world.get(&this.get(), "sessions").await?,
                &world.get(&ref_.get(), "session_id").await?,
            )
            .await?,
        );
        let scope_2 = world.get(&live.get(), "event_stream.lock").await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            if !contains(
                world,
                &world
                    .call(
                        &world.get(&live.get(), "subscribers").await?,
                        "values",
                        Args::default(),
                    )
                    .await?,
                &actor.get(),
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_authority:AuthorityRefusal",
                        Args::new([text("permission_denied")])
                            .all_named(
                                &world
                                    .look_up("gateway.session_authority:SUBSCRIPTION_REQUIRED")
                                    .await?,
                                world,
                            )
                            .await?,
                    )
                    .await?,
                )
                .await);
            }
            if !is_same(
                &call(world, "builtins:type", Args::new([generation.get()])).await?,
                &world.name("builtins:int")?,
            ) {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_authority:AuthorityRefusal",
                        Args::new([text("stale_generation")]),
                    )
                    .await?,
                )
                .await);
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let answer = Shared::of(world.closure(
            "gateway.session_authority:SessionAuthority.respond.<locals>.answer",
            &[],
            session_authority_respond_answer,
            vec![],
            &[
                ("actor", &actor),
                ("generation", &generation),
                ("kind", &kind),
                ("live", &live),
                ("prompt_id", &prompt_id),
                ("ref", &ref_),
                ("response", &response),
            ],
        ));
        let gate_answer = world
            .look_up("gateway.session_prompt_restore:gate_answer")
            .await?;
        world.wait(world.call(&gate_answer, "__call__", Args::new([this.get(), actor.get(), ref_.get(), generation.get(), prompt_id.get(), response.get(), kind.get(), world.closure("gateway.session_authority:SessionAuthority.respond.<locals>.<lambda>", &[], session_authority_respond_lambda, vec![], &[("answer", &answer), ("generation", &generation), ("ref", &ref_), ("self", &this)])])).await?).await
    })
}

/// `gateway.session_authority:SessionAuthority.respond.<locals>.answer`
fn session_authority_respond_answer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let actor = locals.shared("actor");
        let generation = locals.shared("generation");
        let kind = locals.shared("kind");
        let live = locals.shared("live");
        let prompt_id = locals.shared("prompt_id");
        let ref_ = locals.shared("ref");
        let response = locals.shared("response");
        if !contains(
            world,
            &world
                .call(
                    &world.get(&live.get(), "subscribers").await?,
                    "values",
                    Args::default(),
                )
                .await?,
            &actor.get(),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_authority:AuthorityRefusal",
                    Args::new([text("permission_denied")])
                        .all_named(
                            &world
                                .look_up("gateway.session_authority:SUBSCRIPTION_REQUIRED")
                                .await?,
                            world,
                        )
                        .await?,
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_instance(&prompt_id.get(), &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&prompt_id.get()).await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_authority:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &world.get(&live.get(), "controls").await?,
                "respond",
                Args::new([
                    world.get(&ref_.get(), "session_id").await?,
                    generation.get(),
                    prompt_id.get(),
                    response.get(),
                ])
                .with("kind", kind.get()),
            )
            .await
    })
}

/// `gateway.session_authority:SessionAuthority.respond.<locals>.<lambda>`
fn session_authority_respond_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let answer = locals.shared("answer");
        let generation = locals.shared("generation");
        let ref_ = locals.shared("ref");
        let this = locals.shared("self");
        Ok(world
            .call(
                &this.get(),
                "with_running_generation_async",
                Args::new([
                    world.get(&ref_.get(), "session_id").await?,
                    generation.get(),
                    answer.get(),
                ]),
            )
            .await?)
    })
}

/// `gateway.session_authority:SessionAuthority._claim_next`
fn session_authority_claim_next(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ref_ = locals.take("ref");
        let live = locals.take("live");
        let scope_1 = world.get(&live, "claim_gate").await?;
        enter_async(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world.get(&live, "mutation_lock").await?;
            enter_async(world, &scope_3).await?;
            let done_4 = block(async {
                let store = call(
                    world,
                    "gateway.session_authority:authority_persistence",
                    Args::new([this.clone()]),
                )
                .await?;
                let pending = list({
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(
                        world,
                        &world
                            .wait(
                                world
                                    .call(
                                        &world.get(&store, "aio.admissions").await?,
                                        "list",
                                        Args::default().with(
                                            "session_id",
                                            world.get(&ref_, "session_id").await?,
                                        ),
                                    )
                                    .await?,
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let row_2 = thing_7;
                        all_5.push(
                            call(
                                world,
                                "gateway.session_authority:admission_row",
                                Args::new([row_2.clone()]),
                            )
                            .await?,
                        );
                    }
                    all_5
                });
                if {
                    let mut found_8 = false;
                    let mut each_10 = Each::of(world, &pending).await?;
                    'search_9: while let Some(thing_11) = each_10.next(world).await? {
                        let row_2 = thing_11;
                        if (equal(
                            world,
                            &item(world, &row_2, &text("status")).await?,
                            &text("unknown"),
                        )
                        .await?)
                        {
                            found_8 = true;
                            break 'search_9;
                        }
                    }
                    found_8
                } {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "gateway.session_authority:AuthorityRefusal",
                            Args::new([text("unknown_execution")]),
                        )
                        .await?,
                    )
                    .await);
                }
                let first = world
                    .call(
                        &world
                            .look_up("gateway.session_authority:session_queue_hold")
                            .await?,
                        "next_queued",
                        Args::new([pending.clone()]),
                    )
                    .await?;
                if world
                    .is_true(
                        &world
                            .wait(
                                world
                                    .call(
                                        &world
                                            .look_up("gateway.session_authority:session_queue_hold")
                                            .await?,
                                        "drain_holds_head",
                                        Args::new([
                                            this.clone(),
                                            ref_.clone(),
                                            live.clone(),
                                            first.clone(),
                                        ]),
                                    )
                                    .await?,
                            )
                            .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Return(Val::tuple([text("held"), first.clone()])));
                }
                let platform = world.look_up("gateway.config:Platform").await?;
                if equal(
                    world,
                    &world.get(&live, "source.platform").await?,
                    &world.get(&platform, "LOCAL").await?,
                )
                .await?
                {
                    let apply_deferred_pick = world
                        .look_up("gateway.session_deferred_pick:apply_deferred_pick")
                        .await?;
                    let apply_pending_reasoning = world
                        .look_up("gateway.session_setting_commands:apply_pending_reasoning")
                        .await?;
                    world
                        .wait(
                            world
                                .call(
                                    &apply_pending_reasoning,
                                    "__call__",
                                    Args::new([this.clone(), ref_.clone(), live.clone()]),
                                )
                                .await?,
                        )
                        .await?;
                    let apply_pending_workspace = world
                        .look_up("gateway.session_mutation_policy:apply_pending_workspace")
                        .await?;
                    world
                        .wait(
                            world
                                .call(
                                    &apply_pending_workspace,
                                    "__call__",
                                    Args::new([this.clone(), ref_.clone(), live.clone()]),
                                )
                                .await?,
                        )
                        .await?;
                    world
                        .wait(
                            world
                                .call(
                                    &apply_deferred_pick,
                                    "__call__",
                                    Args::new([this.clone(), ref_.clone(), live.clone()]),
                                )
                                .await?,
                        )
                        .await?;
                }
                if !first.is_none()
                    && (equal(
                        world,
                        &world.get(&live, "source.platform").await?,
                        &world.get(&platform, "LOCAL").await?,
                    )
                    .await?)
                {
                    let restore_local_session = world
                        .look_up("gateway.session_local_recovery:restore_local_session")
                        .await?;
                    world
                        .call(
                            &restore_local_session,
                            "__call__",
                            Args::new([this.clone(), world.get(&ref_, "session_id").await?]),
                        )
                        .await?;
                }
                let claim_ready = world
                    .look_up("gateway.session_queue_batch:claim_ready")
                    .await?;
                let compile_claim = world
                    .look_up("gateway.session_queue_batch:compile_claim")
                    .await?;
                let ready_batch = world
                    .look_up("gateway.session_queue_batch:ready_batch")
                    .await?;
                let batch = world
                    .wait(
                        world
                            .call(
                                &ready_batch,
                                "__call__",
                                Args::new([
                                    this.clone(),
                                    ref_.clone(),
                                    live.clone(),
                                    pending.clone(),
                                ]),
                            )
                            .await?,
                    )
                    .await?;
                let prepared = world
                    .call(
                        &compile_claim,
                        "__call__",
                        Args::new([first.clone(), batch.clone()]),
                    )
                    .await?;
                let mut current = Val::None;
                let mut noted_completion = Val::None;
                if !first.is_none()
                    && (equal(
                        world,
                        &world.get(&live, "source.platform").await?,
                        &world.get(&platform, "LOCAL").await?,
                    )
                    .await?)
                {
                    if world
                        .is_true(
                            &world
                                .call(
                                    &item(world, &first, &text("request_id")).await?,
                                    "startswith",
                                    Args::new([text("hosted:")]),
                                )
                                .await?,
                        )
                        .await?
                    {
                        let check_remote_hosted_admission = world
                            .look_up(
                                "gateway.session_hosted_transport:check_remote_hosted_admission",
                            )
                            .await?;
                        if !(world
                            .is_true(
                                &world
                                    .wait(
                                        call(
                                            world,
                                            "asyncio:to_thread",
                                            Args::new([
                                                check_remote_hosted_admission.clone(),
                                                this.clone(),
                                                ref_.clone(),
                                                first.clone(),
                                            ]),
                                        )
                                        .await?,
                                    )
                                    .await?,
                            )
                            .await?)
                        {
                            let service = call(
                                world,
                                "builtins:getattr",
                                Args::new([this.clone(), text("hosted_room_service"), Val::None]),
                            )
                            .await?;
                            if service.is_none() {
                                return Err(raised(
                                    world,
                                    &call(
                                        world,
                                        "gateway.session_authority:AuthorityRefusal",
                                        Args::new([text("permission_denied")]),
                                    )
                                    .await?,
                                )
                                .await);
                            }
                            world
                                .wait(
                                    call(
                                        world,
                                        "asyncio:to_thread",
                                        Args::new([
                                            world.get(&service, "check_admission").await?,
                                            ref_.clone(),
                                            first.clone(),
                                        ]),
                                    )
                                    .await?,
                                )
                                .await?;
                        }
                        current = world
                            .wait(
                                world
                                    .call(
                                        &world.get(&store, "aio.admissions").await?,
                                        "get",
                                        Args::default().with(
                                            "admission_id",
                                            item(world, &first, &text("admission_id")).await?,
                                        ),
                                    )
                                    .await?,
                            )
                            .await?;
                        if current.is_none()
                            || (!equal(
                                world,
                                &world.get(&current, "status").await?,
                                &text("queued"),
                            )
                            .await?)
                        {
                            return Ok(Flow::Return(Val::tuple([Val::Bool(false), first.clone()])));
                        }
                    }
                    if contains(
                        world,
                        &item(world, &first, &text("payload")).await?,
                        &text("local_automation_v1"),
                    )
                    .await?
                    {
                        let check_local_automation = world
                            .look_up("gateway.session_automation:check_local_automation")
                            .await?;
                        world
                            .call(
                                &check_local_automation,
                                "__call__",
                                Args::new([this.clone(), ref_.clone(), first.clone()]),
                            )
                            .await?;
                    } else {
                        let check_local_input = world
                            .look_up("gateway.session_operator:check_local_input")
                            .await?;
                        world
                            .call(
                                &check_local_input,
                                "__call__",
                                Args::new([this.clone(), ref_.clone(), first.clone()]),
                            )
                            .await?;
                    }
                    let refreeze_editor_mcp = world
                        .look_up("gateway.session_local_mcp:refreeze_editor_mcp")
                        .await?;
                    world
                        .wait(
                            world
                                .call(
                                    &refreeze_editor_mcp,
                                    "__call__",
                                    Args::new([this.clone(), ref_.clone(), live.clone()]),
                                )
                                .await?,
                        )
                        .await?;
                    let reopen_local_session = world
                        .look_up("gateway.session_local_recovery:reopen_local_session")
                        .await?;
                    noted_completion = world
                        .look_up("gateway.session_completion_notes:noted_completion")
                        .await?;
                    let refuses_input = world.look_up("gateway.session_cron:refuses_input").await?;
                    if !(world
                        .is_true(
                            &world
                                .call(&noted_completion, "__call__", Args::new([prepared.clone()]))
                                .await?,
                        )
                        .await?)
                        && !(world
                            .is_true(
                                &world
                                    .call(
                                        &refuses_input,
                                        "__call__",
                                        Args::new([this.clone(), ref_.clone(), prepared.clone()]),
                                    )
                                    .await?,
                            )
                            .await?)
                    {
                        world
                            .wait(
                                call(
                                    world,
                                    "gateway.session_authority:tracked_write",
                                    Args::new([
                                        this.clone(),
                                        call(
                                            world,
                                            "gateway.session_authority:partial",
                                            Args::new([
                                                reopen_local_session.clone(),
                                                this.clone(),
                                                ref_.clone(),
                                            ]),
                                        )
                                        .await?,
                                    ])
                                    .with("runner", world.get(&store, "aio.call").await?),
                                )
                                .await?,
                            )
                            .await?;
                    }
                }
                if !first.is_none()
                    && (contains(
                        world,
                        &item(world, &first, &text("payload")).await?,
                        &text("native_text_v1"),
                    )
                    .await?)
                {
                    let check_native_route = world
                        .look_up("gateway.session_envelope:check_native_route")
                        .await?;
                    world
                        .wait(
                            world
                                .call(
                                    &check_native_route,
                                    "__call__",
                                    Args::new([
                                        world.get(&this, "runner").await?,
                                        item(world, &first, &text("payload")).await?,
                                        world
                                            .call(
                                                &this,
                                                "physical_target",
                                                Args::new([ref_.clone()]),
                                            )
                                            .await?,
                                        world.get(&live, "source").await?,
                                        world
                                            .call(
                                                &world.get(&this, "runner").await?,
                                                "_adapter_for_source",
                                                Args::new([world.get(&live, "source").await?]),
                                            )
                                            .await?,
                                    ]),
                                )
                                .await?,
                        )
                        .await?;
                    current = world
                        .wait(
                            world
                                .call(
                                    &world.get(&store, "aio.admissions").await?,
                                    "get",
                                    Args::default().with(
                                        "admission_id",
                                        item(world, &first, &text("admission_id")).await?,
                                    ),
                                )
                                .await?,
                        )
                        .await?;
                    if current.is_none()
                        || (!equal(
                            world,
                            &world.get(&current, "status").await?,
                            &text("queued"),
                        )
                        .await?)
                    {
                        return Ok(Flow::Return(Val::tuple([Val::Bool(false), first.clone()])));
                    }
                }
                if !first.is_none()
                    && (equal(
                        world,
                        &world.get(&live, "source.platform").await?,
                        &world.get(&platform, "API_SERVER").await?,
                    )
                    .await?)
                {
                    let reopen_api_session = world
                        .look_up("gateway.session_api:reopen_api_session")
                        .await?;
                    let check_api_turn = world
                        .look_up("gateway.session_api_turn:check_api_turn")
                        .await?;
                    world
                        .call(
                            &check_api_turn,
                            "__call__",
                            Args::new([
                                this.clone(),
                                ref_.clone(),
                                item(world, &first, &text("payload")).await?,
                            ]),
                        )
                        .await?;
                    world
                        .wait(
                            call(
                                world,
                                "gateway.session_authority:tracked_write",
                                Args::new([
                                    this.clone(),
                                    call(
                                        world,
                                        "gateway.session_authority:partial",
                                        Args::new([
                                            reopen_api_session.clone(),
                                            this.clone(),
                                            ref_.clone(),
                                        ]),
                                    )
                                    .await?,
                                ])
                                .with("runner", world.get(&store, "aio.call").await?),
                            )
                            .await?,
                        )
                        .await?;
                } else if !first.is_none()
                    && world.is_true(&world.get(&live, "detached").await?).await?
                {
                    noted_completion = world
                        .look_up("gateway.session_completion_notes:noted_completion")
                        .await?;
                    let reopen_for_turn = world
                        .look_up("gateway.session_completion_notes:reopen_for_turn")
                        .await?;
                    if !(world
                        .is_true(
                            &world
                                .call(&noted_completion, "__call__", Args::new([first.clone()]))
                                .await?,
                        )
                        .await?)
                    {
                        world
                            .wait(
                                world
                                    .call(
                                        &reopen_for_turn,
                                        "__call__",
                                        Args::new([this.clone(), ref_.clone()]),
                                    )
                                    .await?,
                            )
                            .await?;
                    }
                }
                if !first.is_none()
                    && world
                        .is_true(
                            &world
                                .wait(
                                    world
                                        .call(
                                            &this,
                                            "_classic_turn_holds",
                                            Args::new([world.get(&live, "route").await?]),
                                        )
                                        .await?,
                                )
                                .await?,
                        )
                        .await?
                {
                    return Ok(Flow::Return(Val::tuple([
                        text("classic_busy"),
                        first.clone(),
                    ])));
                }
                world
                    .call(&this, "_require_admission_open", Args::default())
                    .await?;
                let row = world
                    .wait(
                        world
                            .call(
                                &claim_ready,
                                "__call__",
                                Args::new([
                                    this.clone(),
                                    store.clone(),
                                    ref_.clone(),
                                    live.clone(),
                                    prepared.clone(),
                                    batch.clone(),
                                ]),
                            )
                            .await?,
                    )
                    .await?;
                return Ok(Flow::Return(Val::tuple([
                    if row.is_none() && world.is_true(&world.get(&live, "rescan").await?).await? {
                        Val::Bool(false)
                    } else {
                        row.clone()
                    },
                    first.clone(),
                ])));
            })
            .await;
            match leave_async(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave_async(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority._stamp_claim`
fn session_authority_stamp_claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ref_ = locals.take("ref");
        let live = locals.take("live");
        let row = locals.take("row");
        if world.is_true(&row).await? {
            let scope_1 = world.get(&live, "event_stream.lock").await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                let new_4 = {
                    let new_3 = NewDict::default();
                    new_3.put(text("authority_epoch"), world.get(&this, "epoch").await?);
                    new_3.put(
                        text("execution_generation"),
                        item(world, &row, &text("generation")).await?,
                    );
                    new_3.put(
                        text("admission_id"),
                        item(world, &row, &text("admission_id")).await?,
                    );
                    new_3.done()
                };
                world
                    .set(&world.get(&live, "event_stream").await?, "execution", new_4)
                    .await?;
                let new_5 = item(world, &row, &text("generation")).await?;
                put_item(
                    world,
                    &world.get(&this, "executing").await?,
                    &world.get(&ref_, "session_id").await?,
                    new_5,
                )
                .await?;
                let admission_display = world
                    .look_up("gateway.session_automation:admission_display")
                    .await?;
                let turnsegments = world
                    .look_up("tui_gateway.stream_segments:TurnSegments")
                    .await?;
                let stamp_reply_frame = world
                    .look_up("tui_gateway.stream_segments:stamp_reply_frame")
                    .await?;
                let segments = world
                    .call(&turnsegments, "__call__", Args::default())
                    .await?;
                let [part_6, part_7] = unpack(
                    world,
                    &Val::tuple([
                        Val::tuple([
                            item(world, &row, &text("generation")).await?,
                            segments.clone(),
                        ]),
                        Val::None,
                    ]),
                )
                .await?;
                let new_8 = part_6;
                world
                    .set(
                        &world.get(&live, "event_stream").await?,
                        "turn_segments",
                        new_8,
                    )
                    .await?;
                let new_9 = part_7;
                world
                    .set(
                        &world.get(&live, "event_stream").await?,
                        "settled_turn",
                        new_9,
                    )
                    .await?;
                let start_payload = world
                    .call(
                        &stamp_reply_frame,
                        "__call__",
                        Args::new([
                            segments.clone(),
                            text("message.start"),
                            world
                                .call(
                                    &admission_display,
                                    "__call__",
                                    Args::new([{
                                        let first_10 = world
                                            .call(&row, "get", Args::new([text("payload")]))
                                            .await?;
                                        if world.is_true(&first_10).await? {
                                            first_10
                                        } else {
                                            NewDict::default().done()
                                        }
                                    }]),
                                )
                                .await?,
                        ]),
                    )
                    .await?;
                world
                    .call(
                        &world.get(&live, "event_stream").await?,
                        "publish",
                        Args::new([world.get(&ref_, "session_id").await?, start_payload.clone()])
                            .with("event_type", text("message.start")),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            world
                .call(&this, "_publish_pending", Args::new([ref_.clone()]))
                .await?;
        }
        Ok(row.clone())
    })
}

/// `gateway.session_authority:SessionAuthority._claim_with_retry`
fn session_authority_claim_with_retry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ref_ = locals.take("ref");
        let live = locals.take("live");
        let [part_1, part_2, part_3, part_4] = unpack(
            world,
            &Val::tuple([Val::Float(0.0), Val::None, Val::None, Val::Bool(false)]),
        )
        .await?;
        let mut backoff = part_1;
        let mut conflicted = part_2;
        let mut refusing = part_3;
        let mut rechecked = part_4;
        let [part_5, part_6] =
            unpack(world, &Val::tuple([Val::Float(0.0), Val::Bool(false)])).await?;
        let mut disk_backoff = part_5;
        let mut disk_full_warned = part_6;
        let mut row = Val::None;
        let mut first = Val::None;
        let mut exc = Val::None;
        let mut unknown_refusal_cleared = Val::None;
        let mut cleared = Val::None;
        let mut head = Val::None;
        let mut refused = Val::None;
        let mut logging = Val::None;
        let mut refused_check = Val::None;
        let mut full_disk_retry_max_s = Val::None;
        let mut next_disk_full_wait = Val::None;
        loop {
            let mut done_7 = block(async {
if !refusing.is_none() {
world.wait(world.call(&this, "_refuse_head", Args::new([ref_.clone()]).all(&refusing, world).await?).await?).await?;
refusing = Val::None;
}
let mut done_8 = block(async {
let [part_9, part_10] = unpack(world, &world.wait(world.call(&this, "_claim_next", Args::new([ref_.clone(), live.clone()])).await?).await?).await?;
row = part_9;
first = part_10;
Ok(Flow::Next)
}).await;
if let Err(error_11) = &done_8 {
let error_11 = error_11.clone();
if takes(world, &error_11, &world.look_up("gateway.session_authority:AuthorityRefusal").await?).await? {
exc = Val::from(error_11.clone());
done_8 = block(async {
if equal(world, &world.get(&exc, "reason").await?, &text("queue_held")).await? {
world.wait(world.call(&world.look_up("gateway.session_authority:session_queue_hold").await?, "restore", Args::new([this.clone(), ref_.clone(), live.clone()])).await?).await?;
return Ok(Flow::Continue);
}
if equal(world, &world.get(&exc, "reason").await?, &text("unknown_execution")).await? {
unknown_refusal_cleared = world.look_up("gateway.session_unattended_unknown:unknown_refusal_cleared").await?;
let [part_12, part_13] = unpack(world, &world.wait(world.call(&unknown_refusal_cleared, "__call__", Args::new([this.clone(), ref_.clone(), rechecked.clone()])).await?).await?).await?;
cleared = part_12;
rechecked = part_13;
if world.is_true(&cleared).await? {
return Ok(Flow::Continue);
}
}
if contains(world, &Val::tuple([text("admission_conflict"), text("stale_hosted_task")]), &world.get(&exc, "reason").await?).await? {
first = world.call(&world.look_up("gateway.session_authority:session_queue_hold").await?, "next_queued", Args::new([world.call(&this, "_pending_rows", Args::new([ref_.clone()])).await?])).await?;
head = if world.is_true(&first).await? { item(world, &first, &text("admission_id")).await? } else { Val::None };
if !head.is_none() && (!equal(world, &head, &conflicted).await?) {
conflicted = head.clone();
return Ok(Flow::Continue);
}
if !head.is_none() {
refusing = Val::tuple([head.clone(), world.get(&exc, "reason").await?]);
refused = world.wait(world.call(&this, "_refuse_head", Args::new([ref_.clone()]).all(&refusing, world).await?).await?).await?;
refusing = Val::None;
if world.is_true(&refused).await? {
return Ok(Flow::Continue);
}
}
}
logging = world.look_up("logging").await?;
refused_check = world.look_up("gateway.session_local_recovery:_refused_check").await?;
world.call(&world.call(&logging, "getLogger", Args::new([text("gateway.session_authority")])).await?, "warning", Args::new([text("Session %s paused: %s"), world.get(&ref_, "session_id").await?, world.call(&refused_check, "__call__", Args::new([exc.clone()])).await?])).await?;
world.call(&this, "_pause", Args::new([ref_.clone(), world.get(&exc, "reason").await?])).await?;
return Ok(Flow::Return(Val::None));
}).await;
}
}
match done_8? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
            if let Err(error_14) = &done_7 {
                let error_14 = error_14.clone();
                if takes(
                    world,
                    &error_14,
                    &Val::tuple([
                        world
                            .look_up("gateway.session_authority:CorruptStoreError")
                            .await?,
                        world
                            .look_up("gateway.session_authority:StoreReplaced")
                            .await?,
                    ]),
                )
                .await?
                {
                    done_7 = block(async {
                        return Err(error_14.clone());
                    })
                    .await;
                } else if takes(
                    world,
                    &error_14,
                    &Val::tuple({
                        let mut all_15 = Vec::new();
                        all_15.push(world.name("builtins:OSError")?);
                        all_15.push(world.look_up("sqlite3:OperationalError").await?);
                        all_15.extend(
                            world
                                .items(
                                    &world
                                        .look_up("gateway.session_authority:STORE_FAILURES")
                                        .await?,
                                )
                                .await?,
                        );
                        all_15
                    }),
                )
                .await?
                {
                    exc = Val::from(error_14.clone());
                    done_7 = block(async {
if world.is_true(&world.call(&this, "_drain_stopping", Args::new([ref_.clone(), live.clone()])).await?).await? {
return Ok(Flow::Return(Val::None));
}
if world.is_true(&call(world, "gateway.session_authority:is_disk_full_error", Args::new([exc.clone()])).await?).await? {
full_disk_retry_max_s = world.look_up("gateway.session_settlement_recovery:_FULL_DISK_RETRY_MAX_S").await?;
next_disk_full_wait = world.look_up("gateway.session_settlement_recovery:_next_disk_full_wait").await?;
disk_backoff = world.call(&next_disk_full_wait, "__call__", Args::new([disk_backoff.clone()])).await?;
logging = world.look_up("logging").await?;
if world.is_true(&disk_full_warned).await? {
world.call(&world.call(&logging, "getLogger", Args::new([text("gateway.session_authority")])).await?, "debug", Args::new([text("Session %s still waiting on a full disk; retrying in %.1fs"), world.get(&ref_, "session_id").await?, disk_backoff.clone()])).await?;
}
else {
disk_full_warned = Val::Bool(true);
world.call(&world.call(&logging, "getLogger", Args::new([text("gateway.session_authority")])).await?, "warning", Args::new([text("Session %s cannot start a turn: the state volume is full; retrying in %.1fs (backing off to %.0fs)"), world.get(&ref_, "session_id").await?, disk_backoff.clone(), full_disk_retry_max_s.clone()])).await?;
}
world.wait(call(world, "asyncio:sleep", Args::new([disk_backoff.clone()])).await?).await?;
return Ok(Flow::Continue);
}
backoff = call(world, "builtins:min", Args::new([call(world, "builtins:max", Args::new([op(world, Op::Mul, &backoff, &Val::Int(2)).await?, world.look_up("gateway.session_authority:_CLAIM_RETRY_MIN_S").await?])).await?, world.look_up("gateway.session_authority:_CLAIM_RETRY_MAX_S").await?])).await?;
logging = world.look_up("logging").await?;
world.call(&world.call(&logging, "getLogger", Args::new([text("gateway.session_authority")])).await?, "warning", Args::new([text("Session %s claim deferred by storage (%r); retrying in %.1fs"), world.get(&ref_, "session_id").await?, exc.clone(), backoff.clone()])).await?;
world.wait(call(world, "asyncio:sleep", Args::new([backoff.clone()])).await?).await?;
return Ok(Flow::Continue);
}).await;
                }
            }
            match done_7? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => continue,
            }
            let [part_16, part_17, part_18] = unpack(
                world,
                &Val::tuple([Val::Float(0.0), Val::Float(0.0), Val::Bool(false)]),
            )
            .await?;
            backoff = part_16;
            disk_backoff = part_17;
            disk_full_warned = part_18;
            if equal(world, &row, &text("held")).await? {
                if world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .look_up("gateway.session_authority:session_queue_hold")
                                    .await?,
                                "holds_head",
                                Args::new([live.clone(), first.clone()]),
                            )
                            .await?,
                    )
                    .await?
                {
                    return Ok(Val::None);
                }
                continue;
            }
            if !equal(world, &row, &text("classic_busy")).await? {
                return Ok(Val::tuple([row.clone(), first.clone()]));
            }
            if world
                .is_true(
                    &world
                        .call(
                            &this,
                            "_drain_stopping",
                            Args::new([ref_.clone(), live.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                return Ok(Val::None);
            }
            world
                .wait(
                    call(
                        world,
                        "asyncio:sleep",
                        Args::new([world
                            .look_up("gateway.session_authority:_CLAIM_RETRY_MIN_S")
                            .await?]),
                    )
                    .await?,
                )
                .await?;
        }
    })
}

/// `gateway.session_authority:SessionAuthority._execute_claimed`
fn session_authority_execute_claimed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ref_ = locals.take("ref");
        let live = locals.take("live");
        let row = locals.take("row");
        let resume = locals.take("resume");
        let execute_finite_admission = world
            .look_up("gateway.session_finite:execute_finite_admission")
            .await?;
        let managedexecutionunknown = world
            .look_up("gateway.session_managed_worker:ManagedExecutionUnknown")
            .await?;
        let review = call(
            world,
            "builtins:getattr",
            Args::new([
                world.get(&live, "review").await?,
                text("_background_review_run"),
                Val::None,
            ]),
        )
        .await?;
        let settled = world.look_up("gateway.session_open:settled").await?;
        let mut done_1 = block(async {
            let done_2 = block(async {
                if !resume.is_none() {
                    let resume_managed = world
                        .look_up("gateway.session_managed_worker:resume_managed")
                        .await?;
                    return Ok(Flow::Return(Val::tuple([
                        world
                            .wait(
                                world
                                    .call(
                                        &resume_managed,
                                        "__call__",
                                        Args::new([
                                            this.clone(),
                                            ref_.clone(),
                                            row.clone(),
                                            resume.clone(),
                                        ]),
                                    )
                                    .await?,
                            )
                            .await?,
                        text("completed"),
                    ])));
                }
                if !review.is_none()
                    && !(world
                        .is_true(
                            &world
                                .call(
                                    &world.get(&review, "request_done").await?,
                                    "is_set",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?)
                {
                    let cancel_background_review_for_live_turn = world
                        .look_up("agent.background_review:cancel_background_review_for_live_turn")
                        .await?;
                    world
                        .wait(
                            call(
                                world,
                                "asyncio:to_thread",
                                Args::new([
                                    cancel_background_review_for_live_turn.clone(),
                                    world.get(&live, "review").await?,
                                ]),
                            )
                            .await?,
                        )
                        .await?;
                }
                world
                    .wait(
                        world
                            .call(&settled, "__call__", Args::new([ref_.clone()]))
                            .await?,
                    )
                    .await?;
                return Ok(Flow::Return(Val::tuple([
                    world
                        .wait(
                            world
                                .call(
                                    &execute_finite_admission,
                                    "__call__",
                                    Args::new([this.clone(), ref_.clone(), row.clone()]),
                                )
                                .await?,
                        )
                        .await?,
                    text("completed"),
                ])));
            })
            .await;
            let end_3 = block(async {
                let scope_4 = world.get(&live, "event_stream.lock").await?;
                enter(world, &scope_4).await?;
                let done_5 = block(async {
                    world
                        .call(
                            &world.get(&this, "executing").await?,
                            "pop",
                            Args::new([world.get(&ref_, "session_id").await?, Val::None]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_4, done_5).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await?;
            match end_3 {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            match done_2? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &managedexecutionunknown).await? {
                done_1 = block(async {
                    let scope_7 = world.get(&live, "event_stream.lock").await?;
                    enter(world, &scope_7).await?;
                    let done_8 = block(async {
                        let new_9 = NewDict::default().done();
                        world
                            .set(&world.get(&live, "event_stream").await?, "execution", new_9)
                            .await?;
                        let new_10 = Val::None;
                        world
                            .set(
                                &world.get(&live, "event_stream").await?,
                                "turn_segments",
                                new_10,
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_7, done_8).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    world
                        .call(
                            &world.get(&this, "pending_stops").await?,
                            "pop",
                            Args::new([world.get(&ref_, "session_id").await?, Val::None]),
                        )
                        .await?;
                    world
                        .call(
                            &world.get(&this, "pending_stop_causes").await?,
                            "pop",
                            Args::new([world.get(&ref_, "session_id").await?, Val::None]),
                        )
                        .await?;
                    world
                        .call(
                            &world.get(&this, "pending_steers").await?,
                            "pop",
                            Args::new([world.get(&ref_, "session_id").await?, Val::None]),
                        )
                        .await?;
                    world
                        .call(
                            &world.get(&this, "adopted").await?,
                            "pop",
                            Args::new([world.get(&ref_, "session_id").await?, Val::None]),
                        )
                        .await?;
                    let settle_unattended_unknown = world
                        .look_up("gateway.session_unattended_unknown:settle_unattended_unknown")
                        .await?;
                    if world
                        .is_true(
                            &world
                                .wait(
                                    world
                                        .call(
                                            &settle_unattended_unknown,
                                            "__call__",
                                            Args::new([this.clone(), ref_.clone()]),
                                        )
                                        .await?,
                                )
                                .await?,
                        )
                        .await?
                    {
                        return Ok(Flow::Return(Val::tuple([
                            Val::None,
                            text("settled_unknown"),
                        ])));
                    }
                    world
                        .call(
                            &this,
                            "_pause",
                            Args::new([ref_.clone(), text("unknown_execution")]),
                        )
                        .await?;
                    return Err(error_6.clone());
                })
                .await;
            } else if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    let logging = world.look_up("logging").await?;
                    world
                        .call(
                            &world
                                .call(
                                    &logging,
                                    "getLogger",
                                    Args::new([text("gateway.session_authority")]),
                                )
                                .await?,
                            "exception",
                            Args::new([
                                text("Admitted turn %s failed"),
                                item(world, &row, &text("admission_id")).await?,
                            ])
                            .with("exc_info", error_6.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::tuple([
                        text("The admitted turn failed."),
                        text("failed"),
                    ])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:SessionAuthority._drain`
fn session_authority_drain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ref_ = locals.take("ref");
        let live = item(
            world,
            &world.get(&this, "sessions").await?,
            &world.get(&ref_, "session_id").await?,
        )
        .await?;
        let mut end_idle_acp_session = Val::None;
        let mut settle_viewer_close = Val::None;
        let mut retire_or_offer_at_idle = Val::None;
        loop {
            let claimed = world
                .wait(
                    world
                        .call(
                            &this,
                            "_claim_with_retry",
                            Args::new([ref_.clone(), live.clone()]),
                        )
                        .await?,
                )
                .await?;
            if claimed.is_none() {
                return Ok(Val::None);
            }
            let [part_1, part_2] = unpack(world, &claimed).await?;
            let row = part_1;
            let first = part_2;
            if matches!(row.clone(), Val::Bool(false)) {
                continue;
            }
            if row.is_none() && !first.is_none() {
                world
                    .call(
                        &this,
                        "_pause",
                        Args::new([ref_.clone(), text("session_busy")]),
                    )
                    .await?;
                return Ok(Val::None);
            }
            world.set(&live, "pause_notified_at", Val::None).await?;
            if row.is_none() {
                end_idle_acp_session = world
                    .look_up("gateway.session_acp_lifecycle:end_idle_acp_session")
                    .await?;
                world
                    .wait(
                        call(
                            world,
                            "gateway.session_authority:tracked_write",
                            Args::new([
                                this.clone(),
                                call(
                                    world,
                                    "gateway.session_authority:partial",
                                    Args::new([
                                        end_idle_acp_session.clone(),
                                        this.clone(),
                                        world.get(&ref_, "session_id").await?,
                                    ]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?;
                if world.is_true(&world.get(&live, "rescan").await?).await? {
                    continue;
                }
                settle_viewer_close = world
                    .look_up("gateway.session_viewer_close:settle_viewer_close")
                    .await?;
                world
                    .wait(
                        world
                            .call(
                                &settle_viewer_close,
                                "__call__",
                                Args::new([this.clone(), world.get(&ref_, "session_id").await?]),
                            )
                            .await?,
                    )
                    .await?;
                if world.is_true(&world.get(&live, "rescan").await?).await? {
                    continue;
                }
                retire_or_offer_at_idle = world
                    .look_up("gateway.session_prompt_suggestion:retire_or_offer_at_idle")
                    .await?;
                world
                    .call(
                        &retire_or_offer_at_idle,
                        "__call__",
                        Args::new([this.clone(), ref_.clone(), live.clone()]),
                    )
                    .await?;
                return Ok(Val::None);
            }
            if !(world
                .is_true(
                    &world
                        .wait(
                            world
                                .call(
                                    &this,
                                    "_run_claimed",
                                    Args::new([ref_.clone(), live.clone(), row.clone()]),
                                )
                                .await?,
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Val::None);
            }
        }
    })
}

/// `gateway.session_authority:SessionAuthority._resolve_settled_waiter`
fn session_authority_resolve_settled_waiter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let admission_id = locals.take("admission_id");
        let response = locals.take("response");
        let adopter = world
            .call(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        this.clone(),
                        text("marker_adopters"),
                        NewDict::default().done(),
                    ]),
                )
                .await?,
                "get",
                Args::new([admission_id.clone()]),
            )
            .await?;
        let mut released = Val::None;
        if !adopter.is_none()
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            adopter.clone(),
                            text("_gateway_active_turn_token"),
                            Val::None,
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            let value_1 = call(world, "asyncio:Event", Args::default()).await?;
            released = value_1.clone();
            world
                .set(&adopter, "_gateway_marker_released", value_1.clone())
                .await?;
        }
        let waiter = world
            .call(
                &world.get(&this, "waiters").await?,
                "pop",
                Args::new([admission_id.clone(), Val::None]),
            )
            .await?;
        if waiter.is_none()
            || world
                .is_true(&world.call(&waiter, "done", Args::default()).await?)
                .await?
        {
            return Ok(Val::None);
        }
        world
            .call(&waiter, "set_result", Args::new([response.clone()]))
            .await?;
        if !released.is_none()
            && !(world
                .is_true(&world.get(&this, "runner._draining").await?)
                .await?
                || world.is_true(&world.get(&this, "retiring").await?).await?)
        {
            let scope_2 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:TimeoutError")?]),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                world
                    .wait(
                        call(
                            world,
                            "asyncio:wait_for",
                            Args::new([
                                world.call(&released, "wait", Args::default()).await?,
                                world
                                    .look_up("gateway.session_authority:_MARKER_RELEASE_WAIT_S")
                                    .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::None)
    })
}

/// `gateway.session_authority:backfill_legacy_session_owners`
fn backfill_legacy_session_owners(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let logging = world.look_up("logging").await?;
        let store_location = world.look_up("persistence_assembly:store_location").await?;
        let stamp = world
            .call(
                &world.get(&store, "sessions").await?,
                "store_owner",
                Args::default(),
            )
            .await?;
        if !world.is_true(&stamp).await? {
            return Ok(Val::Int(0));
        }
        let mut stamped = Val::None;
        let mut done_1 = block(async {
            stamped = world
                .call(
                    &world.get(&store, "sessions").await?,
                    "backfill_session_owners",
                    Args::default().with("stamp", stamp.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .call(
                                    &logging,
                                    "getLogger",
                                    Args::new([text("gateway.session_authority")]),
                                )
                                .await?,
                            "warning",
                            Args::new([
                                text("Legacy session owner backfill failed for %s"),
                                world
                                    .call(
                                        &store_location,
                                        "__call__",
                                        Args::new([world.get(&store, "scope").await?]),
                                    )
                                    .await?,
                            ])
                            .with("exc_info", error_2.clone()),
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
        if world.is_true(&stamped).await? {
            world
                .call(
                    &world
                        .call(
                            &logging,
                            "getLogger",
                            Args::new([text("gateway.session_authority")]),
                        )
                        .await?,
                    "info",
                    Args::new([
                        text("Stamped %d legacy session row(s) with owner profile %r"),
                        stamped.clone(),
                        stamp.clone(),
                    ]),
                )
                .await?;
        }
        Ok(stamped.clone())
    })
}

/// `gateway.session_authority:backfill_compression_created_sources`
fn backfill_compression_created_sources(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let logging = world.look_up("logging").await?;
        let store_location = world.look_up("persistence_assembly:store_location").await?;
        let mut stamped = Val::None;
        let mut done_1 = block(async {
            stamped = world
                .call(
                    &world.get(&store, "lineage").await?,
                    "stamp_legacy_compression_chains",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .call(
                                    &logging,
                                    "getLogger",
                                    Args::new([text("gateway.session_authority")]),
                                )
                                .await?,
                            "warning",
                            Args::new([
                                text("Compression created_source repair failed for %s"),
                                world
                                    .call(
                                        &store_location,
                                        "__call__",
                                        Args::new([world.get(&store, "scope").await?]),
                                    )
                                    .await?,
                            ])
                            .with("exc_info", error_2.clone()),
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
        if world.is_true(&stamped).await? {
            world
                .call(
                    &world
                        .call(
                            &logging,
                            "getLogger",
                            Args::new([text("gateway.session_authority")]),
                        )
                        .await?,
                    "info",
                    Args::new([
                        text("Stamped created_source on %d compressed session row(s)"),
                        stamped.clone(),
                    ]),
                )
                .await?;
        }
        Ok(stamped.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_authority:LiveSession.__post_init__",
        live_session_post_init
    ),
    code!(
        "gateway.session_authority:_log_drain_failure",
        log_drain_failure
    ),
    code!(
        "gateway.session_authority:SessionAuthority.authorize",
        session_authority_authorize
    ),
    code!(
        "gateway.session_authority:SessionAuthority._require_admission_open",
        session_authority_require_admission_open
    ),
    code!(
        "gateway.session_authority:SessionAuthority.logical_owner",
        session_authority_logical_owner
    ),
    code!(
        "gateway.session_authority:SessionAuthority._publish_route",
        session_authority_publish_route
    ),
    code!(
        "gateway.session_authority:SessionAuthority.name_lane",
        session_authority_name_lane
    ),
    code!(
        "gateway.session_authority:SessionAuthority._handle",
        session_authority_handle
    ),
    code!(
        "gateway.session_authority:SessionAuthority.unless_deleted",
        session_authority_unless_deleted
    ),
    code!(
        "gateway.session_authority:SessionAuthority.attach",
        session_authority_attach
    ),
    code!(
        "gateway.session_authority:SessionAuthority._retire_overflowed",
        session_authority_retire_overflowed
    ),
    code!(
        "gateway.session_authority:SessionAuthority.detach",
        session_authority_detach
    ),
    code!(
        "gateway.session_authority:SessionAuthority._schedule_pending_retry",
        session_authority_schedule_pending_retry
    ),
    code!(
        "gateway.session_authority:SessionAuthority._schedule",
        session_authority_schedule
    ),
    code!(
        "gateway.session_authority:SessionAuthority.check_relay_arrival",
        session_authority_check_relay_arrival
    ),
    code!(
        "gateway.session_authority:SessionAuthority.fence_route",
        session_authority_fence_route
    ),
    code!(
        "gateway.session_authority:SessionAuthority._admit_native",
        session_authority_admit_native
    ),
    code!(
        "gateway.session_authority:SessionAuthority._admit_native_write",
        session_authority_admit_native_write
    ),
    code!(
        "gateway.session_authority:SessionAuthority.queued_after_relay_command",
        session_authority_queued_after_relay_command
    ),
    code!(
        "gateway.session_authority:SessionAuthority.take_admission_raw",
        session_authority_take_admission_raw
    ),
    code!(
        "gateway.session_authority:SessionAuthority._admitted",
        session_authority_admitted
    ),
    code!(
        "gateway.session_authority:SessionAuthority.submit",
        session_authority_submit
    ),
    code!(
        "gateway.session_authority:SessionAuthority._submit",
        session_authority_submit_2
    ),
    code!(
        "gateway.session_authority:SessionAuthority.cancel_or_claimed",
        session_authority_cancel_or_claimed
    ),
    code!(
        "gateway.session_authority:SessionAuthority._settle_cancelled",
        session_authority_settle_cancelled
    ),
    code!(
        "gateway.session_authority:SessionAuthority.resolve_unknown_as_owner",
        session_authority_resolve_unknown_as_owner
    ),
    code!(
        "gateway.session_authority:SessionAuthority._resolved_unknown",
        session_authority_resolved_unknown
    ),
    code!(
        "gateway.session_authority:SessionAuthority.interrupt",
        session_authority_interrupt
    ),
    code!(
        "gateway.session_authority:SessionAuthority._classic_turn_holds",
        session_authority_classic_turn_holds
    ),
    code!(
        "gateway.session_authority:SessionAuthority.adopt_agent",
        session_authority_adopt_agent
    ),
    code!(
        "gateway.session_authority:SessionAuthority.check_approval_generation",
        session_authority_check_approval_generation
    ),
    code!(
        "gateway.session_authority:SessionAuthority.with_running_generation",
        session_authority_with_running_generation
    ),
    code!(
        "gateway.session_authority:SessionAuthority.with_running_generation_async",
        session_authority_with_running_generation_async
    ),
    code!(
        "gateway.session_authority:SessionAuthority.publish_execution",
        session_authority_publish_execution
    ),
    code!(
        "gateway.session_authority:SessionAuthority.respond",
        session_authority_respond
    ),
    code!(
        "gateway.session_authority:SessionAuthority._claim_next",
        session_authority_claim_next
    ),
    code!(
        "gateway.session_authority:SessionAuthority._stamp_claim",
        session_authority_stamp_claim
    ),
    code!(
        "gateway.session_authority:SessionAuthority._claim_with_retry",
        session_authority_claim_with_retry
    ),
    code!(
        "gateway.session_authority:SessionAuthority._execute_claimed",
        session_authority_execute_claimed
    ),
    code!(
        "gateway.session_authority:SessionAuthority._drain",
        session_authority_drain
    ),
    code!(
        "gateway.session_authority:SessionAuthority._resolve_settled_waiter",
        session_authority_resolve_settled_waiter
    ),
    code!(
        "gateway.session_authority:backfill_legacy_session_owners",
        backfill_legacy_session_owners
    ),
    code!(
        "gateway.session_authority:backfill_compression_created_sources",
        backfill_compression_created_sources
    ),
];
