//! `persistence.sqlite.authority.bindings` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.authority.bindings:_new_receipt`
fn new_receipt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let binding = locals.take("binding");
        let receipt = {
            let new_1 = NewDict::default();
            new_1.put(text("profile_id"), world.get(&binding, "profile_id").await?);
            new_1.put(
                text("principal_id"),
                world.get(&binding, "principal_id").await?,
            );
            new_1.put(text("request_id"), world.get(&binding, "request_id").await?);
            new_1.put(text("session_id"), world.get(&binding, "session_id").await?);
            new_1.put(text("route"), world.get(&binding, "route").await?);
            new_1.put(
                text("entry"),
                call(
                    world,
                    "builtins:dict",
                    Args::new([world.get(&binding, "entry").await?]),
                )
                .await?,
            );
            new_1.put(
                text("policy"),
                call(
                    world,
                    "builtins:dict",
                    Args::new([world.get(&binding, "policy").await?]),
                )
                .await?,
            );
            new_1.done()
        };
        if !world.get(&binding, "legacy_session_id").await?.is_none() {
            put_item(
                world,
                &receipt,
                &text("legacy_session_id"),
                world.get(&binding, "legacy_session_id").await?,
            )
            .await?;
        }
        if !world.get(&binding, "lineage").await?.is_none() {
            put_item(
                world,
                &receipt,
                &text("lineage"),
                call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&binding, "lineage").await?]),
                )
                .await?,
            )
            .await?;
        }
        Ok(receipt.clone())
    })
}

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.__init__`
fn sqlite_session_binding_repository_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = locals.take("store");
        world.set(&this, "_store", store.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.reserve`
fn sqlite_session_binding_repository_reserve(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let binding = locals.take("binding");
        let client_request = locals.take("client_request");
        let owner = locals.take("owner");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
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
                            .look_up("persistence.sqlite.authority.bindings:_local")
                            .await?,
                        "commit_local_session",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with(
                            "receipt",
                            call(
                                world,
                                "persistence.sqlite.authority.bindings:_new_receipt",
                                Args::new([binding.clone()]),
                            )
                            .await?,
                        )
                        .with(
                            "client_request",
                            if client_request.is_none() {
                                Val::None
                            } else {
                                call(world, "builtins:dict", Args::new([client_request.clone()]))
                                    .await?
                            },
                        )
                        .with(
                            "created_source",
                            world.get(&binding, "created_source").await?,
                        )
                        .with("owner", owner.clone()),
                    )
                    .await?,
            )
            .await?;
            let receipt = part_3;
            let created = part_4;
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.authority.bindings:ReservedBinding",
                    Args::default()
                        .with(
                            "binding",
                            world
                                .call(
                                    &world
                                        .look_up("persistence.sqlite.authority.bindings:_local")
                                        .await?,
                                    "binding_record",
                                    Args::new([receipt.clone()]),
                                )
                                .await?,
                        )
                        .with("created", created.clone()),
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

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.adopt_untracked_compression`
fn sqlite_session_binding_repository_adopt_untracked_compression(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let session_id = locals.take("session_id");
        let expected = locals.take("expected");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite.authority.bindings:_local")
                        .await?,
                    "adopt_untracked_compression",
                    Args::new([world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?])
                    .with("epoch", epoch.clone())
                    .with("session_id", session_id.clone())
                    .with("expected", expected.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.reset_target`
fn sqlite_session_binding_repository_reset_target(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let parent_session_id = locals.take("parent_session_id");
        let entry = locals.take("entry");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite.authority.bindings:_local")
                        .await?,
                    "reset_local_target",
                    Args::new([world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?])
                    .with("epoch", epoch.clone())
                    .with("parent_session_id", parent_session_id.clone())
                    .with(
                        "entry",
                        call(world, "builtins:dict", Args::new([entry.clone()])).await?,
                    ),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.end_idle`
fn sqlite_session_binding_repository_end_idle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let session_id = locals.take("session_id");
        let target_id = locals.take("target_id");
        let reason = locals.take("reason");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.bindings:_local")
                            .await?,
                        "end_idle_local_session",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with("session_id", session_id.clone())
                        .with("target_id", target_id.clone())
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

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.bind_api`
fn sqlite_session_binding_repository_bind_api(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let binding = locals.take("binding");
        let gate = locals.take("gate");
        let walked_from = locals.take("walked_from");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite.authority.bindings:_binding_api")
                        .await?,
                    "bind_api",
                    Args::new([world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?])
                    .with("epoch", epoch.clone())
                    .with("session_id", world.get(&binding, "session_id").await?)
                    .with("route", world.get(&binding, "route").await?)
                    .with(
                        "storage_source",
                        world.get(&binding, "storage_source").await?,
                    )
                    .with("title", world.get(&binding, "title").await?)
                    .with("declared_key", world.get(&binding, "declared_key").await?)
                    .with("caller_key", world.get(&binding, "caller_key").await?)
                    .with(
                        "source",
                        call(
                            world,
                            "builtins:dict",
                            Args::new([world.get(&binding, "origin").await?]),
                        )
                        .await?,
                    )
                    .with(
                        "entry",
                        call(
                            world,
                            "builtins:dict",
                            Args::new([world.get(&binding, "entry").await?]),
                        )
                        .await?,
                    )
                    .with(
                        "receipt",
                        call(
                            world,
                            "builtins:dict",
                            Args::new([world.get(&binding, "receipt").await?]),
                        )
                        .await?,
                    )
                    .with("now", world.get(&binding, "started_at").await?)
                    .with("gate", gate.clone())
                    .with("walked_from", walked_from.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.release_handed_off_receipts`
fn sqlite_session_binding_repository_release_handed_off_receipts(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let epoch = locals.take("epoch");
        let lanes = locals.take("lanes");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.bindings:_local")
                            .await?,
                        "release_handed_off_receipts",
                        Args::new([world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?])
                        .with("epoch", epoch.clone())
                        .with("lanes", lanes.clone()),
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

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.target_has_history`
fn sqlite_session_binding_repository_target_has_history(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.bindings:_local")
                            .await?,
                        "target_has_history",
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

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.receipt`
fn sqlite_session_binding_repository_receipt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.bindings:_local")
                            .await?,
                        "binding_record",
                        Args::new([world
                            .call(
                                &world
                                    .look_up("persistence.sqlite.authority.bindings:_local")
                                    .await?,
                                "local_receipt",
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

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.local_session_ids`
fn sqlite_session_binding_repository_local_session_ids(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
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
                                .look_up("persistence.sqlite.authority.bindings:_local")
                                .await?,
                            "local_session_ids",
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
                    let sid = thing_5;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.authority.bindings:SessionId",
                            Args::new([sid.clone()]),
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

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.acp_session_ids`
fn sqlite_session_binding_repository_acp_session_ids(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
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
                                .look_up("persistence.sqlite.authority.bindings:_local")
                                .await?,
                            "acp_candidate_ids",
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
                    let sid = thing_5;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.authority.bindings:SessionId",
                            Args::new([sid.clone()]),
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

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.list_lineages`
fn sqlite_session_binding_repository_list_lineages(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut found = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            found = world
                .call(
                    &world
                        .look_up("persistence.sqlite.authority.bindings:_local")
                        .await?,
                    "local_lineages",
                    Args::new([world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &found).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let owner = part_6;
                let lineage = part_7;
                all_3.push(call(world, "persistence.sqlite.authority.bindings:LocalLineage", Args::default().with("owner", call(world, "persistence.sqlite.authority.bindings:SessionId", Args::new([owner.clone()])).await?).with("lineage", call(world, "builtins:tuple", Args::new([list({ let mut all_8 = Vec::new();
let mut each_9 = Each::of(world, &lineage).await?;
while let Some(thing_10) = each_9.next(world).await? {
let sid = thing_10;
all_8.push(call(world, "persistence.sqlite.authority.bindings:SessionId", Args::new([sid.clone()])).await?);
}
all_8 })])).await?)).await?);
            }
            all_3
        }))
    })
}

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.binding_marks`
fn sqlite_session_binding_repository_binding_marks(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let lineage_of = locals.take("lineage_of");
        let mut policy = Val::None;
        let mut legacy = Val::None;
        let mut owner = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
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
                            .look_up("persistence.sqlite.authority.bindings:_local")
                            .await?,
                        "binding_marks",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            session_id.clone(),
                            lineage_of.clone(),
                        ]),
                    )
                    .await?,
            )
            .await?;
            policy = part_3;
            legacy = part_4;
            owner = part_5;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.authority.bindings:BindingMarks",
            Args::default()
                .with("policy", policy.clone())
                .with("legacy", legacy.clone())
                .with(
                    "lineage_owner",
                    if owner.is_none() {
                        Val::None
                    } else {
                        call(
                            world,
                            "persistence.sqlite.authority.bindings:SessionId",
                            Args::new([owner.clone()]),
                        )
                        .await?
                    },
                ),
        )
        .await
    })
}

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.lineage_owner`
fn sqlite_session_binding_repository_lineage_owner(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.authority.bindings:SessionId",
                    Args::new([world
                        .call(
                            &world
                                .look_up("persistence.sqlite.authority.bindings:_local")
                                .await?,
                            "lineage_owner",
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

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.conversation_ids`
fn sqlite_session_binding_repository_conversation_ids(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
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
                                .look_up("persistence.sqlite.authority.bindings:_local")
                                .await?,
                            "conversation_ids",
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
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let sid = thing_5;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.authority.bindings:SessionId",
                            Args::new([sid.clone()]),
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

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.validate_lineage`
fn sqlite_session_binding_repository_validate_lineage(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let receipt = locals.take("receipt");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.authority.bindings:SessionId",
                    Args::new([world
                        .call(
                            &world
                                .look_up("persistence.sqlite.authority.bindings:_local")
                                .await?,
                            "validate_lineage",
                            Args::new([
                                world
                                    .call(
                                        &world.get(&this, "_store").await?,
                                        "holder",
                                        Args::default(),
                                    )
                                    .await?,
                                world
                                    .call(
                                        &world
                                            .look_up("persistence.sqlite.authority.bindings:_local")
                                            .await?,
                                        "receipt_of",
                                        Args::new([receipt.clone()]),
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

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.compression_adoptable`
fn sqlite_session_binding_repository_compression_adoptable(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let receipt = locals.take("receipt");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.bindings:_local")
                            .await?,
                        "compression_adoptable",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            world
                                .call(
                                    &world
                                        .look_up("persistence.sqlite.authority.bindings:_local")
                                        .await?,
                                    "receipt_of",
                                    Args::new([receipt.clone()]),
                                )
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

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.restorable`
fn sqlite_session_binding_repository_restorable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let receipt = locals.take("receipt");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.bindings:_local")
                            .await?,
                        "binding_record",
                        Args::new([world
                            .call(
                                &world
                                    .look_up("persistence.sqlite.authority.bindings:_local")
                                    .await?,
                                "restorable",
                                Args::new([
                                    world
                                        .call(
                                            &world.get(&this, "_store").await?,
                                            "holder",
                                            Args::default(),
                                        )
                                        .await?,
                                    world
                                        .call(
                                            &world
                                                .look_up(
                                                    "persistence.sqlite.authority.bindings:_local",
                                                )
                                                .await?,
                                            "receipt_of",
                                            Args::new([receipt.clone()]),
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

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.authorize_history`
fn sqlite_session_binding_repository_authorize_history(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let profile_id = locals.take("profile_id");
        let subject = locals.take("subject");
        let may_create = locals.take("may_create");
        let native_transport = locals.take("native_transport");
        let owner = locals.take("owner");
        let actor = call(
            world,
            "persistence.sqlite.authority.bindings:HistoryActor",
            Args::new([
                profile_id.clone(),
                subject.clone(),
                call(
                    world,
                    "persistence.sqlite.authority.bindings:login_label",
                    Args::new([subject.clone()]),
                )
                .await?,
                may_create.clone(),
            ]),
        )
        .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.bindings:_binding_history")
                            .await?,
                        "authorize_history_read",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            actor.clone(),
                            session_id.clone(),
                            native_transport.clone(),
                            owner.clone(),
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

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.api_binding`
fn sqlite_session_binding_repository_api_binding(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let mut receipt = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            receipt = world
                .call(
                    &world
                        .look_up("persistence.sqlite.authority.bindings:_binding_api")
                        .await?,
                    "api_binding_receipt",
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
        if receipt.is_none() {
            return Ok(Val::None);
        }
        let identity = world
            .call(&receipt, "get", Args::new([text("room_identity")]))
            .await?;
        call(
            world,
            "persistence.sqlite.authority.bindings:ApiBinding",
            Args::default()
                .with(
                    "profile_id",
                    item(world, &receipt, &text("profile_id")).await?,
                )
                .with(
                    "session_id",
                    call(
                        world,
                        "persistence.sqlite.authority.bindings:SessionId",
                        Args::new([item(world, &receipt, &text("session_id")).await?]),
                    )
                    .await?,
                )
                .with("route", item(world, &receipt, &text("route")).await?)
                .with("entry", item(world, &receipt, &text("entry")).await?)
                .with(
                    "declared_key",
                    world
                        .call(&receipt, "get", Args::new([text("declared_key")]))
                        .await?,
                )
                .with(
                    "storage_source",
                    world
                        .call(
                            &receipt,
                            "get",
                            Args::new([text("storage_source"), text("api_server")]),
                        )
                        .await?,
                )
                .with(
                    "room_identity",
                    if !identity.is_none() {
                        call(world, "builtins:tuple", Args::new([identity.clone()])).await?
                    } else {
                        Val::None
                    },
                )
                .with(
                    "room_generation",
                    call(
                        world,
                        "builtins:int",
                        Args::new([world
                            .call(
                                &receipt,
                                "get",
                                Args::new([text("room_generation"), Val::Int(0)]),
                            )
                            .await?]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.declared_session`
fn sqlite_session_binding_repository_declared_session(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let declared_key = locals.take("declared_key");
        let mut holder = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            holder = world
                .call(
                    &world
                        .look_up("persistence.sqlite.authority.bindings:_binding_api")
                        .await?,
                    "declared_session",
                    Args::new([
                        world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?,
                        declared_key.clone(),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if holder.is_none() {
            Val::None
        } else {
            call(
                world,
                "persistence.sqlite.authority.bindings:SessionId",
                Args::new([holder.clone()]),
            )
            .await?
        })
    })
}

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.legacy_adoption_scan`
fn sqlite_session_binding_repository_legacy_adoption_scan(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let owner = locals.take("owner");
        let mut ids = Val::None;
        let mut marked = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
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
                            .look_up("persistence.sqlite.authority.bindings:_local")
                            .await?,
                        "legacy_adoption_scan",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            owner.clone(),
                        ]),
                    )
                    .await?,
            )
            .await?;
            ids = part_3;
            marked = part_4;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.authority.bindings:LegacyAdoptionScan",
            Args::default()
                .with(
                    "session_ids",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_5 = Vec::new();
                            let mut each_6 = Each::of(world, &ids).await?;
                            while let Some(thing_7) = each_6.next(world).await? {
                                let sid = thing_7;
                                all_5.push(
                                    call(
                                        world,
                                        "persistence.sqlite.authority.bindings:SessionId",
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
                    "marked",
                    call(world, "builtins:frozenset", Args::new([marked.clone()])).await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.history_binding`
fn sqlite_session_binding_repository_history_binding(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let conn = entered_5;
                return Ok(Flow::Return(
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite.authority.bindings:_binding_history")
                                .await?,
                            "history_binding",
                            Args::new([conn.clone(), session_id.clone()]),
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

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.history_bindings`
fn sqlite_session_binding_repository_history_bindings(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_ids = locals.take("session_ids");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let conn = entered_5;
                return Ok(Flow::Return(
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite.authority.bindings:_binding_history")
                                .await?,
                            "history_bindings",
                            Args::new([conn.clone(), session_ids.clone()]),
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

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.handoff_head`
fn sqlite_session_binding_repository_handoff_head(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let mut owner = Val::None;
        let mut head = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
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
                            .look_up("persistence.sqlite.authority.bindings:_local")
                            .await?,
                        "handoff_head",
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
            )
            .await?;
            owner = part_3;
            head = part_4;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::tuple([
            if owner.is_none() {
                Val::None
            } else {
                call(
                    world,
                    "persistence.sqlite.authority.bindings:SessionId",
                    Args::new([owner.clone()]),
                )
                .await?
            },
            call(
                world,
                "persistence.sqlite.authority.bindings:SessionId",
                Args::new([head.clone()]),
            )
            .await?,
        ]))
    })
}

/// `persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.boot_session_ids`
fn sqlite_session_binding_repository_boot_session_ids(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.bindings:refused",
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
                                .look_up("persistence.sqlite.authority.bindings:_local")
                                .await?,
                            "local_receipt_ids",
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
                    let sid = thing_5;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.authority.bindings:SessionId",
                            Args::new([sid.clone()]),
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

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.authority.bindings:_new_receipt",
        new_receipt
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.__init__",
        sqlite_session_binding_repository_init
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.reserve",
        sqlite_session_binding_repository_reserve
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.adopt_untracked_compression",
        sqlite_session_binding_repository_adopt_untracked_compression
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.reset_target",
        sqlite_session_binding_repository_reset_target
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.end_idle",
        sqlite_session_binding_repository_end_idle
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.bind_api",
        sqlite_session_binding_repository_bind_api
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.release_handed_off_receipts",
        sqlite_session_binding_repository_release_handed_off_receipts
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.target_has_history",
        sqlite_session_binding_repository_target_has_history
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.receipt",
        sqlite_session_binding_repository_receipt
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.local_session_ids",
        sqlite_session_binding_repository_local_session_ids
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.acp_session_ids",
        sqlite_session_binding_repository_acp_session_ids
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.list_lineages",
        sqlite_session_binding_repository_list_lineages
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.binding_marks",
        sqlite_session_binding_repository_binding_marks
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.lineage_owner",
        sqlite_session_binding_repository_lineage_owner
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.conversation_ids",
        sqlite_session_binding_repository_conversation_ids
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.validate_lineage",
        sqlite_session_binding_repository_validate_lineage
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.compression_adoptable",
        sqlite_session_binding_repository_compression_adoptable
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.restorable",
        sqlite_session_binding_repository_restorable
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.authorize_history",
        sqlite_session_binding_repository_authorize_history
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.api_binding",
        sqlite_session_binding_repository_api_binding
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.declared_session",
        sqlite_session_binding_repository_declared_session
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.legacy_adoption_scan",
        sqlite_session_binding_repository_legacy_adoption_scan
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.history_binding",
        sqlite_session_binding_repository_history_binding
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.history_bindings",
        sqlite_session_binding_repository_history_bindings
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.handoff_head",
        sqlite_session_binding_repository_handoff_head
    ),
    code!(
        "persistence.sqlite.authority.bindings:SQLiteSessionBindingRepository.boot_session_ids",
        sqlite_session_binding_repository_boot_session_ids
    ),
];
