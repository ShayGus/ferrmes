//! `persistence.core.errors` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{
    code,
    code::{
        Args, BoxFuture, Each, Locals, MoreArgs, Names, Result, Val, call, item, list, shown,
        slice, text,
    },
};

/// `persistence.core.errors:NotFound.__init__`
fn not_found_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let entity = locals.take("entity");
        let entity_id = locals.take("entity_id");
        world.set(&this, "entity", entity.clone()).await?;
        world.set(&this, "entity_id", entity_id.clone()).await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.core.errors:NotFound"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &entity, ' ', "").await?;
                    shown_1.push(' ');
                    shown_1 += &shown(world, &entity_id, 'r', "").await?;
                    shown_1.push_str(" not found in scope");
                    Val::from(shown_1)
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.core.errors:SessionRowMissing.__init__`
fn session_row_missing_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.core.errors:SessionRowMissing"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([
                    text("session"),
                    call(world, "builtins:str", Args::new([session_id.clone()])).await?,
                ]),
            )
            .await?;
        world
            .set(
                &this,
                "args",
                Val::tuple([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("FOREIGN KEY constraint failed: session ");
                    shown_1 += &shown(
                        world,
                        &call(world, "builtins:str", Args::new([session_id.clone()])).await?,
                        'r',
                        "",
                    )
                    .await?;
                    shown_1.push_str(" has no row");
                    Val::from(shown_1)
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.core.errors:Conflict.__init__`
fn conflict_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let entity = locals.take("entity");
        let entity_id = locals.take("entity_id");
        world.set(&this, "entity", entity.clone()).await?;
        world.set(&this, "entity_id", entity_id.clone()).await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.core.errors:Conflict"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("conflicting concurrent state on ");
                    shown_1 += &shown(world, &entity, ' ', "").await?;
                    shown_1.push(' ');
                    shown_1 += &shown(world, &entity_id, 'r', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.core.errors:_SessionConflict.__init__`
fn session_conflict_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let message = locals.take("message");
        world.set(&this, "session_id", session_id.clone()).await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.core.errors:_SessionConflict"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([
                    text("session"),
                    call(world, "builtins:str", Args::new([session_id.clone()])).await?,
                ]),
            )
            .await?;
        world
            .set(
                &this,
                "args",
                Val::tuple([if message.is_none() {
                    world
                        .call(
                            &world.get(&this, "default_message").await?,
                            "format",
                            Args::default().with(
                                "session_id",
                                call(world, "builtins:str", Args::new([session_id.clone()]))
                                    .await?,
                            ),
                        )
                        .await?
                } else {
                    message.clone()
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.core.errors:CompressionClosed.__init__`
fn compression_closed_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let tip = locals.take("tip");
        world.set(&this, "session_id", session_id.clone()).await?;
        world.set(&this, "tip", tip.clone()).await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.core.errors:CompressionClosed"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([
                    text("session"),
                    call(world, "builtins:str", Args::new([session_id.clone()])).await?,
                ]),
            )
            .await?;
        world.set(&this, "args", Val::tuple([{ let mut shown_1 = String::new();
shown_1.push_str("Session ");
shown_1 += &shown(world, &call(world, "builtins:str", Args::new([session_id.clone()])).await?, 'r', "").await?;
shown_1.push_str(" is closed by compression; adopt its live continuation before appending messages");
Val::from(shown_1) }])).await?;
        Ok(Val::None)
    })
}

/// `persistence.core.errors:RewindRefused.__init__`
fn rewind_refused_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let reason = locals.take("reason");
        let message = locals.take("message");
        world.set(&this, "session_id", session_id.clone()).await?;
        world.set(&this, "reason", reason.clone()).await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.core.errors:RewindRefused"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([
                    text("transcript"),
                    call(world, "builtins:str", Args::new([session_id.clone()])).await?,
                ]),
            )
            .await?;
        world
            .set(
                &this,
                "args",
                Val::tuple([if message.is_none() {
                    item(
                        world,
                        &world
                            .look_up("persistence.core.errors:_REWIND_REFUSAL_TEXT")
                            .await?,
                        &reason,
                    )
                    .await?
                } else {
                    message.clone()
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.core.errors:TransientStoreError.__init__`
fn transient_store_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let reason = locals.take("reason");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.core.errors:TransientStoreError"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::default().all(&args_, world).await?,
            )
            .await?;
        world.set(&this, "reason", reason.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.core.errors:StoreContention.__init__`
fn store_contention_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let reason = locals.take("reason");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.core.errors:StoreContention"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::default()
                    .all(&args_, world)
                    .await?
                    .with("reason", reason.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.core.errors:DeclarativeDrift.__init__`
fn declarative_drift_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let detail = locals.take("detail");
        let owned = locals.take("owned");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.core.errors:DeclarativeDrift"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([detail.clone()]),
            )
            .await?;
        world.set(&this, "owned", owned.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.core.errors:ExportTooLarge.__init__`
fn export_too_large_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let message_count = locals.take("message_count");
        let limit = locals.take("limit");
        world.set(&this, "session_id", session_id.clone()).await?;
        world
            .set(&this, "message_count", message_count.clone())
            .await?;
        world.set(&this, "limit", limit.clone()).await?;
        world.call(&call(world, "builtins:super", Args::new([world.class_value("persistence.core.errors:ExportTooLarge"), this.clone()])).await?, "__init__", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("Session '");
shown_1 += &shown(world, &session_id, ' ', "").await?;
shown_1.push_str("' has more than ");
shown_1 += &shown(world, &limit, ' ', ",").await?;
shown_1.push_str(" exportable messages; the JSON/JSONL backup is built in memory and capped per session. Use the dashboard Sessions page's streaming Export action, or set sessions.max_export_messages: 0 in config.yaml to disable the guard.");
Val::from(shown_1) }])).await?;
        Ok(Val::None)
    })
}

/// `persistence.core.errors:CapabilityUnsupported.__init__`
fn capability_unsupported_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let capability = locals.take("capability");
        world.set(&this, "capability", capability.clone()).await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.core.errors:CapabilityUnsupported"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("backend does not support capability ");
                    shown_1 += &shown(world, &capability, 'r', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.core.errors:AuthorityRefusal.__init__`
fn authority_refusal_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let reason = locals.take("reason");
        let field = locals.take("field");
        let detail = locals.take("detail");
        world.set(&this, "reason", reason.clone()).await?;
        world
            .set(
                &this,
                "field",
                call(
                    world,
                    "persistence.core.errors:_one_line",
                    Args::new([field.clone(), Val::Int(80)]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "detail",
                call(
                    world,
                    "persistence.core.errors:_one_line",
                    Args::new([detail.clone(), Val::Int(160)]),
                )
                .await?,
            )
            .await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.core.errors:AuthorityRefusal"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([reason.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.core.errors:_one_line`
fn one_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let limit = locals.take("limit");
        if value.is_none() {
            return Ok(Val::None);
        }
        let text_ = world
            .call(
                &text(""),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &world
                            .call(
                                &text(" "),
                                "join",
                                Args::new([world
                                    .call(
                                        &call(world, "builtins:str", Args::new([value.clone()]))
                                            .await?,
                                        "split",
                                        Args::default(),
                                    )
                                    .await?]),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let ch = thing_3;
                        if !(world
                            .is_true(&world.call(&ch, "isprintable", Args::default()).await?)
                            .await?)
                        {
                            continue;
                        }
                        all_1.push(ch.clone());
                    }
                    all_1
                })]),
            )
            .await?;
        Ok({
            let first_4 = item(
                world,
                &text_,
                &slice(world, Val::None, limit.clone(), Val::None).await?,
            )
            .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                Val::None
            }
        })
    })
}

/// `persistence.core.errors:FenceStale.__init__`
fn fence_stale_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let kind = locals.take("kind");
        let entity = locals.take("entity");
        let entity_id = locals.take("entity_id");
        world.set(&this, "kind", kind.clone()).await?;
        world.set(&this, "entity", entity.clone()).await?;
        world.set(&this, "entity_id", entity_id.clone()).await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.core.errors:FenceStale"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([world.get(&kind, "value").await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.core.errors:UnknownExecution.__init__`
fn unknown_execution_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let entity = locals.take("entity");
        let entity_id = locals.take("entity_id");
        world.set(&this, "entity", entity.clone()).await?;
        world.set(&this, "entity_id", entity_id.clone()).await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.core.errors:UnknownExecution"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([text("unknown_execution")]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.core.errors:ProofRejected.__init__`
fn proof_rejected_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let entity = locals.take("entity");
        let entity_id = locals.take("entity_id");
        world.set(&this, "entity", entity.clone()).await?;
        world.set(&this, "entity_id", entity_id.clone()).await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.core.errors:ProofRejected"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([text("permission_denied")]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.core.errors:HandoffUnsettled.__init__`
fn handoff_unsettled_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let reason = locals.take("reason");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.core.errors:HandoffUnsettled"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([reason.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.core.errors:RetiredSessionError.__init__`
fn retired_session_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let reason = locals.take("reason");
        world.set(&this, "session_id", session_id.clone()).await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.core.errors:RetiredSessionError"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([reason.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.core.errors:busy_refusal`
fn busy_refusal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        call(
            world,
            "persistence.core.errors:AuthorityRefusal",
            Args::new([text("session_busy")]).with(
                "field",
                if world
                    .is_instance(
                        &exc,
                        &world
                            .look_up("persistence.core.errors:CompressionInProgress")
                            .await?,
                    )
                    .await?
                {
                    text("compression")
                } else {
                    Val::None
                },
            ),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("persistence.core.errors:NotFound.__init__", not_found_init),
    code!(
        "persistence.core.errors:SessionRowMissing.__init__",
        session_row_missing_init
    ),
    code!("persistence.core.errors:Conflict.__init__", conflict_init),
    code!(
        "persistence.core.errors:_SessionConflict.__init__",
        session_conflict_init
    ),
    code!(
        "persistence.core.errors:CompressionClosed.__init__",
        compression_closed_init
    ),
    code!(
        "persistence.core.errors:RewindRefused.__init__",
        rewind_refused_init
    ),
    code!(
        "persistence.core.errors:TransientStoreError.__init__",
        transient_store_error_init
    ),
    code!(
        "persistence.core.errors:StoreContention.__init__",
        store_contention_init
    ),
    code!(
        "persistence.core.errors:DeclarativeDrift.__init__",
        declarative_drift_init
    ),
    code!(
        "persistence.core.errors:ExportTooLarge.__init__",
        export_too_large_init
    ),
    code!(
        "persistence.core.errors:CapabilityUnsupported.__init__",
        capability_unsupported_init
    ),
    code!(
        "persistence.core.errors:AuthorityRefusal.__init__",
        authority_refusal_init
    ),
    code!("persistence.core.errors:_one_line", one_line),
    code!(
        "persistence.core.errors:FenceStale.__init__",
        fence_stale_init
    ),
    code!(
        "persistence.core.errors:UnknownExecution.__init__",
        unknown_execution_init
    ),
    code!(
        "persistence.core.errors:ProofRejected.__init__",
        proof_rejected_init
    ),
    code!(
        "persistence.core.errors:HandoffUnsettled.__init__",
        handoff_unsettled_init
    ),
    code!(
        "persistence.core.errors:RetiredSessionError.__init__",
        retired_session_error_init
    ),
    code!("persistence.core.errors:busy_refusal", busy_refusal),
];
