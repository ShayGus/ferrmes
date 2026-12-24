//! `persistence.sqlite.workers.executions` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.workers.executions:_key_set`
fn key_set(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let keys = locals.take("keys");
        let allowed = locals.take("allowed");
        let required = locals.take("required");
        if world
            .is_true(
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([keys.clone()])).await?,
                    &allowed,
                )
                .await?,
            )
            .await?
            || world
                .is_true(
                    &op(
                        world,
                        Op::Sub,
                        &required,
                        &call(world, "builtins:set", Args::new([keys.clone()])).await?,
                    )
                    .await?,
                )
                .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers.executions:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:_record`
fn record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let public = locals.take("public");
        call(
            world,
            "persistence.sqlite.workers.executions:WorkerExecutionRecord",
            Args::default()
                .with(
                    "execution_id",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:WorkerExecutionId",
                        Args::new([item(world, &public, &text("execution_id")).await?]),
                    )
                    .await?,
                )
                .with(
                    "session_id",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:SessionId",
                        Args::new([item(world, &public, &text("session_id")).await?]),
                    )
                    .await?,
                )
                .with(
                    "kind",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:WorkerKind",
                        Args::new([item(world, &public, &text("kind")).await?]),
                    )
                    .await?,
                )
                .with(
                    "owner_epoch",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:AuthorityEpoch",
                        Args::new([item(world, &public, &text("owner_epoch")).await?]),
                    )
                    .await?,
                )
                .with(
                    "generation",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:ExecutionGeneration",
                        Args::new([item(world, &public, &text("generation")).await?]),
                    )
                    .await?,
                )
                .with(
                    "status",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:WorkerStatus",
                        Args::new([item(world, &public, &text("status")).await?]),
                    )
                    .await?,
                )
                .with(
                    "last_sequence",
                    item(world, &public, &text("last_sequence")).await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:_messages`
fn messages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &messages).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let message = thing_3;
                all_1.push(
                    if world
                        .is_instance(
                            &message,
                            &world
                                .look_up("persistence.sqlite.workers.executions:Mapping")
                                .await?,
                        )
                        .await?
                    {
                        call(world, "builtins:dict", Args::new([message.clone()])).await?
                    } else {
                        message.clone()
                    },
                );
            }
            all_1
        }))
    })
}

/// `persistence.sqlite.workers.executions:_annotations`
fn annotations(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let result = locals.take("result");
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 =
                    Each::of(world, &item(world, &result, &text("annotations")).await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let annotation = thing_3;
                    all_1.push(
                        world
                            .call(
                                &world
                                    .look_up("persistence.sqlite.workers.executions:RowAnnotation")
                                    .await?,
                                "from_wire",
                                Args::new([annotation.clone()]),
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

/// `persistence.sqlite.workers.executions:_tool_dispatch`
fn tool_dispatch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        call(
            world,
            "persistence.sqlite.workers.executions:WorkerToolDispatch",
            Args::default()
                .with(
                    "execution_id",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:WorkerExecutionId",
                        Args::new([item(world, &row, &text("execution_id")).await?]),
                    )
                    .await?,
                )
                .with(
                    "session_id",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:SessionId",
                        Args::new([item(world, &row, &text("session_id")).await?]),
                    )
                    .await?,
                )
                .with(
                    "generation",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:ExecutionGeneration",
                        Args::new([item(world, &row, &text("generation")).await?]),
                    )
                    .await?,
                )
                .with("sequence", item(world, &row, &text("sequence")).await?)
                .with(
                    "tool_call_id",
                    item(world, &row, &text("tool_call_id")).await?,
                )
                .with("tool_name", item(world, &row, &text("tool_name")).await?)
                .with(
                    "dispatched_at",
                    item(world, &row, &text("dispatched_at")).await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.__init__`
fn sqlite_worker_execution_repository_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = locals.take("store");
        world.set(&this, "_store", store.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository._persist`
fn sqlite_worker_execution_repository_persist(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let operation = locals.take("operation");
        let payload = locals.take("payload");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let scope_1 = call(
            world,
            "persistence.sqlite.workers.executions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.workers.executions:mutate_worker_execution",
                    Args::new([world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?])
                    .with("epoch", epoch.clone())
                    .with("execution_id", execution_id.clone())
                    .with("session_id", session_id.clone())
                    .with("generation", generation.clone())
                    .with("sequence", sequence.clone())
                    .with("operation", operation.clone())
                    .with("payload", payload.clone()),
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

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository._value`
fn sqlite_worker_execution_repository_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let operation = locals.take("operation");
        let payload = locals.take("payload");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        item(
            world,
            &world
                .call(
                    &this,
                    "_persist",
                    Args::new([operation.clone(), payload.clone()])
                        .with("epoch", epoch.clone())
                        .with("execution_id", execution_id.clone())
                        .with("session_id", session_id.clone())
                        .with("generation", generation.clone())
                        .with("sequence", sequence.clone()),
                )
                .await?,
            &text("value"),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository._receipt`
fn sqlite_worker_execution_repository_receipt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let operation = locals.take("operation");
        let payload = locals.take("payload");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let worker_pid = locals.take("worker_pid");
        let worker_birth = locals.take("worker_birth");
        let owner_started_at = locals.take("owner_started_at");
        let probe_refused = locals.take("probe_refused");
        let scope_1 = call(
            world,
            "persistence.sqlite.workers.executions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.workers.executions:_gateway")
                            .await?,
                        "persist_worker_delegation",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with("execution_id", execution_id.clone())
                        .with("session_id", session_id.clone())
                        .with("generation", generation.clone())
                        .with("sequence", sequence.clone())
                        .with("operation", operation.clone())
                        .with("payload", payload.clone())
                        .with("worker_pid", worker_pid.clone())
                        .with("worker_birth", worker_birth.clone())
                        .with("owner_started_at", owner_started_at.clone())
                        .with("probe_refused", probe_refused.clone()),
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

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository._ledger`
fn sqlite_worker_execution_repository_ledger(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let operation = locals.take("operation");
        let payload = locals.take("payload");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let worker_pid = locals.take("worker_pid");
        let worker_birth = locals.take("worker_birth");
        let owner_started_at = locals.take("owner_started_at");
        let probe_refused = locals.take("probe_refused");
        item(
            world,
            &world
                .call(
                    &this,
                    "_receipt",
                    Args::default()
                        .with("operation", operation.clone())
                        .with("payload", payload.clone())
                        .with("epoch", epoch.clone())
                        .with("execution_id", execution_id.clone())
                        .with("session_id", session_id.clone())
                        .with("generation", generation.clone())
                        .with("sequence", sequence.clone())
                        .with("worker_pid", worker_pid.clone())
                        .with("worker_birth", worker_birth.clone())
                        .with("owner_started_at", owner_started_at.clone())
                        .with("probe_refused", probe_refused.clone()),
                )
                .await?,
            &text("value"),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.detached_reservations`
fn sqlite_worker_execution_repository_detached_reservations(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let read_detached_reservations = world
            .look_up("persistence.sqlite.workers._runtime_workers:read_detached_reservations")
            .await?;
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut reservations = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.workers.executions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world
                .call(&holder, "transcript_read_snapshot", Args::default())
                .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let consistent = entered_5;
                let scope_6 = world.call(&holder, "_read_ctx", Args::default()).await?;
                let entered_8 = enter(world, &scope_6).await?;
                let done_7 = block(async {
                    let conn = entered_8;
                    reservations = world
                        .call(
                            &read_detached_reservations,
                            "__call__",
                            Args::new([conn.clone(), epoch.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_6, done_7).await?;
                if !(world
                    .is_true(&world.call(&consistent, "__call__", Args::default()).await?)
                    .await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.workers.executions:AuthorityRefusal",
                            Args::new([text("storage_unavailable")]),
                        )
                        .await?,
                    )
                    .await);
                }
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_3, done_4).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(reservations.clone())
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.detached_holds`
fn sqlite_worker_execution_repository_detached_holds(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let read_detached_holds = world
            .look_up("persistence.sqlite.workers._runtime_workers:read_detached_holds")
            .await?;
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut holds = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.workers.executions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world
                .call(&holder, "transcript_read_snapshot", Args::default())
                .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let consistent = entered_5;
                let scope_6 = world.call(&holder, "_read_ctx", Args::default()).await?;
                let entered_8 = enter(world, &scope_6).await?;
                let done_7 = block(async {
                    let conn = entered_8;
                    holds = world
                        .call(
                            &read_detached_holds,
                            "__call__",
                            Args::new([conn.clone(), epoch.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_6, done_7).await?;
                if !(world
                    .is_true(&world.call(&consistent, "__call__", Args::default()).await?)
                    .await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.workers.executions:AuthorityRefusal",
                            Args::new([text("storage_unavailable")]),
                        )
                        .await?,
                    )
                    .await);
                }
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_3, done_4).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(holds.clone())
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.recheck_detached_hold`
fn sqlite_worker_execution_repository_recheck_detached_hold(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let recheck_detached_hold = world
            .look_up("persistence.sqlite.workers._runtime_workers:recheck_detached_hold")
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.workers.executions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &recheck_detached_hold,
                        "__call__",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with("execution_id", execution_id.clone()),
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

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.record_hold_stop`
fn sqlite_worker_execution_repository_record_hold_stop(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let generation = locals.take("generation");
        let record_hold_stop = world
            .look_up("persistence.sqlite.workers._runtime_workers:record_hold_stop")
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.workers.executions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &record_hold_stop,
                        "__call__",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with("execution_id", execution_id.clone())
                        .with("generation", generation.clone()),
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

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.register`
fn sqlite_worker_execution_repository_register(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let kind = locals.take("kind");
        let adoption_secret = locals.take("adoption_secret");
        let require_idle = locals.take("require_idle");
        let register_worker_execution = world
            .look_up("persistence.sqlite.workers._executions:register_worker_execution")
            .await?;
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.workers.executions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            row = world
                .call(
                    &register_worker_execution,
                    "__call__",
                    Args::new([world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?])
                    .with("epoch", epoch.clone())
                    .with("execution_id", execution_id.clone())
                    .with("session_id", session_id.clone())
                    .with("generation", generation.clone())
                    .with(
                        "kind",
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([kind.clone(), text("value"), kind.clone()]),
                        )
                        .await?,
                    )
                    .with("adoption_secret", adoption_secret.clone())
                    .with("require_idle", require_idle.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.workers.executions:_record",
            Args::new([row.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.adopt`
fn sqlite_worker_execution_repository_adopt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let adoption_secret = locals.take("adoption_secret");
        let adopt_worker_execution = world
            .look_up("persistence.sqlite.workers._executions:adopt_worker_execution")
            .await?;
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.workers.executions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            row = world
                .call(
                    &adopt_worker_execution,
                    "__call__",
                    Args::new([world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?])
                    .with("epoch", epoch.clone())
                    .with("execution_id", execution_id.clone())
                    .with("session_id", session_id.clone())
                    .with("generation", generation.clone())
                    .with("adoption_secret", adoption_secret.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.workers.executions:_record",
            Args::new([row.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.reserve_for_admission`
fn sqlite_worker_execution_repository_reserve_for_admission(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let admission_id = locals.take("admission_id");
        let principal_id = locals.take("principal_id");
        let profile_id = locals.take("profile_id");
        let pid = locals.take("pid");
        let birth = locals.take("birth");
        let secret = locals.take("secret");
        let owner = locals.take("owner");
        let worker_subject = locals.take("worker_subject");
        let detach_socket = locals.take("detach_socket");
        let mut scope = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.workers.executions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            scope = world
                .call(
                    &world
                        .look_up("persistence.sqlite.workers.executions:_gateway")
                        .await?,
                    "reserve_admission_worker",
                    Args::new([world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?])
                    .with("epoch", epoch.clone())
                    .with("admission_id", admission_id.clone())
                    .with("principal_id", principal_id.clone())
                    .with("profile_id", profile_id.clone())
                    .with("pid", pid.clone())
                    .with("birth", birth.clone())
                    .with("secret", secret.clone())
                    .with("rule", owner.clone())
                    .with("worker_subject", worker_subject.clone())
                    .with("detach_socket", detach_socket.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.workers.executions:AdmissionWorkerScope",
            Args::default()
                .with(
                    "profile_id",
                    item(world, &scope, &text("profile_id")).await?,
                )
                .with(
                    "session_id",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:SessionId",
                        Args::new([item(world, &scope, &text("session_id")).await?]),
                    )
                    .await?,
                )
                .with(
                    "execution_id",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:WorkerExecutionId",
                        Args::new([item(world, &scope, &text("execution_id")).await?]),
                    )
                    .await?,
                )
                .with(
                    "generation",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:ExecutionGeneration",
                        Args::new([item(world, &scope, &text("generation")).await?]),
                    )
                    .await?,
                )
                .with("pid", item(world, &scope, &text("pid")).await?)
                .with("birth", item(world, &scope, &text("birth")).await?)
                .with("secret", item(world, &scope, &text("secret")).await?)
                .with(
                    "epoch",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:AuthorityEpoch",
                        Args::new([item(world, &scope, &text("epoch")).await?]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.lose_reservation`
fn sqlite_worker_execution_repository_lose_reservation(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let admission_id = locals.take("admission_id");
        let execution_id = locals.take("execution_id");
        let generation = locals.take("generation");
        let require_exit = locals.take("require_exit");
        let stop_generation = locals.take("stop_generation");
        let scope_1 = call(
            world,
            "persistence.sqlite.workers.executions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite.workers.executions:_gateway")
                        .await?,
                    "lose_admission_worker",
                    Args::new([
                        world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?,
                        {
                            let new_3 = NewDict::default();
                            new_3.put(text("admission_id"), admission_id.clone());
                            new_3.done()
                        },
                        {
                            let new_4 = NewDict::default();
                            new_4.put(text("epoch"), epoch.clone());
                            new_4.put(text("execution_id"), execution_id.clone());
                            new_4.put(text("generation"), generation.clone());
                            new_4.put(text("require_exit"), require_exit.clone());
                            new_4.put(text("stop_generation"), stop_generation.clone());
                            new_4.done()
                        },
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.reserve_child`
fn sqlite_worker_execution_repository_reserve_child(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let secret = locals.take("secret");
        let profile_id = locals.take("profile_id");
        let pid = locals.take("pid");
        let birth = locals.take("birth");
        let principal = locals.take("principal");
        let max_concurrent_children = locals.take("max_concurrent_children");
        let max_spawn_depth = locals.take("max_spawn_depth");
        let refused = locals.take("refused");
        let refusals = world
            .look_up("persistence.sqlite.authority._runtime:refused")
            .await?;
        let payload = if world
            .is_instance(
                &secret,
                &world
                    .look_up("persistence.sqlite.workers.executions:WorkerDelegationPayload")
                    .await?,
            )
            .await?
        {
            world.get(&secret, "payload").await?
        } else {
            {
                let new_1 = NewDict::default();
                new_1.put(text("secret"), secret.clone());
                new_1.done()
            }
        };
        let mut result = Val::None;
        let scope_2 = world.call(&refusals, "__call__", Args::default()).await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            result = world
                .call(
                    &world
                        .look_up("persistence.sqlite.workers.executions:_gateway")
                        .await?,
                    "reserve_child",
                    Args::new([world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?])
                    .with("epoch", epoch.clone())
                    .with("execution_id", execution_id.clone())
                    .with("session_id", session_id.clone())
                    .with("generation", generation.clone())
                    .with("sequence", sequence.clone())
                    .with("payload", payload.clone())
                    .with("identity", {
                        let new_4 = NewDict::default();
                        new_4.put(text("profile_id"), profile_id.clone());
                        new_4.put(text("pid"), pid.clone());
                        new_4.put(text("birth"), birth.clone());
                        new_4.done()
                    })
                    .with("principal", principal.clone())
                    .with(
                        "limits",
                        Val::tuple([max_concurrent_children.clone(), max_spawn_depth.clone()]),
                    )
                    .with("refused", refused.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_2, done_3).await?;
        let child = world
            .call(&result, "get", Args::new([text("child")]))
            .await?;
        if child.is_none() {
            return call(
                world,
                "persistence.sqlite.workers.executions:ChildReservation",
                Args::default().with("refused", item(world, &result, &text("refused")).await?),
            )
            .await;
        }
        call(
            world,
            "persistence.sqlite.workers.executions:ChildReservation",
            Args::default().with(
                "child",
                call(
                    world,
                    "persistence.sqlite.workers.executions:ChildExecution",
                    Args::default()
                        .with(
                            "session_id",
                            call(
                                world,
                                "persistence.sqlite.workers.executions:SessionId",
                                Args::new([item(world, &child, &text("session_id")).await?]),
                            )
                            .await?,
                        )
                        .with(
                            "execution_id",
                            call(
                                world,
                                "persistence.sqlite.workers.executions:WorkerExecutionId",
                                Args::new([item(world, &child, &text("execution_id")).await?]),
                            )
                            .await?,
                        )
                        .with(
                            "generation",
                            call(
                                world,
                                "persistence.sqlite.workers.executions:ExecutionGeneration",
                                Args::new([item(world, &child, &text("generation")).await?]),
                            )
                            .await?,
                        ),
                )
                .await?,
            ),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.persist_operation`
fn sqlite_worker_execution_repository_persist_operation(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let operation = locals.take("operation");
        let payload = locals.take("payload");
        let wire_result = world
            .look_up("persistence.sqlite.workers._receipt:wire_result")
            .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &wire_result,
                        "__call__",
                        Args::new([
                            world
                                .call(
                                    &this,
                                    "_persist",
                                    Args::new([operation.clone(), payload.clone()])
                                        .with("epoch", epoch.clone())
                                        .with("execution_id", execution_id.clone())
                                        .with("session_id", session_id.clone())
                                        .with("generation", generation.clone())
                                        .with("sequence", sequence.clone()),
                                )
                                .await?,
                            operation.clone(),
                        ]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:RuntimeError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    if (!equal(world, &operation, &text("compression.publish")).await?)
                        || (!is_same(
                            &call(world, "builtins:type", Args::new([exc.clone()])).await?,
                            &world.name("builtins:RuntimeError")?,
                        ))
                    {
                        return Err(error_2.clone());
                    }
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.workers.executions:CompressionPublishRefused",
                            Args::new([
                                session_id.clone(),
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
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
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.finish`
fn sqlite_worker_execution_repository_finish(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        world
            .call(
                &this,
                "_persist",
                Args::new([text("execution.finish"), NewDict::default().done()])
                    .with("epoch", epoch.clone())
                    .with("execution_id", execution_id.clone())
                    .with("session_id", session_id.clone())
                    .with("generation", generation.clone())
                    .with("sequence", sequence.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.record_usage`
fn sqlite_worker_execution_repository_record_usage(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let usage = locals.take("usage");
        call(
            world,
            "persistence.sqlite.workers.executions:_key_set",
            Args::new([
                usage.clone(),
                world
                    .look_up("persistence.sqlite.workers.executions:_MAIN_USAGE_KEYS")
                    .await?,
            ]),
        )
        .await?;
        world
            .call(
                &this,
                "_value",
                Args::new([
                    text("usage.main"),
                    call(world, "builtins:dict", Args::new([usage.clone()])).await?,
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.record_auxiliary_usage`
fn sqlite_worker_execution_repository_record_auxiliary_usage(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let task = locals.take("task");
        let usage = locals.take("usage");
        call(
            world,
            "persistence.sqlite.workers.executions:_key_set",
            Args::new([
                usage.clone(),
                world
                    .look_up("persistence.sqlite.workers.executions:_AUXILIARY_USAGE_KEYS")
                    .await?,
            ]),
        )
        .await?;
        world
            .call(
                &this,
                "_value",
                Args::new([
                    text("usage.auxiliary"),
                    call(
                        world,
                        "builtins:dict",
                        Args::new([usage.clone()]).with("task", task.clone()),
                    )
                    .await?,
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.acquire_turn_lease`
fn sqlite_worker_execution_repository_acquire_turn_lease(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let lease = locals.take("lease");
        let payload = {
            let new_1 = NewDict::default();
            new_1.put(text("holder"), world.get(&lease, "holder").await?);
            new_1.put(text("ttl_seconds"), world.get(&lease, "ttl_seconds").await?);
            new_1.done()
        };
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &this,
                    "_value",
                    Args::new([
                        text("turn.acquire"),
                        payload.clone(),
                        epoch.clone(),
                        execution_id.clone(),
                        session_id.clone(),
                        generation.clone(),
                        sequence.clone(),
                    ]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.renew_turn_lease`
fn sqlite_worker_execution_repository_renew_turn_lease(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let lease = locals.take("lease");
        let payload = {
            let new_1 = NewDict::default();
            new_1.put(text("holder"), world.get(&lease, "holder").await?);
            new_1.put(text("ttl_seconds"), world.get(&lease, "ttl_seconds").await?);
            new_1.done()
        };
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &this,
                    "_value",
                    Args::new([
                        text("turn.renew"),
                        payload.clone(),
                        epoch.clone(),
                        execution_id.clone(),
                        session_id.clone(),
                        generation.clone(),
                        sequence.clone(),
                    ]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.cleanup_turn_lease`
fn sqlite_worker_execution_repository_cleanup_turn_lease(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let target_session_id = locals.take("target_session_id");
        let holder = locals.take("holder");
        world
            .call(
                &this,
                "_persist",
                Args::new([text("turn.cleanup"), {
                    let new_1 = NewDict::default();
                    new_1.put(text("target"), target_session_id.clone());
                    new_1.put(text("holder"), holder.clone());
                    new_1.done()
                }])
                .with("epoch", epoch.clone())
                .with("execution_id", execution_id.clone())
                .with("session_id", session_id.clone())
                .with("generation", generation.clone())
                .with("sequence", sequence.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.verify_claim`
fn sqlite_worker_execution_repository_verify_claim(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let adoption_secret = locals.take("adoption_secret");
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.workers.executions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            row = world
                .call(
                    &world
                        .look_up("persistence.sqlite.workers.executions:_gateway")
                        .await?,
                    "verify_claim",
                    Args::new([
                        world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?,
                        {
                            let new_3 = NewDict::default();
                            new_3.put(text("execution_id"), execution_id.clone());
                            new_3.put(text("session_id"), session_id.clone());
                            new_3.put(text("generation"), generation.clone());
                            new_3.done()
                        },
                        adoption_secret.clone(),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.workers.executions:_record",
            Args::new([call(
                world,
                "persistence.sqlite.workers.executions:_worker_public",
                Args::new([row.clone()]),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.execution_session`
fn sqlite_worker_execution_repository_execution_session(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let execution_id = locals.take("execution_id");
        let mut session_id = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.workers.executions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            session_id = world
                .call(
                    &world
                        .look_up("persistence.sqlite.workers.executions:_gateway")
                        .await?,
                    "execution_session",
                    Args::new([
                        world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?,
                        execution_id.clone(),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if session_id.is_none() {
            Val::None
        } else {
            call(
                world,
                "persistence.sqlite.workers.executions:SessionId",
                Args::new([session_id.clone()]),
            )
            .await?
        })
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.has_live_worker`
fn sqlite_worker_execution_repository_has_live_worker(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = call(
            world,
            "persistence.sqlite.workers.executions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.workers.executions:_gateway")
                            .await?,
                        "has_live_worker",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?]),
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

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.set_session_title`
fn sqlite_worker_execution_repository_set_session_title(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let title = locals.take("title");
        let source = locals.take("source");
        let result = world
            .call(
                &this,
                "_persist",
                Args::new([text("session.title"), {
                    let new_1 = NewDict::default();
                    new_1.put(text("title"), title.clone());
                    new_1.put(
                        text("source"),
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([source.clone(), text("value"), source.clone()]),
                        )
                        .await?,
                    );
                    new_1.done()
                }])
                .with("epoch", epoch.clone())
                .with("execution_id", execution_id.clone())
                .with("session_id", session_id.clone())
                .with("generation", generation.clone())
                .with("sequence", sequence.clone()),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.workers.executions:WorkerTitleResult",
            Args::default()
                .with(
                    "value",
                    call(
                        world,
                        "builtins:bool",
                        Args::new([item(world, &result, &text("value")).await?]),
                    )
                    .await?,
                )
                .with(
                    "error",
                    world
                        .call(&result, "get", Args::new([text("error")]))
                        .await?,
                )
                .with(
                    "title_candidate",
                    world
                        .call(&result, "get", Args::new([text("title_candidate")]))
                        .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.set_session_title_source`
fn sqlite_worker_execution_repository_set_session_title_source(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let source = locals.take("source");
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &this,
                    "_value",
                    Args::new([
                        text("session.title_source"),
                        {
                            let new_1 = NewDict::default();
                            new_1.put(
                                text("source"),
                                call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([source.clone(), text("value"), source.clone()]),
                                )
                                .await?,
                            );
                            new_1.done()
                        },
                        epoch.clone(),
                        execution_id.clone(),
                        session_id.clone(),
                        generation.clone(),
                        sequence.clone(),
                    ]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.next_session_title`
fn sqlite_worker_execution_repository_next_session_title(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let base_title = locals.take("base_title");
        call(
            world,
            "builtins:str",
            Args::new([world
                .call(
                    &this,
                    "_value",
                    Args::new([
                        text("session.next_title"),
                        {
                            let new_1 = NewDict::default();
                            new_1.put(text("base_title"), base_title.clone());
                            new_1.done()
                        },
                        epoch.clone(),
                        execution_id.clone(),
                        session_id.clone(),
                        generation.clone(),
                        sequence.clone(),
                    ]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.touch_session_activity`
fn sqlite_worker_execution_repository_touch_session_activity(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let activity = locals.take("activity");
        let payload = {
            let new_1 = NewDict::default();
            new_1.put(text("ts"), world.get(&activity, "ts").await?);
            new_1.put(
                text("description"),
                world.get(&activity, "description").await?,
            );
            new_1.put(
                text("provenance"),
                world.get(&activity, "provenance").await?,
            );
            new_1.done()
        };
        world
            .call(
                &this,
                "_value",
                Args::new([
                    text("session.activity"),
                    payload.clone(),
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.clear_session_activity`
fn sqlite_worker_execution_repository_clear_session_activity(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        world
            .call(
                &this,
                "_value",
                Args::new([
                    text("session.activity_clear"),
                    NewDict::default().done(),
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.set_session_billing_route`
fn sqlite_worker_execution_repository_set_session_billing_route(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let route = locals.take("route");
        let payload = {
            let new_1 = NewDict::default();
            new_1.put(text("provider"), world.get(&route, "provider").await?);
            new_1.put(text("base_url"), world.get(&route, "base_url").await?);
            new_1.put(
                text("billing_mode"),
                world.get(&route, "billing_mode").await?,
            );
            new_1.done()
        };
        world
            .call(
                &this,
                "_value",
                Args::new([
                    text("session.billing_route"),
                    payload.clone(),
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.set_latest_user_api_content`
fn sqlite_worker_execution_repository_set_latest_user_api_content(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let content = locals.take("content");
        let api_content = locals.take("api_content");
        call(
            world,
            "builtins:int",
            Args::new([world
                .call(
                    &this,
                    "_value",
                    Args::new([
                        text("session.api_content"),
                        {
                            let new_1 = NewDict::default();
                            new_1.put(text("content"), content.clone());
                            new_1.put(text("api_content"), api_content.clone());
                            new_1.done()
                        },
                        epoch.clone(),
                        execution_id.clone(),
                        session_id.clone(),
                        generation.clone(),
                        sequence.clone(),
                    ]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.set_message_api_content`
fn sqlite_worker_execution_repository_set_message_api_content(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let row_id = locals.take("row_id");
        let content = locals.take("content");
        let api_content = locals.take("api_content");
        let payload = {
            let new_1 = NewDict::default();
            new_1.put(text("row_id"), row_id.clone());
            new_1.put(text("content"), content.clone());
            new_1.put(text("api_content"), api_content.clone());
            new_1.done()
        };
        call(
            world,
            "builtins:int",
            Args::new([world
                .call(
                    &this,
                    "_value",
                    Args::new([
                        text("session.message_api_content"),
                        payload.clone(),
                        epoch.clone(),
                        execution_id.clone(),
                        session_id.clone(),
                        generation.clone(),
                        sequence.clone(),
                    ]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.set_user_message_content`
fn sqlite_worker_execution_repository_set_user_message_content(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let row_id = locals.take("row_id");
        let content = locals.take("content");
        let display_metadata = locals.take("display_metadata");
        let payload = {
            let new_1 = NewDict::default();
            new_1.put(text("row_id"), row_id.clone());
            new_1.put(text("content"), content.clone());
            new_1.done()
        };
        if !display_metadata.is_none() {
            put_item(
                world,
                &payload,
                &text("display_metadata"),
                call(
                    world,
                    "builtins:dict",
                    Args::new([display_metadata.clone()]),
                )
                .await?,
            )
            .await?;
        }
        call(
            world,
            "builtins:int",
            Args::new([world
                .call(
                    &this,
                    "_value",
                    Args::new([
                        text("session.user_content"),
                        payload.clone(),
                        epoch.clone(),
                        execution_id.clone(),
                        session_id.clone(),
                        generation.clone(),
                        sequence.clone(),
                    ]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.create_session`
fn sqlite_worker_execution_repository_create_session(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let fields = locals.take("fields");
        call(
            world,
            "persistence.sqlite.workers.executions:_key_set",
            Args::new([
                fields.clone(),
                world
                    .look_up("persistence.sqlite.workers.executions:_CREATE_KEYS")
                    .await?,
                call(
                    world,
                    "builtins:frozenset",
                    Args::new([set(world, vec![text("source")]).await?]),
                )
                .await?,
            ]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.workers.executions:SessionId",
            Args::new([world
                .call(
                    &this,
                    "_value",
                    Args::new([
                        text("session.create"),
                        call(world, "builtins:dict", Args::new([fields.clone()])).await?,
                        epoch.clone(),
                        execution_id.clone(),
                        session_id.clone(),
                        generation.clone(),
                        sequence.clone(),
                    ]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.end_session`
fn sqlite_worker_execution_repository_end_session(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let end_reason = locals.take("end_reason");
        world
            .call(
                &this,
                "_value",
                Args::new([
                    text("session.end"),
                    {
                        let new_1 = NewDict::default();
                        new_1.put(text("end_reason"), end_reason.clone());
                        new_1.done()
                    },
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.session_lifecycle`
fn sqlite_worker_execution_repository_session_lifecycle(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        call(
            world,
            "persistence.sqlite.workers.executions:SessionLifecycleStatus",
            Args::new([world
                .call(
                    &this,
                    "_value",
                    Args::new([
                        text("session.lifecycle"),
                        NewDict::default().done(),
                        epoch.clone(),
                        execution_id.clone(),
                        session_id.clone(),
                        generation.clone(),
                        sequence.clone(),
                    ]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.set_session_system_prompt`
fn sqlite_worker_execution_repository_set_session_system_prompt(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let system_prompt = locals.take("system_prompt");
        world
            .call(
                &this,
                "_value",
                Args::new([
                    text("session.prompt"),
                    {
                        let new_1 = NewDict::default();
                        new_1.put(text("system_prompt"), system_prompt.clone());
                        new_1.done()
                    },
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.patch_session_sidecars`
fn sqlite_worker_execution_repository_patch_session_sidecars(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let patch = locals.take("patch");
        let payload = {
            let new_1 = NewDict::default();
            new_1.put(
                text("patch"),
                if world
                    .is_instance(
                        &patch,
                        &world
                            .look_up("persistence.sqlite.workers.executions:Mapping")
                            .await?,
                    )
                    .await?
                {
                    call(world, "builtins:dict", Args::new([patch.clone()])).await?
                } else {
                    patch.clone()
                },
            );
            new_1.done()
        };
        world
            .call(
                &this,
                "_value",
                Args::new([
                    text("session.sidecars"),
                    payload.clone(),
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.set_session_tool_pin`
fn sqlite_worker_execution_repository_set_session_tool_pin(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let tool_pin = locals.take("tool_pin");
        let payload = {
            let new_1 = NewDict::default();
            new_1.put(
                text("tool_names"),
                if world
                    .is_instance(
                        &tool_pin,
                        &world
                            .look_up("persistence.sqlite.workers.executions:Mapping")
                            .await?,
                    )
                    .await?
                {
                    call(world, "builtins:dict", Args::new([tool_pin.clone()])).await?
                } else {
                    tool_pin.clone()
                },
            );
            new_1.done()
        };
        world
            .call(
                &this,
                "_value",
                Args::new([
                    text("session.tools"),
                    payload.clone(),
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.latest_conversation_role`
fn sqlite_worker_execution_repository_latest_conversation_role(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        world
            .call(
                &this,
                "_value",
                Args::new([
                    text("session.tail_role"),
                    NewDict::default().done(),
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                ]),
            )
            .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.message_role`
fn sqlite_worker_execution_repository_message_role(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let row_id = locals.take("row_id");
        world
            .call(
                &this,
                "_value",
                Args::new([
                    text("session.row_role"),
                    {
                        let new_1 = NewDict::default();
                        new_1.put(text("row_id"), row_id.clone());
                        new_1.done()
                    },
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                ]),
            )
            .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.append_transcript`
fn sqlite_worker_execution_repository_append_transcript(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let messages = locals.take("messages");
        let options = locals.take("options");
        call(
            world,
            "persistence.sqlite.workers.executions:_key_set",
            Args::new([
                options.clone(),
                world
                    .look_up("persistence.sqlite.workers.executions:_APPEND_OPTION_KEYS")
                    .await?,
            ]),
        )
        .await?;
        let result = world
            .call(
                &this,
                "_persist",
                Args::new([text("transcript.append"), {
                    let new_1 = NewDict::default();
                    new_1.put(
                        text("messages"),
                        call(
                            world,
                            "persistence.sqlite.workers.executions:_messages",
                            Args::new([messages.clone()]),
                        )
                        .await?,
                    );
                    new_1.all(&options, world).await?;
                    new_1.done()
                }])
                .with("epoch", epoch.clone())
                .with("execution_id", execution_id.clone())
                .with("session_id", session_id.clone())
                .with("generation", generation.clone())
                .with("sequence", sequence.clone()),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.workers.executions:WorkerAppendResult",
            Args::default()
                .with("count", item(world, &result, &text("count")).await?)
                .with(
                    "annotations",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:_annotations",
                        Args::new([result.clone()]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.record_tool_dispatch`
fn sqlite_worker_execution_repository_record_tool_dispatch(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let tool_call_id = locals.take("tool_call_id");
        let tool_name = locals.take("tool_name");
        let result = world
            .call(
                &this,
                "_persist",
                Args::new([text("tool.dispatch"), {
                    let new_1 = NewDict::default();
                    new_1.put(text("tool_call_id"), tool_call_id.clone());
                    new_1.put(text("tool_name"), tool_name.clone());
                    new_1.done()
                }])
                .with("epoch", epoch.clone())
                .with("execution_id", execution_id.clone())
                .with("session_id", session_id.clone())
                .with("generation", generation.clone())
                .with("sequence", sequence.clone()),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.workers.executions:_tool_dispatch",
            Args::new([call(
                world,
                "builtins:dict",
                Args::new([item(world, &result, &text("tool_dispatch")).await?])
                    .with("execution_id", execution_id.clone())
                    .with("generation", generation.clone())
                    .with("sequence", sequence.clone()),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.acquire_compression_lock`
fn sqlite_worker_execution_repository_acquire_compression_lock(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let lease = locals.take("lease");
        let payload = {
            let new_1 = NewDict::default();
            new_1.put(text("holder"), world.get(&lease, "holder").await?);
            new_1.put(text("ttl_seconds"), world.get(&lease, "ttl_seconds").await?);
            new_1.done()
        };
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &this,
                    "_value",
                    Args::new([
                        text("compression.lock.acquire"),
                        payload.clone(),
                        epoch.clone(),
                        execution_id.clone(),
                        session_id.clone(),
                        generation.clone(),
                        sequence.clone(),
                    ]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.renew_compression_lock`
fn sqlite_worker_execution_repository_renew_compression_lock(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let lease = locals.take("lease");
        let payload = {
            let new_1 = NewDict::default();
            new_1.put(text("holder"), world.get(&lease, "holder").await?);
            new_1.put(text("ttl_seconds"), world.get(&lease, "ttl_seconds").await?);
            new_1.done()
        };
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &this,
                    "_value",
                    Args::new([
                        text("compression.lock.renew"),
                        payload.clone(),
                        epoch.clone(),
                        execution_id.clone(),
                        session_id.clone(),
                        generation.clone(),
                        sequence.clone(),
                    ]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.compression_lock_holder`
fn sqlite_worker_execution_repository_compression_lock_holder(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        world
            .call(
                &this,
                "_value",
                Args::new([
                    text("compression.lock.holder"),
                    NewDict::default().done(),
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                ]),
            )
            .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.cleanup_compression_lock`
fn sqlite_worker_execution_repository_cleanup_compression_lock(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let target_session_id = locals.take("target_session_id");
        let holder = locals.take("holder");
        world
            .call(
                &this,
                "_value",
                Args::new([
                    text("compression.cleanup"),
                    {
                        let new_1 = NewDict::default();
                        new_1.put(text("target"), target_session_id.clone());
                        new_1.put(text("holder"), holder.clone());
                        new_1.done()
                    },
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.record_compression_cooldown`
fn sqlite_worker_execution_repository_record_compression_cooldown(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let cooldown = locals.take("cooldown");
        let payload = {
            let new_1 = NewDict::default();
            new_1.put(
                text("cooldown_until"),
                world.get(&cooldown, "cooldown_until").await?,
            );
            new_1.put(text("error"), world.get(&cooldown, "error").await?);
            new_1.done()
        };
        world
            .call(
                &this,
                "_value",
                Args::new([
                    text("compression.cooldown.record"),
                    payload.clone(),
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.restore_compression_cooldown`
fn sqlite_worker_execution_repository_restore_compression_cooldown(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let snapshot = locals.take("snapshot");
        let payload = {
            let new_1 = NewDict::default();
            new_1.put(text("snapshot"), {
                let new_2 = NewDict::default();
                new_2.put(
                    text("session_exists"),
                    world.get(&snapshot, "session_exists").await?,
                );
                new_2.put(
                    text("cooldown_until"),
                    world.get(&snapshot, "cooldown_until").await?,
                );
                new_2.put(text("error"), world.get(&snapshot, "error").await?);
                new_2.done()
            });
            new_1.done()
        };
        world
            .call(
                &this,
                "_value",
                Args::new([
                    text("compression.cooldown.restore"),
                    payload.clone(),
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.clear_compression_cooldown`
fn sqlite_worker_execution_repository_clear_compression_cooldown(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        world
            .call(
                &this,
                "_value",
                Args::new([
                    text("compression.cooldown.clear"),
                    NewDict::default().done(),
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.set_compression_fallback_streak`
fn sqlite_worker_execution_repository_set_compression_fallback_streak(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let streak = locals.take("streak");
        world
            .call(
                &this,
                "_value",
                Args::new([
                    text("compression.fallback"),
                    {
                        let new_1 = NewDict::default();
                        new_1.put(text("value"), streak.clone());
                        new_1.done()
                    },
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.set_compression_ineffective_count`
fn sqlite_worker_execution_repository_set_compression_ineffective_count(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let count = locals.take("count");
        world
            .call(
                &this,
                "_value",
                Args::new([
                    text("compression.ineffective"),
                    {
                        let new_1 = NewDict::default();
                        new_1.put(text("value"), count.clone());
                        new_1.done()
                    },
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.set_compression_recovery_deadline`
fn sqlite_worker_execution_repository_set_compression_recovery_deadline(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let deadline = locals.take("deadline");
        world
            .call(
                &this,
                "_value",
                Args::new([
                    text("compression.recovery"),
                    {
                        let new_1 = NewDict::default();
                        new_1.put(text("value"), deadline.clone());
                        new_1.done()
                    },
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.compression_watermark`
fn sqlite_worker_execution_repository_compression_watermark(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        call(
            world,
            "builtins:int",
            Args::new([world
                .call(
                    &this,
                    "_value",
                    Args::new([
                        text("compression.watermark"),
                        NewDict::default().done(),
                        epoch.clone(),
                        execution_id.clone(),
                        session_id.clone(),
                        generation.clone(),
                        sequence.clone(),
                    ]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.reopen_orphaned_compression`
fn sqlite_worker_execution_repository_reopen_orphaned_compression(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &this,
                    "_value",
                    Args::new([
                        text("compression.reopen"),
                        NewDict::default().done(),
                        epoch.clone(),
                        execution_id.clone(),
                        session_id.clone(),
                        generation.clone(),
                        sequence.clone(),
                    ]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.compression_boundary`
fn sqlite_worker_execution_repository_compression_boundary(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let peer = locals.take("peer");
        let payload = {
            let new_1 = NewDict::default();
            new_1.put(text("session_key"), world.get(&peer, "session_key").await?);
            new_1.put(text("source"), world.get(&peer, "source").await?);
            new_1.done()
        };
        world
            .call(
                &this,
                "_value",
                Args::new([
                    text("compression.boundary"),
                    payload.clone(),
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                ]),
            )
            .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.compression_session_context`
fn sqlite_worker_execution_repository_compression_session_context(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let target_session_id = locals.take("target_session_id");
        item(
            world,
            &world
                .call(
                    &this,
                    "_persist",
                    Args::new([text("compression.context"), {
                        let new_1 = NewDict::default();
                        new_1.put(text("target"), target_session_id.clone());
                        new_1.done()
                    }])
                    .with("epoch", epoch.clone())
                    .with("execution_id", execution_id.clone())
                    .with("session_id", session_id.clone())
                    .with("generation", generation.clone())
                    .with("sequence", sequence.clone()),
                )
                .await?,
            &text("session"),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.compression_lineage_view`
fn sqlite_worker_execution_repository_compression_lineage_view(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let target_session_id = locals.take("target_session_id");
        let view = world
            .call(
                &this,
                "_persist",
                Args::new([text("compression.lineage"), {
                    let new_1 = NewDict::default();
                    new_1.put(text("target"), target_session_id.clone());
                    new_1.done()
                }])
                .with("epoch", epoch.clone())
                .with("execution_id", execution_id.clone())
                .with("session_id", session_id.clone())
                .with("generation", generation.clone())
                .with("sequence", sequence.clone()),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.workers.executions:WorkerLineageView",
            Args::default()
                .with(
                    "readable_ids",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_2 = Vec::new();
                            let mut each_3 =
                                Each::of(world, &item(world, &view, &text("readable_ids")).await?)
                                    .await?;
                            while let Some(thing_4) = each_3.next(world).await? {
                                let s = thing_4;
                                all_2.push(
                                    call(
                                        world,
                                        "persistence.sqlite.workers.executions:SessionId",
                                        Args::new([s.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_2
                        })]),
                    )
                    .await?,
                )
                .with(
                    "lineage",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_5 = Vec::new();
                            let mut each_6 =
                                Each::of(world, &item(world, &view, &text("lineage")).await?)
                                    .await?;
                            while let Some(thing_7) = each_6.next(world).await? {
                                let s = thing_7;
                                all_5.push(
                                    call(
                                        world,
                                        "persistence.sqlite.workers.executions:SessionId",
                                        Args::new([s.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_5
                        })]),
                    )
                    .await?,
                )
                .with(
                    "root",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:SessionId",
                        Args::new([item(world, &view, &text("root")).await?]),
                    )
                    .await?,
                )
                .with(
                    "tip",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:SessionId",
                        Args::new([item(world, &view, &text("tip")).await?]),
                    )
                    .await?,
                )
                .with(
                    "resume",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:SessionId",
                        Args::new([item(world, &view, &text("resume")).await?]),
                    )
                    .await?,
                )
                .with(
                    "identity",
                    Val::tuple([
                        call(
                            world,
                            "builtins:bool",
                            Args::new([item(
                                world,
                                &item(world, &view, &text("identity")).await?,
                                &Val::Int(0),
                            )
                            .await?]),
                        )
                        .await?,
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(
                                world,
                                &item(world, &view, &text("identity")).await?,
                                &Val::Int(1),
                            )
                            .await?]),
                        )
                        .await?,
                    ]),
                )
                .with(
                    "tool_root",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:SessionId",
                        Args::new([item(world, &view, &text("tool_root")).await?]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.compression_history`
fn sqlite_worker_execution_repository_compression_history(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let target_session_id = locals.take("target_session_id");
        let include_ancestors = locals.take("include_ancestors");
        let include_inactive = locals.take("include_inactive");
        let repair_alternation = locals.take("repair_alternation");
        let include_row_ids = locals.take("include_row_ids");
        let include_compacted = locals.take("include_compacted");
        let payload = {
            let new_1 = NewDict::default();
            new_1.put(text("target"), target_session_id.clone());
            new_1.put(text("include_ancestors"), include_ancestors.clone());
            new_1.put(text("include_inactive"), include_inactive.clone());
            new_1.put(text("repair_alternation"), repair_alternation.clone());
            new_1.put(text("include_row_ids"), include_row_ids.clone());
            new_1.put(text("include_compacted"), include_compacted.clone());
            new_1.done()
        };
        call(
            world,
            "builtins:tuple",
            Args::new([item(
                world,
                &world
                    .call(
                        &this,
                        "_persist",
                        Args::new([text("compression.history"), payload.clone()])
                            .with("epoch", epoch.clone())
                            .with("execution_id", execution_id.clone())
                            .with("session_id", session_id.clone())
                            .with("generation", generation.clone())
                            .with("sequence", sequence.clone()),
                    )
                    .await?,
                &text("messages"),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.compact_transcript`
fn sqlite_worker_execution_repository_compact_transcript(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let compaction = locals.take("compaction");
        let result = world
            .call(
                &this,
                "_persist",
                Args::new([
                    text("compression.archive"),
                    world.call(&compaction, "payload", Args::default()).await?,
                ])
                .with("epoch", epoch.clone())
                .with("execution_id", execution_id.clone())
                .with("session_id", session_id.clone())
                .with("generation", generation.clone())
                .with("sequence", sequence.clone()),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.workers.executions:WorkerArchiveResult",
            Args::default()
                .with(
                    "value",
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &result, &text("value")).await?]),
                    )
                    .await?,
                )
                .with(
                    "annotations",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:_annotations",
                        Args::new([result.clone()]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.publish_compression_child`
fn sqlite_worker_execution_repository_publish_compression_child(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let publication = locals.take("publication");
        let result = world
            .call(
                &this,
                "persist_operation",
                Args::default()
                    .with("epoch", epoch.clone())
                    .with("execution_id", execution_id.clone())
                    .with("session_id", session_id.clone())
                    .with("generation", generation.clone())
                    .with("sequence", sequence.clone())
                    .with("operation", text("compression.publish"))
                    .with(
                        "payload",
                        world.call(&publication, "payload", Args::default()).await?,
                    ),
            )
            .await?;
        let moved = item(world, &result, &text("worker_assignment")).await?;
        if !(world
            .is_instance(
                &moved,
                &world
                    .look_up("persistence.sqlite.workers.executions:Mapping")
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("unexpected worker_assignment payload: ");
                        shown_1 += &shown(world, &moved, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite.workers.executions:WorkerPublishResult",
            Args::default()
                .with(
                    "parent",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:SessionId",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &moved, &text("parent")).await?]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .with(
                    "session_id",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:SessionId",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &moved, &text("session_id")).await?]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .with(
                    "annotations",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:_annotations",
                        Args::new([result.clone()]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.append_compression_transcript`
fn sqlite_worker_execution_repository_append_compression_transcript(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let messages = locals.take("messages");
        let compression_lock_holder = locals.take("compression_lock_holder");
        let turn_lease_holder = locals.take("turn_lease_holder");
        let turn_lease_ttl_seconds = locals.take("turn_lease_ttl_seconds");
        let payload = {
            let new_1 = NewDict::default();
            new_1.put(
                text("messages"),
                call(
                    world,
                    "persistence.sqlite.workers.executions:_messages",
                    Args::new([messages.clone()]),
                )
                .await?,
            );
            new_1.put(
                text("compression_lock_holder"),
                compression_lock_holder.clone(),
            );
            new_1.put(text("turn_lease_holder"), turn_lease_holder.clone());
            new_1.put(
                text("turn_lease_ttl_seconds"),
                turn_lease_ttl_seconds.clone(),
            );
            new_1.done()
        };
        let result = world
            .call(
                &this,
                "_persist",
                Args::new([text("compression.append"), payload.clone()])
                    .with("epoch", epoch.clone())
                    .with("execution_id", execution_id.clone())
                    .with("session_id", session_id.clone())
                    .with("generation", generation.clone())
                    .with("sequence", sequence.clone()),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.workers.executions:WorkerAppendResult",
            Args::default()
                .with("count", item(world, &result, &text("count")).await?)
                .with(
                    "annotations",
                    call(
                        world,
                        "persistence.sqlite.workers.executions:_annotations",
                        Args::new([result.clone()]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.claim_origin`
fn sqlite_worker_execution_repository_claim_origin(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.workers.executions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.workers.executions:SessionId",
                    Args::new([call(
                        world,
                        "persistence.sqlite.workers.executions:worker_claim_origin",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            {
                                let new_3 = NewDict::default();
                                new_3.put(text("execution_id"), execution_id.clone());
                                new_3.put(text("session_id"), session_id.clone());
                                new_3.done()
                            },
                        ]),
                    )
                    .await?]),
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

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.publication_target`
fn sqlite_worker_execution_repository_publication_target(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let operation = locals.take("operation");
        let payload = locals.take("payload");
        let params = {
            let new_1 = NewDict::default();
            new_1.put(text("execution_id"), execution_id.clone());
            new_1.put(text("session_id"), session_id.clone());
            new_1.put(text("generation"), generation.clone());
            new_1.put(text("sequence"), sequence.clone());
            new_1.put(text("operation"), operation.clone());
            new_1.put(text("payload"), payload.clone());
            new_1.done()
        };
        let scope_2 = call(
            world,
            "persistence.sqlite.workers.executions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.workers.executions:SessionId",
                    Args::new([call(
                        world,
                        "persistence.sqlite.workers.executions:worker_retry_target",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            params.clone(),
                        ]),
                    )
                    .await?]),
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

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.tool_dispatches`
fn sqlite_worker_execution_repository_tool_dispatches(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.workers.executions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:tuple",
                    Args::new([call(
                        world,
                        "builtins:map",
                        Args::new([
                            world
                                .look_up("persistence.sqlite.workers.executions:_tool_dispatch")
                                .await?,
                            call(
                                world,
                                "persistence.sqlite.workers.executions:worker_tool_dispatches",
                                Args::new([
                                    world
                                        .call(
                                            &world.get(&this, "_store").await?,
                                            "holder",
                                            Args::default(),
                                        )
                                        .await?,
                                    session_id.clone(),
                                ]),
                            )
                            .await?,
                        ]),
                    )
                    .await?]),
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

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.dispatch_delegation`
fn sqlite_worker_execution_repository_dispatch_delegation(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let dispatch = locals.take("dispatch");
        let worker_pid = locals.take("worker_pid");
        let worker_birth = locals.take("worker_birth");
        let owner_started_at = locals.take("owner_started_at");
        let probe_refused = locals.take("probe_refused");
        world
            .call(
                &world
                    .call(
                        &this,
                        "_receipt",
                        Args::new([
                            text("delegation.dispatch"),
                            call(
                                world,
                                "persistence.sqlite.workers.executions:delegation_payload",
                                Args::new([dispatch.clone()]),
                            )
                            .await?,
                            epoch.clone(),
                            execution_id.clone(),
                            session_id.clone(),
                            generation.clone(),
                            sequence.clone(),
                            worker_pid.clone(),
                            worker_birth.clone(),
                        ])
                        .with("owner_started_at", owner_started_at.clone())
                        .with("probe_refused", probe_refused.clone()),
                    )
                    .await?,
                "get",
                Args::new([text("refused")]),
            )
            .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.complete_delegation`
fn sqlite_worker_execution_repository_complete_delegation(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let completion = locals.take("completion");
        let worker_pid = locals.take("worker_pid");
        let worker_birth = locals.take("worker_birth");
        world
            .call(
                &this,
                "_ledger",
                Args::new([
                    text("delegation.complete"),
                    call(
                        world,
                        "persistence.sqlite.workers.executions:delegation_payload",
                        Args::new([completion.clone()]),
                    )
                    .await?,
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                    worker_pid.clone(),
                    worker_birth.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.record_delegation_child`
fn sqlite_worker_execution_repository_record_delegation_child(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let child = locals.take("child");
        let worker_pid = locals.take("worker_pid");
        let worker_birth = locals.take("worker_birth");
        world
            .call(
                &this,
                "_ledger",
                Args::new([
                    text("delegation.child"),
                    call(
                        world,
                        "persistence.sqlite.workers.executions:delegation_payload",
                        Args::new([child.clone()]),
                    )
                    .await?,
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                    worker_pid.clone(),
                    worker_birth.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.read_delegation`
fn sqlite_worker_execution_repository_read_delegation(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let delegation_id = locals.take("delegation_id");
        let worker_pid = locals.take("worker_pid");
        let worker_birth = locals.take("worker_birth");
        call(
            world,
            "persistence.sqlite.workers.executions:WorkerDelegationView",
            Args::default()
                .all_named(
                    &world
                        .call(
                            &this,
                            "_ledger",
                            Args::new([
                                text("delegation.read"),
                                call(
                                    world,
                                    "persistence.sqlite.workers.executions:delegation_payload",
                                    Args::new([delegation_id.clone()]),
                                )
                                .await?,
                                epoch.clone(),
                                execution_id.clone(),
                                session_id.clone(),
                                generation.clone(),
                                sequence.clone(),
                                worker_pid.clone(),
                                worker_birth.clone(),
                            ]),
                        )
                        .await?,
                    world,
                )
                .await?,
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository._delivery`
fn sqlite_worker_execution_repository_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let action = locals.take("action");
        let claim = locals.take("claim");
        let identity = locals.take("identity");
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &this,
                    "_ledger",
                    Args::new([
                        op(world, Op::Add, &text("delegation."), &action).await?,
                        call(
                            world,
                            "persistence.sqlite.workers.executions:delegation_payload",
                            Args::new([claim.clone()]),
                        )
                        .await?,
                    ])
                    .all(&identity, world)
                    .await?,
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.claim_delegation_delivery`
fn sqlite_worker_execution_repository_claim_delegation_delivery(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let claim = locals.take("claim");
        let worker_pid = locals.take("worker_pid");
        let worker_birth = locals.take("worker_birth");
        world
            .call(
                &this,
                "_delivery",
                Args::new([
                    text("claim"),
                    claim.clone(),
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                    worker_pid.clone(),
                    worker_birth.clone(),
                ]),
            )
            .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.ack_delegation_delivery`
fn sqlite_worker_execution_repository_ack_delegation_delivery(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let claim = locals.take("claim");
        let worker_pid = locals.take("worker_pid");
        let worker_birth = locals.take("worker_birth");
        world
            .call(
                &this,
                "_delivery",
                Args::new([
                    text("ack"),
                    claim.clone(),
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                    worker_pid.clone(),
                    worker_birth.clone(),
                ]),
            )
            .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.drop_delegation_delivery`
fn sqlite_worker_execution_repository_drop_delegation_delivery(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let claim = locals.take("claim");
        let worker_pid = locals.take("worker_pid");
        let worker_birth = locals.take("worker_birth");
        world
            .call(
                &this,
                "_delivery",
                Args::new([
                    text("drop"),
                    claim.clone(),
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                    worker_pid.clone(),
                    worker_birth.clone(),
                ]),
            )
            .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.defer_delegation_delivery`
fn sqlite_worker_execution_repository_defer_delegation_delivery(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let claim = locals.take("claim");
        let worker_pid = locals.take("worker_pid");
        let worker_birth = locals.take("worker_birth");
        world
            .call(
                &this,
                "_delivery",
                Args::new([
                    text("defer"),
                    claim.clone(),
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                    worker_pid.clone(),
                    worker_birth.clone(),
                ]),
            )
            .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.release_delegation_delivery`
fn sqlite_worker_execution_repository_release_delegation_delivery(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let claim = locals.take("claim");
        let worker_pid = locals.take("worker_pid");
        let worker_birth = locals.take("worker_birth");
        world
            .call(
                &this,
                "_delivery",
                Args::new([
                    text("release"),
                    claim.clone(),
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                    worker_pid.clone(),
                    worker_birth.clone(),
                ]),
            )
            .await
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.withdraw_delegation`
fn sqlite_worker_execution_repository_withdraw_delegation(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let delegation_id = locals.take("delegation_id");
        let worker_pid = locals.take("worker_pid");
        let worker_birth = locals.take("worker_birth");
        world
            .call(
                &this,
                "_ledger",
                Args::new([
                    text("delegation.unscheduled"),
                    call(
                        world,
                        "persistence.sqlite.workers.executions:delegation_payload",
                        Args::new([delegation_id.clone()]),
                    )
                    .await?,
                    epoch.clone(),
                    execution_id.clone(),
                    session_id.clone(),
                    generation.clone(),
                    sequence.clone(),
                    worker_pid.clone(),
                    worker_birth.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.pending_delegation_event`
fn sqlite_worker_execution_repository_pending_delegation_event(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let delegation_id = locals.take("delegation_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.workers.executions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.workers.executions:_gateway")
                            .await?,
                        "pending_delegation_event",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("session_id", session_id.clone())
                        .with("execution_id", execution_id.clone())
                        .with("delegation_id", delegation_id.clone()),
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

pub(super) static NAMES: Names = &[
    code!("persistence.sqlite.workers.executions:_key_set", key_set),
    code!("persistence.sqlite.workers.executions:_record", record),
    code!("persistence.sqlite.workers.executions:_messages", messages),
    code!(
        "persistence.sqlite.workers.executions:_annotations",
        annotations
    ),
    code!(
        "persistence.sqlite.workers.executions:_tool_dispatch",
        tool_dispatch
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.__init__",
        sqlite_worker_execution_repository_init
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository._persist",
        sqlite_worker_execution_repository_persist
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository._value",
        sqlite_worker_execution_repository_value
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository._receipt",
        sqlite_worker_execution_repository_receipt
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository._ledger",
        sqlite_worker_execution_repository_ledger
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.detached_reservations",
        sqlite_worker_execution_repository_detached_reservations
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.detached_holds",
        sqlite_worker_execution_repository_detached_holds
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.recheck_detached_hold",
        sqlite_worker_execution_repository_recheck_detached_hold
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.record_hold_stop",
        sqlite_worker_execution_repository_record_hold_stop
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.register",
        sqlite_worker_execution_repository_register
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.adopt",
        sqlite_worker_execution_repository_adopt
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.reserve_for_admission",
        sqlite_worker_execution_repository_reserve_for_admission
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.lose_reservation",
        sqlite_worker_execution_repository_lose_reservation
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.reserve_child",
        sqlite_worker_execution_repository_reserve_child
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.persist_operation",
        sqlite_worker_execution_repository_persist_operation
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.finish",
        sqlite_worker_execution_repository_finish
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.record_usage",
        sqlite_worker_execution_repository_record_usage
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.record_auxiliary_usage",
        sqlite_worker_execution_repository_record_auxiliary_usage
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.acquire_turn_lease",
        sqlite_worker_execution_repository_acquire_turn_lease
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.renew_turn_lease",
        sqlite_worker_execution_repository_renew_turn_lease
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.cleanup_turn_lease",
        sqlite_worker_execution_repository_cleanup_turn_lease
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.verify_claim",
        sqlite_worker_execution_repository_verify_claim
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.execution_session",
        sqlite_worker_execution_repository_execution_session
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.has_live_worker",
        sqlite_worker_execution_repository_has_live_worker
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.set_session_title",
        sqlite_worker_execution_repository_set_session_title
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.set_session_title_source",
        sqlite_worker_execution_repository_set_session_title_source
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.next_session_title",
        sqlite_worker_execution_repository_next_session_title
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.touch_session_activity",
        sqlite_worker_execution_repository_touch_session_activity
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.clear_session_activity",
        sqlite_worker_execution_repository_clear_session_activity
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.set_session_billing_route",
        sqlite_worker_execution_repository_set_session_billing_route
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.set_latest_user_api_content",
        sqlite_worker_execution_repository_set_latest_user_api_content
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.set_message_api_content",
        sqlite_worker_execution_repository_set_message_api_content
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.set_user_message_content",
        sqlite_worker_execution_repository_set_user_message_content
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.create_session",
        sqlite_worker_execution_repository_create_session
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.end_session",
        sqlite_worker_execution_repository_end_session
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.session_lifecycle",
        sqlite_worker_execution_repository_session_lifecycle
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.set_session_system_prompt",
        sqlite_worker_execution_repository_set_session_system_prompt
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.patch_session_sidecars",
        sqlite_worker_execution_repository_patch_session_sidecars
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.set_session_tool_pin",
        sqlite_worker_execution_repository_set_session_tool_pin
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.latest_conversation_role",
        sqlite_worker_execution_repository_latest_conversation_role
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.message_role",
        sqlite_worker_execution_repository_message_role
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.append_transcript",
        sqlite_worker_execution_repository_append_transcript
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.record_tool_dispatch",
        sqlite_worker_execution_repository_record_tool_dispatch
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.acquire_compression_lock",
        sqlite_worker_execution_repository_acquire_compression_lock
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.renew_compression_lock",
        sqlite_worker_execution_repository_renew_compression_lock
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.compression_lock_holder",
        sqlite_worker_execution_repository_compression_lock_holder
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.cleanup_compression_lock",
        sqlite_worker_execution_repository_cleanup_compression_lock
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.record_compression_cooldown",
        sqlite_worker_execution_repository_record_compression_cooldown
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.restore_compression_cooldown",
        sqlite_worker_execution_repository_restore_compression_cooldown
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.clear_compression_cooldown",
        sqlite_worker_execution_repository_clear_compression_cooldown
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.set_compression_fallback_streak",
        sqlite_worker_execution_repository_set_compression_fallback_streak
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.set_compression_ineffective_count",
        sqlite_worker_execution_repository_set_compression_ineffective_count
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.set_compression_recovery_deadline",
        sqlite_worker_execution_repository_set_compression_recovery_deadline
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.compression_watermark",
        sqlite_worker_execution_repository_compression_watermark
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.reopen_orphaned_compression",
        sqlite_worker_execution_repository_reopen_orphaned_compression
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.compression_boundary",
        sqlite_worker_execution_repository_compression_boundary
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.compression_session_context",
        sqlite_worker_execution_repository_compression_session_context
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.compression_lineage_view",
        sqlite_worker_execution_repository_compression_lineage_view
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.compression_history",
        sqlite_worker_execution_repository_compression_history
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.compact_transcript",
        sqlite_worker_execution_repository_compact_transcript
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.publish_compression_child",
        sqlite_worker_execution_repository_publish_compression_child
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.append_compression_transcript",
        sqlite_worker_execution_repository_append_compression_transcript
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.claim_origin",
        sqlite_worker_execution_repository_claim_origin
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.publication_target",
        sqlite_worker_execution_repository_publication_target
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.tool_dispatches",
        sqlite_worker_execution_repository_tool_dispatches
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.dispatch_delegation",
        sqlite_worker_execution_repository_dispatch_delegation
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.complete_delegation",
        sqlite_worker_execution_repository_complete_delegation
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.record_delegation_child",
        sqlite_worker_execution_repository_record_delegation_child
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.read_delegation",
        sqlite_worker_execution_repository_read_delegation
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository._delivery",
        sqlite_worker_execution_repository_delivery
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.claim_delegation_delivery",
        sqlite_worker_execution_repository_claim_delegation_delivery
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.ack_delegation_delivery",
        sqlite_worker_execution_repository_ack_delegation_delivery
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.drop_delegation_delivery",
        sqlite_worker_execution_repository_drop_delegation_delivery
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.defer_delegation_delivery",
        sqlite_worker_execution_repository_defer_delegation_delivery
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.release_delegation_delivery",
        sqlite_worker_execution_repository_release_delegation_delivery
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.withdraw_delegation",
        sqlite_worker_execution_repository_withdraw_delegation
    ),
    code!(
        "persistence.sqlite.workers.executions:SQLiteWorkerExecutionRepository.pending_delegation_event",
        sqlite_worker_execution_repository_pending_delegation_event
    ),
];
