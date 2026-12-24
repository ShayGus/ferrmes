//! `persistence.sqlite.authority.admissions` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.authority.admissions:_record`
fn record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        if row.is_none() {
            return Ok(Val::None);
        }
        call(
            world,
            "persistence.sqlite.authority.admissions:AdmissionRecord",
            Args::default()
                .all_named(
                    &{
                        let new_1 = NewDict::default();
                        let mut each_2 = Each::of(
                            world,
                            &world
                                .look_up("persistence.sqlite.authority.admissions:_RECORD_FIELDS")
                                .await?,
                        )
                        .await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let name = thing_3;
                            new_1.put(name.clone(), item(world, &row, &name).await?);
                        }
                        new_1.done()
                    },
                    world,
                )
                .await?,
        )
        .await
    })
}

/// `persistence.sqlite.authority.admissions:_claimed`
fn claimed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        call(
            world,
            "persistence.sqlite.authority.admissions:ClaimedAdmission",
            Args::default()
                .all_named(
                    &{
                        let new_1 = NewDict::default();
                        let mut each_2 = Each::of(
                            world,
                            &world
                                .look_up("persistence.sqlite.authority.admissions:_RECORD_FIELDS")
                                .await?,
                        )
                        .await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let name = thing_3;
                            new_1.put(name.clone(), item(world, &row, &name).await?);
                        }
                        new_1.done()
                    },
                    world,
                )
                .await?
                .with(
                    "transcript_mark",
                    item(world, &row, &text("transcript_mark")).await?,
                )
                .with(
                    "queued_owner_epoch",
                    item(world, &row, &text("queued_owner_epoch")).await?,
                )
                .with(
                    "batch",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_4 = Vec::new();
                            let mut each_5 = Each::of(
                                world,
                                &world
                                    .call(&row, "get", Args::new([text("batch"), Val::tuple([])]))
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_6) = each_5.next(world).await? {
                                let sibling = thing_6;
                                all_4.push(
                                    call(
                                        world,
                                        "persistence.sqlite.authority.admissions:_claimed",
                                        Args::new([sibling.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_4
                        })]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.__init__`
fn sqlite_admission_repository_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = locals.take("store");
        world.set(&this, "_store", store.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.admit`
fn sqlite_admission_repository_admit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let principal_id = locals.take("principal_id");
        let session_id = locals.take("session_id");
        let request_id = locals.take("request_id");
        let payload = locals.take("payload");
        let intent = locals.take("intent");
        let gate = locals.take("gate");
        let replaces = locals.take("replaces");
        let supersedes = locals.take("supersedes");
        let api_target = locals.take("api_target");
        let rewrite = locals.take("rewrite");
        let hosted = locals.take("hosted");
        let fold = locals.take("fold");
        let resumes_hold = locals.take("resumes_hold");
        let inherits_hold_from = locals.take("inherits_hold_from");
        let hold_result = locals.take("hold_result");
        let mut row = Val::None;
        let mut created = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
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
                            .look_up("persistence.sqlite.authority.admissions:store")
                            .await?,
                        "admit_session_input",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with("principal_id", principal_id.clone())
                        .with("session_id", session_id.clone())
                        .with("request_id", request_id.clone())
                        .with("payload", payload.clone())
                        .with("intent", intent.clone())
                        .with("gate", gate.clone())
                        .with("replaces", replaces.clone())
                        .with("supersedes", supersedes.clone())
                        .with("api_target", api_target.clone())
                        .with("rewrite", rewrite.clone())
                        .with("hosted", hosted.clone())
                        .with("fold", fold.clone())
                        .with("resumes_hold", resumes_hold.clone())
                        .with("inherits_hold_from", inherits_hold_from.clone())
                        .with("hold_result", hold_result.clone()),
                    )
                    .await?,
            )
            .await?;
            row = part_3;
            created = part_4;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::tuple([
            call(
                world,
                "persistence.sqlite.authority.admissions:_record",
                Args::new([row.clone()]),
            )
            .await?,
            created.clone(),
        ]))
    })
}

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.claim`
fn sqlite_admission_repository_claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let session_id = locals.take("session_id");
        let gate = locals.take("gate");
        let head = locals.take("head");
        let batch = locals.take("batch");
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            row = world
                .call(
                    &world
                        .look_up("persistence.sqlite.authority.admissions:store")
                        .await?,
                    "claim_session_input",
                    Args::new([world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?])
                    .with("epoch", epoch.clone())
                    .with("session_id", session_id.clone())
                    .with("gate", gate.clone())
                    .with(
                        "head",
                        if is_same(
                            &head,
                            &world
                                .look_up("persistence.sqlite.authority.admissions:ANY_HEAD")
                                .await?,
                        ) {
                            world
                                .get(
                                    &world
                                        .look_up("persistence.sqlite.authority.admissions:store")
                                        .await?,
                                    "_ANY_HEAD",
                                )
                                .await?
                        } else {
                            head.clone()
                        },
                    )
                    .with("batch", batch.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(
            if row.is_none() || matches!(row.clone(), Val::Bool(false)) {
                row.clone()
            } else {
                call(
                    world,
                    "persistence.sqlite.authority.admissions:_claimed",
                    Args::new([row.clone()]),
                )
                .await?
            },
        )
    })
}

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.return_claim`
fn sqlite_admission_repository_return_claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let admission_id = locals.take("admission_id");
        let generation = locals.take("generation");
        let queued_owner_epoch = locals.take("queued_owner_epoch");
        let batch = locals.take("batch");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.authority.admissions:_record",
                    Args::new([world
                        .call(
                            &world
                                .look_up("persistence.sqlite.authority.admissions:store")
                                .await?,
                            "return_session_claim",
                            Args::new([world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?])
                            .with("epoch", epoch.clone())
                            .with("admission_id", admission_id.clone())
                            .with("generation", generation.clone())
                            .with("queued_owner_epoch", queued_owner_epoch.clone())
                            .with("batch", batch.clone()),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.settle`
fn sqlite_admission_repository_settle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let admission_id = locals.take("admission_id");
        let generation = locals.take("generation");
        let outcome = locals.take("outcome");
        let result = locals.take("result");
        let transfers = locals.take("transfers");
        let boundary = locals.take("boundary");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.authority.admissions:_record",
                    Args::new([world
                        .call(
                            &world
                                .look_up("persistence.sqlite.authority.admissions:store")
                                .await?,
                            "settle_session_input",
                            Args::new([world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?])
                            .with("epoch", epoch.clone())
                            .with("admission_id", admission_id.clone())
                            .with("generation", generation.clone())
                            .with("outcome", outcome.clone())
                            .with("result", result.clone())
                            .with("_transfers", transfers.clone())
                            .with("boundary", boundary.clone()),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.cancel`
fn sqlite_admission_repository_cancel(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let admission_id = locals.take("admission_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.authority.admissions:_record",
                    Args::new([world
                        .call(
                            &world
                                .look_up("persistence.sqlite.authority.admissions:store")
                                .await?,
                            "cancel_session_input",
                            Args::new([world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?])
                            .with("epoch", epoch.clone())
                            .with("admission_id", admission_id.clone()),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.hold_queue`
fn sqlite_admission_repository_hold_queue(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let session_id = locals.take("session_id");
        let request_ids = locals.take("request_ids");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:store")
                            .await?,
                        "hold_session_queue",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with("session_id", session_id.clone())
                        .with("request_ids", request_ids.clone()),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.release_queue_hold`
fn sqlite_admission_repository_release_queue_hold(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let session_id = locals.take("session_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:store")
                            .await?,
                        "release_session_queue_hold",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with("session_id", session_id.clone()),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.steer`
fn sqlite_admission_repository_steer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let admission_id = locals.take("admission_id");
        let generation = locals.take("generation");
        let mut row = Val::None;
        let mut created = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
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
                            .look_up("persistence.sqlite.authority.admissions:store")
                            .await?,
                        "steer_session_input",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with("admission_id", admission_id.clone())
                        .with("generation", generation.clone()),
                    )
                    .await?,
            )
            .await?;
            row = part_3;
            created = part_4;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::tuple([
            call(
                world,
                "persistence.sqlite.authority.admissions:_record",
                Args::new([row.clone()]),
            )
            .await?,
            created.clone(),
        ]))
    })
}

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.revert_steer`
fn sqlite_admission_repository_revert_steer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let admission_id = locals.take("admission_id");
        let generation = locals.take("generation");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:store")
                            .await?,
                        "revert_steer_input",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with("admission_id", admission_id.clone())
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.mark_unknown`
fn sqlite_admission_repository_mark_unknown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let admission_id = locals.take("admission_id");
        let generation = locals.take("generation");
        let transfers = locals.take("transfers");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:owner")
                            .await?,
                        "_mark_unknown",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with("admission_id", admission_id.clone())
                        .with("generation", generation.clone())
                        .with("transfers", transfers.clone()),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.record_wait`
fn sqlite_admission_repository_record_wait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let admission_id = locals.take("admission_id");
        let generation = locals.take("generation");
        let first_observed_at = locals.take("first_observed_at");
        let deadline_at = locals.take("deadline_at");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:store")
                            .await?,
                        "record_session_wait",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with("admission_id", admission_id.clone())
                        .with("generation", generation.clone())
                        .with("first_observed_at", first_observed_at.clone())
                        .with("deadline_at", deadline_at.clone()),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.clear_wait`
fn sqlite_admission_repository_clear_wait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let admission_id = locals.take("admission_id");
        let generation = locals.take("generation");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:store")
                            .await?,
                        "clear_session_wait",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with("admission_id", admission_id.clone())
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.rehome_queued`
fn sqlite_admission_repository_rehome_queued(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let old_session_id = locals.take("old_session_id");
        let new_session_id = locals.take("new_session_id");
        let principal_prefix = locals.take("principal_prefix");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:store")
                            .await?,
                        "rehome_queued_inputs",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with("old_session_id", old_session_id.clone())
                        .with("new_session_id", new_session_id.clone())
                        .with("principal_prefix", principal_prefix.clone()),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.retarget_local_automation`
fn sqlite_admission_repository_retarget_local_automation(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let session_id = locals.take("session_id");
        let principal_id = locals.take("principal_id");
        let old_targets = locals.take("old_targets");
        let new_target = locals.take("new_target");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:store")
                            .await?,
                        "retarget_local_automation",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with("session_id", session_id.clone())
                        .with("principal_id", principal_id.clone())
                        .with(
                            "old_targets",
                            call(world, "builtins:list", Args::new([old_targets.clone()])).await?,
                        )
                        .with("new_target", new_target.clone()),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.recover`
fn sqlite_admission_repository_recover(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:store")
                            .await?,
                        "recover_session_inputs",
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.resolve_unknown`
fn sqlite_admission_repository_resolve_unknown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let admission_id = locals.take("admission_id");
        let generation = locals.take("generation");
        let notice = locals.take("notice");
        let captured = locals.take("captured");
        let owner_settle = locals.take("owner_settle");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.authority.admissions:_record",
                    Args::new([world
                        .call(
                            &world
                                .look_up("persistence.sqlite.authority.admissions:store")
                                .await?,
                            "resolve_unknown_session_input",
                            Args::new([world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?])
                            .with("epoch", epoch.clone())
                            .with("admission_id", admission_id.clone())
                            .with("generation", generation.clone())
                            .with("notice", notice.clone())
                            .with(
                                "_captured",
                                if captured.is_none() {
                                    Val::None
                                } else {
                                    Val::tuple([
                                        world.get(&captured, "outcome").await?,
                                        call(
                                            world,
                                            "builtins:dict",
                                            Args::new([world.get(&captured, "result").await?]),
                                        )
                                        .await?,
                                    ])
                                },
                            )
                            .with("owner_settle", owner_settle.clone()),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.compact_api_payloads`
fn sqlite_admission_repository_compact_api_payloads(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let admission_ids = locals.take("admission_ids");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:owner")
                            .await?,
                        "compact_api_payloads",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            call(world, "builtins:list", Args::new([admission_ids.clone()]))
                                .await?,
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.unheld_media`
fn sqlite_admission_repository_unheld_media(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let references = locals.take("references");
        let after_id = locals.take("after_id");
        let retain_history = locals.take("retain_history");
        let media_root = locals.take("media_root");
        let mut candidates = Val::None;
        let mut held = Val::None;
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "persistence.sqlite.authority.admissions:refused",
                Args::default(),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                let [part_4, part_5] = unpack(
                    world,
                    &world
                        .call(
                            &world
                                .look_up("persistence.sqlite.authority.admissions:media")
                                .await?,
                            "unheld_media",
                            Args::new([
                                world
                                    .call(
                                        &world.get(&this, "_store").await?,
                                        "holder",
                                        Args::default(),
                                    )
                                    .await?,
                                call(world, "builtins:list", Args::new([references.clone()]))
                                    .await?,
                            ])
                            .with("after_id", after_id.clone())
                            .with("retain_history", retain_history.clone())
                            .with("media_root", media_root.clone()),
                        )
                        .await?,
                )
                .await?;
                candidates = part_4;
                held = part_5;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_2, done_3).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &Val::tuple([
                    world.name("builtins:KeyError")?,
                    world.name("builtins:TypeError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_6.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.authority.admissions:PermanentStoreError",
                            Args::new([{
                                let mut shown_7 = String::new();
                                shown_7.push_str("admission media reference is corrupt: ");
                                shown_7 += &shown(world, &exc, 'r', "").await?;
                                Val::from(shown_7)
                            }]),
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
        call(
            world,
            "persistence.sqlite.authority.admissions:UnheldMedia",
            Args::default()
                .with(
                    "candidates",
                    call(world, "builtins:tuple", Args::new([candidates.clone()])).await?,
                )
                .with(
                    "held",
                    call(world, "builtins:frozenset", Args::new([held.clone()])).await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.record_retired_media`
fn sqlite_admission_repository_record_retired_media(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let references = locals.take("references");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite.authority.admissions:media")
                        .await?,
                    "record_retired_media",
                    Args::new([
                        world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?,
                        references.clone(),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.drop_retired_candidates`
fn sqlite_admission_repository_drop_retired_candidates(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let keys = locals.take("keys");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite.authority.admissions:media")
                        .await?,
                    "drop_retired_candidates",
                    Args::new([
                        world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?,
                        keys.clone(),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.find`
fn sqlite_admission_repository_find(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let principal_id = locals.take("principal_id");
        let session_id = locals.take("session_id");
        let request_id = locals.take("request_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.authority.admissions:_record",
                    Args::new([world
                        .call(
                            &world
                                .look_up("persistence.sqlite.authority.admissions:store")
                                .await?,
                            "find_session_admission",
                            Args::new([world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?])
                            .with("principal_id", principal_id.clone())
                            .with("session_id", session_id.clone())
                            .with("request_id", request_id.clone()),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.match`
fn sqlite_admission_repository_match(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let request_id = locals.take("request_id");
        let admission_id = locals.take("admission_id");
        let principal_id = locals.take("principal_id");
        let session_id = locals.take("session_id");
        let include_retired = locals.take("include_retired");
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = world
                .call(
                    &world
                        .look_up("persistence.sqlite.authority.admissions:owner")
                        .await?,
                    "match_admissions",
                    Args::new([world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?])
                    .with("include_retired", include_retired.clone())
                    .with("request_id", request_id.clone())
                    .with("admission_id", admission_id.clone())
                    .with("principal_id", principal_id.clone())
                    .with("session_id", session_id.clone()),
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
                        "persistence.sqlite.authority.admissions:_record",
                        Args::new([row.clone()]),
                    )
                    .await?,
                );
            }
            all_3
        }))
    })
}

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.list`
fn sqlite_admission_repository_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let pending_only = locals.take("pending_only");
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = world
                .call(
                    &world
                        .look_up("persistence.sqlite.authority.admissions:store")
                        .await?,
                    "list_session_admissions",
                    Args::new([world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?])
                    .with("session_id", session_id.clone())
                    .with("pending_only", pending_only.clone()),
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
                        "persistence.sqlite.authority.admissions:_record",
                        Args::new([row.clone()]),
                    )
                    .await?,
                );
            }
            all_3
        }))
    })
}

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.get`
fn sqlite_admission_repository_get(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let admission_id = locals.take("admission_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.authority.admissions:_record",
                    Args::new([world
                        .call(
                            &world
                                .look_up("persistence.sqlite.authority.admissions:store")
                                .await?,
                            "get_session_admission",
                            Args::new([world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?])
                            .with("admission_id", admission_id.clone()),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.queue_hold`
fn sqlite_admission_repository_queue_hold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:store")
                            .await?,
                        "queue_hold",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("session_id", session_id.clone()),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.wait`
fn sqlite_admission_repository_wait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let admission_id = locals.take("admission_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:store")
                            .await?,
                        "read_session_wait",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("admission_id", admission_id.clone()),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.latest_admission`
fn sqlite_admission_repository_latest_admission(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let payload_marker = locals.take("payload_marker");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.authority.admissions:_record",
                    Args::new([world
                        .call(
                            &world
                                .look_up("persistence.sqlite.authority.admissions:store")
                                .await?,
                            "latest_session_admission",
                            Args::new([world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?])
                            .with("session_id", session_id.clone())
                            .with("payload_marker", payload_marker.clone()),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.settled_result`
fn sqlite_admission_repository_settled_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let admission_id = locals.take("admission_id");
        let epoch = locals.take("epoch");
        let generation = locals.take("generation");
        if !equal(
            world,
            &Val::Bool(epoch.is_none()),
            &Val::Bool(generation.is_none()),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "settled_result takes epoch and generation together or not at all",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let mut found = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if epoch.is_none() {
                found = world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:owner")
                            .await?,
                        "admission_result",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            admission_id.clone(),
                        ]),
                    )
                    .await?;
            } else {
                found = world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:owner")
                            .await?,
                        "finish_result_precheck",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with("admission_id", admission_id.clone())
                        .with("generation", generation.clone()),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if found.is_none() {
            Val::None
        } else {
            call(
                world,
                "persistence.sqlite.authority.admissions:AdmissionResult",
                Args::default()
                    .with(
                        "record",
                        call(
                            world,
                            "persistence.sqlite.authority.admissions:_record",
                            Args::new([item(world, &found, &Val::Int(0)).await?]),
                        )
                        .await?,
                    )
                    .with("result", item(world, &found, &Val::Int(1)).await?),
            )
            .await?
        })
    })
}

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.retired_replay`
fn sqlite_admission_repository_retired_replay(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let principal_id = locals.take("principal_id");
        let session_id = locals.take("session_id");
        let request_id = locals.take("request_id");
        let payload = locals.take("payload");
        let intent = locals.take("intent");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.authority.admissions:_record",
                    Args::new([call(
                        world,
                        "persistence.sqlite.authority.admissions:retry_terminal_admission",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with("principal_id", principal_id.clone())
                        .with("session_id", session_id.clone())
                        .with("request_id", request_id.clone())
                        .with("payload", payload.clone())
                        .with("intent", intent.clone()),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.pending_targets`
fn sqlite_admission_repository_pending_targets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let statuses = locals.take("statuses");
        let principal_id = locals.take("principal_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:owner")
                            .await?,
                        "pending_targets",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("statuses", statuses.clone())
                        .with("principal_id", principal_id.clone()),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.list_unknown`
fn sqlite_admission_repository_list_unknown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &world
                        .call(
                            &world
                                .look_up("persistence.sqlite.authority.admissions:owner")
                                .await?,
                            "list_unknown",
                            Args::new([world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let row = thing_5;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.authority.admissions:_record",
                            Args::new([row.clone()]),
                        )
                        .await?,
                    );
                }
                all_3
            })));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.has_pending`
fn sqlite_admission_repository_has_pending(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_ids = locals.take("session_ids");
        let statuses = locals.take("statuses");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:owner")
                            .await?,
                        "has_pending",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with(
                            "session_ids",
                            call(world, "builtins:tuple", Args::new([session_ids.clone()])).await?,
                        )
                        .with("statuses", statuses.clone()),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.ledger_busy`
fn sqlite_admission_repository_ledger_busy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let target = locals.take("target");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:owner")
                            .await?,
                        "_busy",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            session_id.clone(),
                            target.clone(),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.webhook_ingress_payloads`
fn sqlite_admission_repository_webhook_ingress_payloads(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.take("chat_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:owner")
                            .await?,
                        "webhook_ingress_payloads",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            chat_id.clone(),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.unfinalized_webhook_admissions`
fn sqlite_admission_repository_unfinalized_webhook_admissions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:owner")
                            .await?,
                        "unfinalized_webhook_admissions",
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.terminal_ids`
fn sqlite_admission_repository_terminal_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let admission_ids = locals.take("admission_ids");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:owner")
                            .await?,
                        "terminal_ids",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            admission_ids.clone(),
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.api_compaction_candidates`
fn sqlite_admission_repository_api_compaction_candidates(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:owner")
                            .await?,
                        "api_compaction_candidates",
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.history_mentions`
fn sqlite_admission_repository_history_mentions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let references = locals.take("references");
        let mut watermark = Val::None;
        let mut mentioned = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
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
                            .look_up("persistence.sqlite.authority.admissions:media")
                            .await?,
                        "history_mentions",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            call(world, "builtins:list", Args::new([references.clone()])).await?,
                        ]),
                    )
                    .await?,
            )
            .await?;
            watermark = part_3;
            mentioned = part_4;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::tuple([
            watermark.clone(),
            call(world, "builtins:frozenset", Args::new([mentioned.clone()])).await?,
        ]))
    })
}

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.settled_media`
fn sqlite_admission_repository_settled_media(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:media")
                            .await?,
                        "settled_media",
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

/// `persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.retired_candidates`
fn sqlite_admission_repository_retired_candidates(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let kind = locals.take("kind");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.admissions:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.admissions:media")
                            .await?,
                        "retired_candidates",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            kind.clone(),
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

pub(super) static NAMES: Names = &[
    code!("persistence.sqlite.authority.admissions:_record", record),
    code!("persistence.sqlite.authority.admissions:_claimed", claimed),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.__init__",
        sqlite_admission_repository_init
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.admit",
        sqlite_admission_repository_admit
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.claim",
        sqlite_admission_repository_claim
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.return_claim",
        sqlite_admission_repository_return_claim
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.settle",
        sqlite_admission_repository_settle
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.cancel",
        sqlite_admission_repository_cancel
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.hold_queue",
        sqlite_admission_repository_hold_queue
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.release_queue_hold",
        sqlite_admission_repository_release_queue_hold
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.steer",
        sqlite_admission_repository_steer
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.revert_steer",
        sqlite_admission_repository_revert_steer
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.mark_unknown",
        sqlite_admission_repository_mark_unknown
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.record_wait",
        sqlite_admission_repository_record_wait
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.clear_wait",
        sqlite_admission_repository_clear_wait
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.rehome_queued",
        sqlite_admission_repository_rehome_queued
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.retarget_local_automation",
        sqlite_admission_repository_retarget_local_automation
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.recover",
        sqlite_admission_repository_recover
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.resolve_unknown",
        sqlite_admission_repository_resolve_unknown
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.compact_api_payloads",
        sqlite_admission_repository_compact_api_payloads
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.unheld_media",
        sqlite_admission_repository_unheld_media
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.record_retired_media",
        sqlite_admission_repository_record_retired_media
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.drop_retired_candidates",
        sqlite_admission_repository_drop_retired_candidates
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.find",
        sqlite_admission_repository_find
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.match",
        sqlite_admission_repository_match
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.list",
        sqlite_admission_repository_list
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.get",
        sqlite_admission_repository_get
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.queue_hold",
        sqlite_admission_repository_queue_hold
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.wait",
        sqlite_admission_repository_wait
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.latest_admission",
        sqlite_admission_repository_latest_admission
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.settled_result",
        sqlite_admission_repository_settled_result
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.retired_replay",
        sqlite_admission_repository_retired_replay
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.pending_targets",
        sqlite_admission_repository_pending_targets
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.list_unknown",
        sqlite_admission_repository_list_unknown
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.has_pending",
        sqlite_admission_repository_has_pending
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.ledger_busy",
        sqlite_admission_repository_ledger_busy
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.webhook_ingress_payloads",
        sqlite_admission_repository_webhook_ingress_payloads
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.unfinalized_webhook_admissions",
        sqlite_admission_repository_unfinalized_webhook_admissions
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.terminal_ids",
        sqlite_admission_repository_terminal_ids
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.api_compaction_candidates",
        sqlite_admission_repository_api_compaction_candidates
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.history_mentions",
        sqlite_admission_repository_history_mentions
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.settled_media",
        sqlite_admission_repository_settled_media
    ),
    code!(
        "persistence.sqlite.authority.admissions:SQLiteAdmissionRepository.retired_candidates",
        sqlite_admission_repository_retired_candidates
    ),
];
