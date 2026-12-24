//! `persistence.sqlite.authority.runtime` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.authority.runtime:_derive`
fn derive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let chain = locals.shared("chain");
        if world
            .is_instance(
                &chain.get(),
                &world
                    .look_up("persistence.sqlite.authority.runtime:ApiGenerations")
                    .await?,
            )
            .await?
        {
            return Ok(world.closure(
                "persistence.sqlite.authority.runtime:_derive.<locals>.<lambda>",
                &[],
                derive_lambda,
                vec![Param {
                    name: "n",
                    kind: "",
                    default: None,
                }],
                &[("chain", &chain)],
            ));
        }
        if world
            .is_instance(
                &chain.get(),
                &world
                    .look_up("persistence.sqlite.authority.runtime:RoomGenerations")
                    .await?,
            )
            .await?
        {
            return Ok(world.closure(
                "persistence.sqlite.authority.runtime:_derive.<locals>.<lambda>",
                &[],
                derive_lambda_2,
                vec![Param {
                    name: "n",
                    kind: "",
                    default: None,
                }],
                &[("chain", &chain)],
            ));
        }
        Ok(world.closure(
            "persistence.sqlite.authority.runtime:_derive.<locals>.<lambda>",
            &[],
            derive_lambda_3,
            vec![Param {
                name: "n",
                kind: "",
                default: None,
            }],
            &[("chain", &chain)],
        ))
    })
}

/// `persistence.sqlite.authority.runtime:_derive.<locals>.<lambda>`
fn derive_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let n = locals.take("n");
        let chain = locals.shared("chain");
        Ok(call(
            world,
            "builtins:str",
            Args::new([call(
                world,
                "persistence.sqlite.authority.runtime:api_generation_id",
                Args::new([world.get(&chain.get(), "session_id").await?, n.clone()]),
            )
            .await?]),
        )
        .await?)
    })
}

/// `persistence.sqlite.authority.runtime:_derive.<locals>.<lambda>`
fn derive_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let n = locals.take("n");
        let chain = locals.shared("chain");
        Ok(call(
            world,
            "builtins:str",
            Args::new([call(
                world,
                "persistence.sqlite.authority.runtime:room_session_id",
                Args::new([world.get(&chain.get(), "identity").await?, n.clone()]),
            )
            .await?]),
        )
        .await?)
    })
}

/// `persistence.sqlite.authority.runtime:_derive.<locals>.<lambda>`
fn derive_lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let n = locals.take("n");
        let chain = locals.shared("chain");
        Ok(call(
            world,
            "builtins:str",
            Args::new([call(
                world,
                "persistence.sqlite.authority.runtime:local_session_id",
                Args::new([
                    world.get(&chain.get(), "profile_id").await?,
                    world.get(&chain.get(), "principal_id").await?,
                    call(
                        world,
                        "persistence.sqlite.authority.runtime:generation_request_id",
                        Args::new([world.get(&chain.get(), "base_request_id").await?, n.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?]),
        )
        .await?)
    })
}

/// `persistence.sqlite.authority.runtime:_mutation_call`
fn mutation_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let payload = call(
            world,
            "builtins:getattr",
            Args::new([command.clone(), text("payload"), Val::None]),
        )
        .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("operation"),
                call(
                    world,
                    "builtins:getattr",
                    Args::new([command.clone(), text("operation"), Val::None]),
                )
                .await?,
            );
            new_1.put(
                text("payload"),
                if world
                    .is_true(&call(world, "builtins:callable", Args::new([payload.clone()])).await?)
                    .await?
                {
                    world.call(&payload, "__call__", Args::default()).await?
                } else {
                    Val::None
                },
            );
            new_1.done()
        })
    })
}

/// `persistence.sqlite.authority.runtime:_legacy_prepared`
fn legacy_prepared(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prepared = locals.take("prepared");
        if prepared.is_none() {
            return Ok(Val::None);
        }
        let snapshot = world.get(&prepared, "snapshot").await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("snapshot"), {
                let new_2 = NewDict::default();
                new_2.put(text("receipt"), world.get(&snapshot, "receipt").await?);
                new_2.put(text("target"), world.get(&snapshot, "target").await?);
                new_2.put(
                    text("target_revision"),
                    world.get(&snapshot, "target_revision").await?,
                );
                new_2.done()
            });
            new_1
                .all(&world.get(&prepared, "values").await?, world)
                .await?;
            new_1.done()
        })
    })
}

/// `persistence.sqlite.authority.runtime:_chat_params`
fn chat_params(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let params = locals.take("params");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("request_id"), world.get(&params, "request_id").await?);
            new_1.put(text("operation"), world.get(&params, "operation").await?);
            new_1.put(
                text("payload"),
                call(
                    world,
                    "builtins:dict",
                    Args::new([world.get(&params, "payload").await?]),
                )
                .await?,
            );
            new_1.put(
                text("expected_revision"),
                world.get(&params, "expected_revision").await?,
            );
            new_1.put(
                text("expected_generation"),
                world.get(&params, "expected_generation").await?,
            );
            new_1.done()
        })
    })
}

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.__init__`
fn sqlite_session_runtime_repository_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = locals.take("store");
        world.set(&this, "_store", store.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.begin_epoch`
fn sqlite_session_runtime_repository_begin_epoch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let instance_id = locals.take("instance_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.runtime:_runtime_ends")
                            .await?,
                        "begin_runtime_epoch",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("instance_id", instance_id.clone()),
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

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.prepare_mutation`
fn sqlite_session_runtime_repository_prepare_mutation(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let principal_id = locals.take("principal_id");
        let session_id = locals.take("session_id");
        let request_id = locals.take("request_id");
        let expected_revision = locals.take("expected_revision");
        let command = locals.take("command");
        let expected_generation = locals.take("expected_generation");
        let live_guard = locals.take("live_guard");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut result = Val::None;
        let mut replayed = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4, part_5] = unpack(
                world,
                &world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.runtime:_mutation")
                            .await?,
                        "mutate_runtime_session",
                        Args::new([holder.clone()])
                            .with("epoch", epoch.clone())
                            .with("principal_id", principal_id.clone())
                            .with("session_id", session_id.clone())
                            .with("request_id", request_id.clone())
                            .with("expected_revision", expected_revision.clone())
                            .with("expected_generation", expected_generation.clone())
                            .with("live_guard", live_guard.clone())
                            .with("prepare_only", Val::Bool(true))
                            .all_named(
                                &call(
                                    world,
                                    "persistence.sqlite.authority.runtime:_mutation_call",
                                    Args::new([command.clone()]),
                                )
                                .await?,
                                world,
                            )
                            .await?,
                    )
                    .await?,
            )
            .await?;
            result = part_3;
            let _gone = part_4;
            replayed = part_5;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if world.is_true(&replayed).await? {
            return call(
                world,
                "persistence.sqlite.authority.runtime:MutationOutcome",
                Args::default()
                    .with("result", result.clone())
                    .with("replayed", Val::Bool(true))
                    .with("gone", Val::None),
            )
            .await;
        }
        let snapshot = item(world, &result, &text("snapshot")).await?;
        call(
            world,
            "persistence.sqlite.authority.runtime:LocalSnapshot",
            Args::default()
                .with("receipt", item(world, &snapshot, &text("receipt")).await?)
                .with("target", item(world, &snapshot, &text("target")).await?)
                .with(
                    "target_revision",
                    item(world, &snapshot, &text("target_revision")).await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.mutate`
fn sqlite_session_runtime_repository_mutate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let principal_id = locals.take("principal_id");
        let session_id = locals.take("session_id");
        let request_id = locals.take("request_id");
        let expected_revision = locals.take("expected_revision");
        let command = locals.take("command");
        let expected_generation = locals.take("expected_generation");
        let live_guard = locals.take("live_guard");
        let history = locals.take("history");
        let prepared = locals.take("prepared");
        let media_root = locals.take("media_root");
        let owner = locals.take("owner");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut result = Val::None;
        let mut gone = Val::None;
        let mut replayed = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4, part_5] = unpack(
                world,
                &world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.runtime:_mutation")
                            .await?,
                        "mutate_runtime_session",
                        Args::new([holder.clone()])
                            .with("epoch", epoch.clone())
                            .with("principal_id", principal_id.clone())
                            .with("session_id", session_id.clone())
                            .with("request_id", request_id.clone())
                            .with("expected_revision", expected_revision.clone())
                            .with("expected_generation", expected_generation.clone())
                            .with("live_guard", live_guard.clone())
                            .with("history", history.clone())
                            .with(
                                "prepared",
                                call(
                                    world,
                                    "persistence.sqlite.authority.runtime:_legacy_prepared",
                                    Args::new([prepared.clone()]),
                                )
                                .await?,
                            )
                            .with("media_root", media_root.clone())
                            .with("owner", owner.clone())
                            .with(
                                "profile_dir",
                                world.get(&this, "_store.scope.profile_dir").await?,
                            )
                            .all_named(
                                &call(
                                    world,
                                    "persistence.sqlite.authority.runtime:_mutation_call",
                                    Args::new([command.clone()]),
                                )
                                .await?,
                                world,
                            )
                            .await?,
                    )
                    .await?,
            )
            .await?;
            result = part_3;
            gone = part_4;
            replayed = part_5;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.authority.runtime:MutationOutcome",
            Args::default()
                .with("result", result.clone())
                .with("replayed", replayed.clone())
                .with("gone", gone.clone()),
        )
        .await
    })
}

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.defer_model_pick`
fn sqlite_session_runtime_repository_defer_model_pick(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let key = locals.take("key");
        let digest = locals.take("digest");
        let session_id = locals.take("session_id");
        let pick = locals.take("pick");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.runtime:_runtime_picks")
                            .await?,
                        "defer_pick",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with("key", key.clone())
                        .with("digest", digest.clone())
                        .with("session_id", session_id.clone())
                        .with("operation", world.get(&pick, "operation").await?)
                        .with("principal_id", world.get(&pick, "principal_id").await?)
                        .with("request_id", world.get(&pick, "request_id").await?)
                        .with(
                            "payload",
                            call(
                                world,
                                "builtins:dict",
                                Args::new([world.get(&pick, "payload").await?]),
                            )
                            .await?,
                        )
                        .with("shown", world.get(&pick, "shown").await?),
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

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.forget_deferred_pick`
fn sqlite_session_runtime_repository_forget_deferred_pick(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let stored = locals.take("stored");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite.authority.runtime:_runtime_picks")
                        .await?,
                    "forget_deferred_pick",
                    Args::new([
                        world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?,
                        session_id.clone(),
                        stored.clone(),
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

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.mark_deferred_pick_asked`
fn sqlite_session_runtime_repository_mark_deferred_pick_asked(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let stored = locals.take("stored");
        let confirm = locals.take("confirm");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite.authority.runtime:_runtime_picks")
                        .await?,
                    "mark_deferred_pick_asked",
                    Args::new([
                        world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?,
                        session_id.clone(),
                        stored.clone(),
                        confirm.clone(),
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

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.replace_deferred_pick`
fn sqlite_session_runtime_repository_replace_deferred_pick(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let stored = locals.take("stored");
        let pick = locals.take("pick");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.runtime:_runtime_picks")
                            .await?,
                        "replace_deferred_pick",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            session_id.clone(),
                            stored.clone(),
                            call(world, "builtins:dict", Args::new([pick.clone()])).await?,
                        ]),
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

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.commit_chat_pick`
fn sqlite_session_runtime_repository_commit_chat_pick(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let key = locals.take("key");
        let digest = locals.take("digest");
        let session_id = locals.take("session_id");
        let params = locals.take("params");
        let result = locals.take("result");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.runtime:_runtime_picks")
                            .await?,
                        "commit_chat_pick",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with("key", key.clone())
                        .with("digest", digest.clone())
                        .with("session_id", session_id.clone())
                        .with(
                            "params",
                            call(
                                world,
                                "persistence.sqlite.authority.runtime:_chat_params",
                                Args::new([params.clone()]),
                            )
                            .await?,
                        )
                        .with(
                            "result",
                            call(world, "builtins:dict", Args::new([result.clone()])).await?,
                        ),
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

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.commit_refreshed_policy`
fn sqlite_session_runtime_repository_commit_refreshed_policy(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let session_id = locals.take("session_id");
        let old = locals.take("old");
        let new = locals.take("new");
        let generation = locals.take("generation");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.runtime:_runtime_picks")
                            .await?,
                        "commit_refreshed_policy",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with("session_id", session_id.clone())
                        .with(
                            "old",
                            call(world, "builtins:dict", Args::new([old.clone()])).await?,
                        )
                        .with(
                            "new",
                            call(world, "builtins:dict", Args::new([new.clone()])).await?,
                        )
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

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.store_viewer_close`
fn sqlite_session_runtime_repository_store_viewer_close(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let session_id = locals.take("session_id");
        let record = locals.take("record");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite.authority.runtime:_runtime_ends")
                        .await?,
                    "_persist_close",
                    Args::new([world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?])
                    .with("epoch", epoch.clone())
                    .with("session_id", session_id.clone())
                    .with("record", record.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.forget_viewer_close`
fn sqlite_session_runtime_repository_forget_viewer_close(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let session_id = locals.take("session_id");
        let record = locals.take("record");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.runtime:_runtime_ends")
                            .await?,
                        "forget_persisted_close",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with("session_id", session_id.clone())
                        .with("record", record.clone()),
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

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.forget_finished_viewer_closes`
fn sqlite_session_runtime_repository_forget_finished_viewer_closes(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.runtime:_runtime_ends")
                            .await?,
                        "forget_finished_closes",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone()),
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

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.end_unless_ledger_busy`
fn sqlite_session_runtime_repository_end_unless_ledger_busy(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let session_key = locals.take("session_key");
        let end_reason = locals.take("end_reason");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.runtime:_runtime_ends")
                            .await?,
                        "_end_unless_ledger_busy",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            session_id.clone(),
                            session_key.clone(),
                            end_reason.clone(),
                        ]),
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

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.end_after_settlement`
fn sqlite_session_runtime_repository_end_after_settlement(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let session_id = locals.take("session_id");
        let admission_id = locals.take("admission_id");
        let generation = locals.take("generation");
        let admission_epoch = locals.take("admission_epoch");
        let reason = locals.take("reason");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.runtime:_runtime_ends")
                            .await?,
                        "finalize_webhook",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with("session_id", session_id.clone())
                        .with("admission_id", admission_id.clone())
                        .with("generation", generation.clone())
                        .with("admission_epoch", admission_epoch.clone())
                        .with("reason", reason.clone()),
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

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.current_epoch`
fn sqlite_session_runtime_repository_current_epoch(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.runtime:_runtime_ends")
                            .await?,
                        "current_epoch",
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

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.has_mutation_receipt`
fn sqlite_session_runtime_repository_has_mutation_receipt(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let principal_id = locals.take("principal_id");
        let session_id = locals.take("session_id");
        let request_id = locals.take("request_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.runtime:_runtime_retirement")
                            .await?,
                        "has_mutation_receipt",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            principal_id.clone(),
                            session_id.clone(),
                            request_id.clone(),
                        ]),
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

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.deferred_pick`
fn sqlite_session_runtime_repository_deferred_pick(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let mut stored = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            stored = world
                .call(
                    &world
                        .look_up("persistence.sqlite.authority.runtime:_runtime_picks")
                        .await?,
                    "deferred_pick",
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
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if stored.is_none() {
            Val::None
        } else {
            call(
                world,
                "persistence.sqlite.authority.runtime:StoredDeferredPick",
                Args::default()
                    .with(
                        "pick",
                        call(world, "json:loads", Args::new([stored.clone()])).await?,
                    )
                    .with("stored", stored.clone()),
            )
            .await?
        })
    })
}

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.prepare_chat_pick`
fn sqlite_session_runtime_repository_prepare_chat_pick(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let key = locals.take("key");
        let digest = locals.take("digest");
        let session_id = locals.take("session_id");
        let params = locals.take("params");
        let mut prepared = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            prepared = world
                .call(
                    &world
                        .look_up("persistence.sqlite.authority.runtime:_runtime_picks")
                        .await?,
                    "prepare_chat_pick",
                    Args::new([world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?])
                    .with("epoch", epoch.clone())
                    .with("key", key.clone())
                    .with("digest", digest.clone())
                    .with("session_id", session_id.clone())
                    .with(
                        "params",
                        call(
                            world,
                            "persistence.sqlite.authority.runtime:_chat_params",
                            Args::new([params.clone()]),
                        )
                        .await?,
                    ),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if contains(world, &prepared, &text("receipt")).await? {
            return item(world, &prepared, &text("receipt")).await;
        }
        let row = item(world, &prepared, &text("row")).await?;
        call(
            world,
            "persistence.sqlite.authority.runtime:SessionRuntimeState",
            Args::default()
                .with(
                    "revision",
                    item(world, &row, &text("runtime_revision")).await?,
                )
                .with(
                    "generation",
                    item(world, &row, &text("runtime_generation")).await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.policy_picks`
fn sqlite_session_runtime_repository_policy_picks(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.runtime:_runtime_picks")
                            .await?,
                        "policy_picks",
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

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.retired_session`
fn sqlite_session_runtime_repository_retired_session(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.runtime:_runtime_retirement")
                            .await?,
                        "retired_session",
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

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.first_generation`
fn sqlite_session_runtime_repository_first_generation(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chain = locals.take("chain");
        let pinned = locals.take("pinned");
        let start = locals.take("start");
        let mut generation = Val::None;
        let mut sid = Val::None;
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4, part_5] = unpack(
                world,
                &world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.runtime:_runtime_retirement")
                            .await?,
                        "first_generation",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            call(
                                world,
                                "persistence.sqlite.authority.runtime:_derive",
                                Args::new([chain.clone()]),
                            )
                            .await?,
                        ])
                        .with(
                            "pinned",
                            if pinned.is_none() {
                                Val::None
                            } else {
                                Val::tuple([
                                    world.get(&pinned, "principal_id").await?,
                                    world.get(&pinned, "request_id").await?,
                                ])
                            },
                        )
                        .with("start", start.clone()),
                    )
                    .await?,
            )
            .await?;
            generation = part_3;
            sid = part_4;
            row = part_5;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.authority.runtime:GenerationPick",
            Args::default()
                .with("generation", generation.clone())
                .with("session_id", sid.clone())
                .with(
                    "row",
                    if row.is_none() {
                        Val::None
                    } else {
                        call(
                            world,
                            "persistence.sqlite.authority.runtime:GenerationRow",
                            Args::default()
                                .with("title", item(world, &row, &Val::Int(0)).await?)
                                .with("source", item(world, &row, &Val::Int(1)).await?)
                                .with(
                                    "archived",
                                    call(
                                        world,
                                        "builtins:bool",
                                        Args::new([item(world, &row, &Val::Int(2)).await?]),
                                    )
                                    .await?,
                                ),
                        )
                        .await?
                    },
                ),
        )
        .await
    })
}

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.expiring_retirements`
fn sqlite_session_runtime_repository_expiring_retirements(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_ids = locals.take("session_ids");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.runtime:_runtime_retirement")
                            .await?,
                        "expiring_retirements",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            session_ids.clone(),
                        ]),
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

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.viewer_close`
fn sqlite_session_runtime_repository_viewer_close(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.runtime:_runtime_ends")
                            .await?,
                        "stored_close",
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

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.viewer_closes`
fn sqlite_session_runtime_repository_viewer_closes(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:sorted",
                    Args::new([world
                        .call(
                            &world
                                .look_up("persistence.sqlite.authority.runtime:_runtime_ends")
                                .await?,
                            "stored_closes",
                            Args::new([world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?]),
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

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.pending_ledger_status`
fn sqlite_session_runtime_repository_pending_ledger_status(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.runtime:_runtime_ends")
                            .await?,
                        "pending_ledger_status",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            session_key.clone(),
                        ]),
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

/// `persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.delete_footprint`
fn sqlite_session_runtime_repository_delete_footprint(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let owner = locals.take("owner");
        let mut targets = Val::None;
        let mut children = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.runtime:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4] = unpack(
                world,
                &world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.runtime:_runtime_guards")
                            .await?,
                        "delete_footprint",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            session_id.clone(),
                            owner.clone(),
                        ]),
                    )
                    .await?,
            )
            .await?;
            targets = part_3;
            children = part_4;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.authority.runtime:DeleteFootprint",
            Args::default()
                .with(
                    "targets",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_5 = Vec::new();
                            let mut each_6 = Each::of(world, &targets).await?;
                            while let Some(thing_7) = each_6.next(world).await? {
                                let sid = thing_7;
                                all_5.push(
                                    call(
                                        world,
                                        "persistence.sqlite.authority.runtime:SessionId",
                                        Args::new([sid.clone()]),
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
                    "children",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_8 = Vec::new();
                            let mut each_9 = Each::of(world, &children).await?;
                            while let Some(thing_10) = each_9.next(world).await? {
                                let sid = thing_10;
                                all_8.push(
                                    call(
                                        world,
                                        "persistence.sqlite.authority.runtime:SessionId",
                                        Args::new([sid.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_8
                        })]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("persistence.sqlite.authority.runtime:_derive", derive),
    code!(
        "persistence.sqlite.authority.runtime:_mutation_call",
        mutation_call
    ),
    code!(
        "persistence.sqlite.authority.runtime:_legacy_prepared",
        legacy_prepared
    ),
    code!(
        "persistence.sqlite.authority.runtime:_chat_params",
        chat_params
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.__init__",
        sqlite_session_runtime_repository_init
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.begin_epoch",
        sqlite_session_runtime_repository_begin_epoch
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.prepare_mutation",
        sqlite_session_runtime_repository_prepare_mutation
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.mutate",
        sqlite_session_runtime_repository_mutate
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.defer_model_pick",
        sqlite_session_runtime_repository_defer_model_pick
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.forget_deferred_pick",
        sqlite_session_runtime_repository_forget_deferred_pick
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.mark_deferred_pick_asked",
        sqlite_session_runtime_repository_mark_deferred_pick_asked
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.replace_deferred_pick",
        sqlite_session_runtime_repository_replace_deferred_pick
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.commit_chat_pick",
        sqlite_session_runtime_repository_commit_chat_pick
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.commit_refreshed_policy",
        sqlite_session_runtime_repository_commit_refreshed_policy
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.store_viewer_close",
        sqlite_session_runtime_repository_store_viewer_close
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.forget_viewer_close",
        sqlite_session_runtime_repository_forget_viewer_close
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.forget_finished_viewer_closes",
        sqlite_session_runtime_repository_forget_finished_viewer_closes
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.end_unless_ledger_busy",
        sqlite_session_runtime_repository_end_unless_ledger_busy
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.end_after_settlement",
        sqlite_session_runtime_repository_end_after_settlement
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.current_epoch",
        sqlite_session_runtime_repository_current_epoch
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.has_mutation_receipt",
        sqlite_session_runtime_repository_has_mutation_receipt
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.deferred_pick",
        sqlite_session_runtime_repository_deferred_pick
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.prepare_chat_pick",
        sqlite_session_runtime_repository_prepare_chat_pick
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.policy_picks",
        sqlite_session_runtime_repository_policy_picks
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.retired_session",
        sqlite_session_runtime_repository_retired_session
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.first_generation",
        sqlite_session_runtime_repository_first_generation
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.expiring_retirements",
        sqlite_session_runtime_repository_expiring_retirements
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.viewer_close",
        sqlite_session_runtime_repository_viewer_close
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.viewer_closes",
        sqlite_session_runtime_repository_viewer_closes
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.pending_ledger_status",
        sqlite_session_runtime_repository_pending_ledger_status
    ),
    code!(
        "persistence.sqlite.authority.runtime:SQLiteSessionRuntimeRepository.delete_footprint",
        sqlite_session_runtime_repository_delete_footprint
    ),
];
