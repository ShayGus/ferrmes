//! `gateway.session_queued_controls` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_queued_controls:_interactive`
fn interactive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        let sources = world.get(&authority, "launch_sources").await?;
        let mut source = world
            .call(
                &sources,
                "get",
                Args::new([
                    session_id.clone(),
                    world
                        .look_up("gateway.session_queued_controls:_UNREAD")
                        .await?,
                ]),
            )
            .await?;
        if is_same(
            &source,
            &world
                .look_up("gateway.session_queued_controls:_UNREAD")
                .await?,
        ) {
            let found = world
                .call(
                    &world
                        .get(
                            &call(
                                world,
                                "gateway.session_queued_controls:authority_persistence",
                                Args::new([authority.clone()]),
                            )
                            .await?,
                            "sessions",
                        )
                        .await?,
                    "list_row",
                    Args::new([session_id.clone()]),
                )
                .await?;
            if found.is_none() {
                return Ok(Val::Bool(false));
            }
            source = world.get(&found, "source").await?;
            if equal(world, &source, &text("local")).await? {
                let mut done_1 = block(async {
source = world.call(&world.get(&world.call(&world.get(&call(world, "gateway.session_queued_controls:authority_persistence", Args::new([authority.clone()])).await?, "bindings").await?, "receipt", Args::new([session_id.clone()])).await?, "policy").await?, "get", Args::new([text("source")])).await?;
Ok(Flow::Next)
}).await;
                if let Err(error_2) = &done_1 {
                    let error_2 = error_2.clone();
                    if takes(
                        world,
                        &error_2,
                        &world
                            .look_up("gateway.session_queued_controls:AuthorityRefusal")
                            .await?,
                    )
                    .await?
                    {
                        done_1 = block(async {
                            return Ok(Flow::Return(Val::Bool(false)));
                        })
                        .await;
                    }
                }
                match done_1? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => {}
                }
            }
            put_item(world, &sources, &session_id, source.clone()).await?;
        }
        Ok(Val::Bool(
            contains(
                world,
                &world
                    .look_up("gateway.session_queued_controls:_INTERACTIVE_SOURCES")
                    .await?,
                &source,
            )
            .await?,
        ))
    })
}

/// `gateway.session_queued_controls:queued_controls`
fn queued_controls(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let row = locals.take("row");
        let payload = {
            let first_1 = world
                .call(&row, "get", Args::new([text("payload")]))
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let text_ = world
            .call(&payload, "get", Args::new([text("text")]))
            .await?;
        let cli = world
            .call(
                &payload,
                "get",
                Args::new([text("cli_turn_v1"), NewDict::default().done()]),
            )
            .await?;
        if (!equal(
            world,
            &world.call(&row, "get", Args::new([text("status")])).await?,
            &text("queued"),
        )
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
                            &world
                                .look_up("gateway.session_queued_controls:_TEXT_ONLY")
                                .await?,
                        )
                        .await?,
                        &set(world, vec![text("cli_turn_v1")]).await?,
                    )
                    .await?,
                )
                .await?
            || (!contains(
                world,
                &Val::tuple([NewDict::default().done(), {
                    let new_2 = NewDict::default();
                    new_2.put(text("clarify_batch"), Val::Bool(true));
                    new_2.done()
                }]),
                &cli,
            )
            .await?)
            || !(world
                .is_instance(&text_, &world.name("builtins:str")?)
                .await?)
            || !(world
                .is_true(&world.call(&text_, "strip", Args::default()).await?)
                .await?)
            || (equal(
                world,
                &world
                    .call(
                        &{
                            let first_3 = world
                                .call(&payload, "get", Args::new([text("display_v1")]))
                                .await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("kind")]),
                    )
                    .await?,
                &text("hidden"),
            )
            .await?)
            || !(world
                .is_true(
                    &call(
                        world,
                        "gateway.session_queued_controls:_interactive",
                        Args::new([
                            authority.clone(),
                            item(world, &row, &text("target_session_id")).await?,
                        ]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(list(vec![]));
        }
        if world
            .is_true(
                &world
                    .call(
                        &{
                            let first_4 = world
                                .call(&payload, "get", Args::new([text("display_v1")]))
                                .await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("reply_to")]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(list(vec![text("replace")]));
        }
        Ok(list(vec![text("steer"), text("replace")]))
    })
}

/// `gateway.session_queued_controls:pending_rows`
fn pending_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let ref_ = locals.take("ref");
        let admission_row = world
            .look_up("gateway.session_authority:admission_row")
            .await?;
        let mut pending = world
            .call(&authority, "_pending_rows", Args::new([ref_.clone()]))
            .await?;
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &pending).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let row_2 = thing_4;
                if (equal(
                    world,
                    &item(world, &row_2, &text("status")).await?,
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
            let project_held_turns = world
                .look_up("gateway.session_detached_workers:project_held_turns")
                .await?;
            let read_hold_slots = world
                .look_up("gateway.session_detached_workers:read_hold_slots")
                .await?;
            let holds = world
                .call(&read_hold_slots, "__call__", Args::new([authority.clone()]))
                .await?;
            pending = world
                .call(&authority, "_pending_rows", Args::new([ref_.clone()]))
                .await?;
            world
                .call(
                    &project_held_turns,
                    "__call__",
                    Args::new([holds.clone(), ref_.clone(), pending.clone()]),
                )
                .await?;
        }
        let rows = {
            let new_5 = NewDict::default();
            let mut each_6 = Each::of(world, &pending).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let row_2 = thing_7;
                new_5.put(
                    item(world, &row_2, &text("admission_id")).await?,
                    row_2.clone(),
                );
            }
            new_5.done()
        };
        let live = world
            .call(
                &world.get(&authority, "sessions").await?,
                "get",
                Args::new([world.get(&ref_, "session_id").await?]),
            )
            .await?;
        let mut transfer_ids = Val::None;
        if !live.is_none() {
            let scope_8 = world.get(&live, "event_stream.lock").await?;
            enter(world, &scope_8).await?;
            let done_9 = block(async {
                let entry = world
                    .call(
                        &world.get(&authority, "steer_transfers").await?,
                        "get",
                        Args::new([world.get(&ref_, "session_id").await?]),
                    )
                    .await?;
                transfer_ids = if !entry.is_none() {
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([item(world, &entry, &Val::Int(1)).await?]),
                    )
                    .await?
                } else {
                    Val::tuple([])
                };
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_8, done_9).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        } else {
            let entry = world
                .call(
                    &world.get(&authority, "steer_transfers").await?,
                    "get",
                    Args::new([world.get(&ref_, "session_id").await?]),
                )
                .await?;
            transfer_ids = if !entry.is_none() {
                call(
                    world,
                    "builtins:tuple",
                    Args::new([item(world, &entry, &Val::Int(1)).await?]),
                )
                .await?
            } else {
                Val::tuple([])
            };
        }
        let mut each_10 = Each::of(world, &transfer_ids).await?;
        while let Some(thing_11) = each_10.next(world).await? {
            let admission_id = thing_11;
            let row = world
                .call(
                    &world
                        .get(
                            &call(
                                world,
                                "gateway.session_queued_controls:authority_persistence",
                                Args::new([authority.clone()]),
                            )
                            .await?,
                            "admissions",
                        )
                        .await?,
                    "get",
                    Args::default().with("admission_id", admission_id.clone()),
                )
                .await?;
            if !row.is_none()
                && (equal(world, &world.get(&row, "status").await?, &text("terminal")).await?)
                && (equal(
                    world,
                    &world.get(&row, "outcome").await?,
                    &world
                        .look_up("gateway.session_queued_controls:STEERING")
                        .await?,
                )
                .await?)
            {
                put_item(
                    world,
                    &rows,
                    &admission_id,
                    world
                        .call(&admission_row, "__call__", Args::new([row.clone()]))
                        .await?,
                )
                .await?;
            }
        }
        let queue_order = world
            .look_up("gateway.session_queue_hold:queue_order")
            .await?;
        call(
            world,
            "builtins:sorted",
            Args::new([world.call(&rows, "values", Args::default()).await?])
                .with("key", queue_order.clone()),
        )
        .await
    })
}

/// `gateway.session_queued_controls:steer_transfers`
fn steer_transfers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let entry = world
            .call(
                &world.get(&authority, "steer_transfers").await?,
                "get",
                Args::new([session_id.clone()]),
            )
            .await?;
        if entry.is_none()
            || (!equal(
                world,
                &item(world, &entry, &Val::Int(0)).await?,
                &generation,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &world.get(&authority, "adopted").await?,
                    "get",
                    Args::new([session_id.clone(), Val::tuple([Val::None, Val::None])]),
                )
                .await?,
        )
        .await?;
        let adopted_generation = part_1;
        let agent = part_2;
        let withdraw = if equal(world, &adopted_generation, &generation).await? {
            call(
                world,
                "builtins:getattr",
                Args::new([agent.clone(), text("withdraw_steer"), Val::None]),
            )
            .await?
        } else {
            Val::None
        };
        let mut each_3 = Each::of(
            world,
            &world
                .call(
                    &item(world, &entry, &Val::Int(1)).await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let admission_id = part_5;
            let delivered = part_6;
            if world.is_true(&delivered).await?
                && world
                    .is_true(
                        &call(world, "builtins:callable", Args::new([withdraw.clone()])).await?,
                    )
                    .await?
                && world
                    .is_true(
                        &world
                            .call(&withdraw, "__call__", Args::new([admission_id.clone()]))
                            .await?,
                    )
                    .await?
            {
                let new_7 = Val::Bool(false);
                put_item(
                    world,
                    &item(world, &entry, &Val::Int(1)).await?,
                    &admission_id,
                    new_7,
                )
                .await?;
            }
        }
        call(
            world,
            "builtins:dict",
            Args::new([item(world, &entry, &Val::Int(1)).await?]),
        )
        .await
    })
}

/// `gateway.session_queued_controls:_register`
fn register(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let admission_id = locals.take("admission_id");
        let mut entry = world
            .call(
                &world.get(&authority, "steer_transfers").await?,
                "get",
                Args::new([session_id.clone()]),
            )
            .await?;
        if entry.is_none()
            || (!equal(
                world,
                &item(world, &entry, &Val::Int(0)).await?,
                &generation,
            )
            .await?)
        {
            let value_1 = Val::tuple([generation.clone(), NewDict::default().done()]);
            entry = value_1.clone();
            let new_2 = value_1.clone();
            put_item(
                world,
                &world.get(&authority, "steer_transfers").await?,
                &session_id,
                new_2,
            )
            .await?;
        }
        world
            .call(
                &item(world, &entry, &Val::Int(1)).await?,
                "setdefault",
                Args::new([admission_id.clone(), Val::Bool(false)]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_queued_controls:_unregister`
fn unregister(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let admission_id = locals.take("admission_id");
        let entry = world
            .call(
                &world.get(&authority, "steer_transfers").await?,
                "get",
                Args::new([session_id.clone()]),
            )
            .await?;
        if !entry.is_none()
            && (equal(
                world,
                &item(world, &entry, &Val::Int(0)).await?,
                &generation,
            )
            .await?)
            && matches!(
                world
                    .call(
                        &item(world, &entry, &Val::Int(1)).await?,
                        "get",
                        Args::new([admission_id.clone()])
                    )
                    .await?,
                Val::Bool(false)
            )
        {
            remove_item(
                world,
                &item(world, &entry, &Val::Int(1)).await?,
                &admission_id,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_queued_controls:replace_queued`
fn replace_queued(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let ref_ = locals.take("ref");
        let params = locals.take("params");
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([
                world.get(&connection, "authority").await?,
                world.get(&connection, "actor").await?,
                item(world, &params, &text("admission_id")).await?,
            ]),
        )
        .await?;
        let authority = part_1;
        let actor = part_2;
        let old_id = part_3;
        let request_params = {
            let new_4 = NewDict::default();
            let mut each_5 =
                Each::of(world, &world.call(&params, "items", Args::default()).await?).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let [part_7, part_8] = unpack(world, &thing_6).await?;
                let key = part_7;
                let value = part_8;
                if !(!equal(world, &key, &text("admission_id")).await?) {
                    continue;
                }
                new_4.put(key.clone(), value.clone());
            }
            new_4.done()
        };
        let mut request = world
            .call(
                &connection,
                "submission",
                Args::new([ref_.clone(), request_params.clone()])
                    .with("use_staged_images", Val::Bool(false)),
            )
            .await?;
        let [part_9, part_10] = unpack(
            world,
            &world
                .wait(
                    call(
                        world,
                        "gateway.session_queued_controls:_queued",
                        Args::new([connection.clone(), ref_.clone(), old_id.clone()]),
                    )
                    .await?,
                )
                .await?,
        )
        .await?;
        let receipt = part_9;
        let row = part_10;
        let committed_reply = world
            .call(
                &{
                    let first_11 = world
                        .call(
                            &{
                                let first_12 = world
                                    .call(&row, "get", Args::new([text("payload")]))
                                    .await?;
                                if world.is_true(&first_12).await? {
                                    first_12
                                } else {
                                    NewDict::default().done()
                                }
                            },
                            "get",
                            Args::new([text("display_v1")]),
                        )
                        .await?;
                    if world.is_true(&first_11).await? {
                        first_11
                    } else {
                        NewDict::default().done()
                    }
                },
                "get",
                Args::new([text("reply_to")]),
            )
            .await?;
        if world.is_true(&committed_reply).await? {
            world
                .call(
                    &request_params,
                    "setdefault",
                    Args::new([text("reply_to"), committed_reply.clone()]),
                )
                .await?;
        }
        if world
            .is_true(
                &world
                    .call(
                        &{
                            let first_13 = world
                                .call(
                                    &item(world, &row, &text("payload")).await?,
                                    "get",
                                    Args::new([text("cli_turn_v1")]),
                                )
                                .await?;
                            if world.is_true(&first_13).await? {
                                first_13
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("clarify_batch")]),
                    )
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &request_params,
                    "setdefault",
                    Args::new([text("clarify_batch"), Val::Bool(true)]),
                )
                .await?;
        }
        if world.is_true(&committed_reply).await?
            || (contains(world, &request_params, &text("clarify_batch")).await?)
        {
            request = world
                .call(
                    &connection,
                    "submission",
                    Args::new([ref_.clone(), request_params.clone()])
                        .with("use_staged_images", Val::Bool(false)),
                )
                .await?;
        }
        let store = call(
            world,
            "gateway.session_queued_controls:authority_persistence",
            Args::new([authority.clone()]),
        )
        .await?;
        let replacement = world
            .wait(
                call(
                    world,
                    "asyncio:to_thread",
                    Args::new([world.get(&store, "admissions.find").await?])
                        .with("principal_id", world.get(&actor, "subject").await?)
                        .with("session_id", world.get(&ref_, "session_id").await?)
                        .with("request_id", world.get(&request, "request_id").await?),
                )
                .await?,
            )
            .await?;
        if replacement.is_none() {
            if !equal(
                world,
                &world.get(&receipt, "status").await?,
                &text("queued"),
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_queued_controls:AuthorityRefusal",
                        Args::new([text("admission_started")]),
                    )
                    .await?,
                )
                .await);
            }
            if !contains(
                world,
                &call(
                    world,
                    "gateway.session_queued_controls:queued_controls",
                    Args::new([authority.clone(), row.clone()]),
                )
                .await?,
                &text("replace"),
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_queued_controls:AuthorityRefusal",
                        Args::new([text("unsupported_control")]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .call(
                    &world.get(&authority, "cancel_obligations").await?,
                    "add",
                    Args::new([old_id.clone()]),
                )
                .await?;
            let reserve = world.look_up("gateway.session_queue_hold:reserve").await?;
            world
                .call(
                    &reserve,
                    "__call__",
                    Args::new([
                        authority.clone(),
                        ref_.clone(),
                        old_id.clone(),
                        world.get(&request, "request_id").await?,
                        world.get(&actor, "subject").await?,
                    ])
                    .with(
                        "old_request_id",
                        item(world, &row, &text("request_id")).await?,
                    ),
                )
                .await?;
        } else if !equal(
            world,
            &Val::tuple([
                world.get(&receipt, "status").await?,
                world.get(&receipt, "outcome").await?,
            ]),
            &Val::tuple([text("terminal"), text("cancelled")]),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_queued_controls:AuthorityRefusal",
                    Args::new([text("admission_conflict")]),
                )
                .await?,
            )
            .await);
        }
        let mut admitted = Val::None;
        let mut done_14 = block(async {
            admitted = world
                .wait(
                    world
                        .call(
                            &authority,
                            "submit",
                            Args::new([actor.clone(), request.clone()])
                                .with(
                                    "queue_while_restarting",
                                    Val::Bool(matches!(
                                        world.get(&connection, "_operator").await?,
                                        Val::Bool(true)
                                    )),
                                )
                                .with(
                                    "replaces",
                                    call(
                                        world,
                                        "gateway.session_queued_controls:QueuedReplacement",
                                        Args::new([old_id.clone()]),
                                    )
                                    .await?,
                                ),
                        )
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_15) = &done_14 {
            let error_15 = error_15.clone();
            if takes(world, &error_15, &world.name("builtins:Exception")?).await? {
                done_14 = block(async {
                    let retire = world.look_up("gateway.session_queue_hold:retire").await?;
                    world
                        .call(
                            &retire,
                            "__call__",
                            Args::new([
                                authority.clone(),
                                ref_.clone(),
                                world.get(&request, "request_id").await?,
                            ]),
                        )
                        .await?;
                    return Err(error_15.clone());
                })
                .await;
            }
        }
        let end_16 = block(async {
            let old = world
                .call(
                    &world.get(&store, "admissions").await?,
                    "get",
                    Args::default().with("admission_id", old_id.clone()),
                )
                .await?;
            if (contains(
                world,
                &world.get(&authority, "cancel_obligations").await?,
                &old_id,
            )
            .await?)
                && (equal(
                    world,
                    &Val::tuple([
                        world.get(&old, "status").await?,
                        world.get(&old, "outcome").await?,
                    ]),
                    &Val::tuple([text("terminal"), text("cancelled")]),
                )
                .await?)
            {
                world
                    .call(
                        &authority,
                        "_settle_cancelled",
                        Args::new([ref_.clone(), old_id.clone()]),
                    )
                    .await?;
            } else if equal(world, &world.get(&old, "status").await?, &text("queued")).await? {
                world
                    .call(
                        &world.get(&authority, "cancel_obligations").await?,
                        "discard",
                        Args::new([old_id.clone()]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_16 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_14? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let release_admission_media = world
            .look_up("gateway.session_ingress_media:release_admission_media")
            .await?;
        world
            .wait(
                call(
                    world,
                    "asyncio:to_thread",
                    Args::new([
                        release_admission_media.clone(),
                        store.clone(),
                        old_id.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
        call(
            world,
            "gateway.session_queued_controls:asdict",
            Args::new([admitted.clone()]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("gateway.session_queued_controls:_interactive", interactive),
    code!(
        "gateway.session_queued_controls:queued_controls",
        queued_controls
    ),
    code!("gateway.session_queued_controls:pending_rows", pending_rows),
    code!(
        "gateway.session_queued_controls:steer_transfers",
        steer_transfers
    ),
    code!("gateway.session_queued_controls:_register", register),
    code!("gateway.session_queued_controls:_unregister", unregister),
    code!(
        "gateway.session_queued_controls:replace_queued",
        replace_queued
    ),
];
