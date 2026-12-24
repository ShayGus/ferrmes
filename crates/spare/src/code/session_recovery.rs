//! `gateway.session_recovery` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_recovery:SessionRecoveryMixin._generate_session_key`
fn session_recovery_mixin_generate_session_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let source = locals.take("source");
        let key_source = locals.take("key_source");
        let build_session_key = world.look_up("gateway.session:build_session_key").await?;
        let dm_thread_key_source = world
            .look_up("gateway.session_dm_threads:dm_thread_key_source")
            .await?;
        let session_db_for_source = Shared::of(
            world
                .look_up("gateway.session_dm_threads:session_db_for_source")
                .await?,
        );
        let telegram_extra_for = world
            .look_up("gateway.session_dm_threads:telegram_extra_for")
            .await?;
        let keyed = Shared::of(if !key_source.is_none() {
            key_source.clone()
        } else {
            source.clone()
        });
        world.call(&build_session_key, "__call__", Args::new([world.call(&dm_thread_key_source, "__call__", Args::new([keyed.get(), world.call(&telegram_extra_for, "__call__", Args::new([keyed.get(), world.get(&this.get(), "config").await?])).await?, world.closure("gateway.session_recovery:SessionRecoveryMixin._generate_session_key.<locals>.<lambda>", &[], session_recovery_mixin_generate_session_key_lambda, vec![], &[("keyed", &keyed), ("self", &this), ("session_db_for_source", &session_db_for_source)])])).await?]).with("group_sessions_per_user", call(world, "builtins:getattr", Args::new([world.get(&this.get(), "config").await?, text("group_sessions_per_user"), Val::Bool(true)])).await?).with("thread_sessions_per_user", call(world, "builtins:getattr", Args::new([world.get(&this.get(), "config").await?, text("thread_sessions_per_user"), Val::Bool(false)])).await?).with("profile", world.call(&this.get(), "_resolve_profile_for_key", Args::new([source.clone()])).await?)).await
    })
}

/// `gateway.session_recovery:SessionRecoveryMixin._generate_session_key.<locals>.<lambda>`
fn session_recovery_mixin_generate_session_key_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let keyed = locals.shared("keyed");
        let this = locals.shared("self");
        let session_db_for_source = locals.shared("session_db_for_source");
        Ok(world
            .call(
                &session_db_for_source.get(),
                "__call__",
                Args::new([this.get(), keyed.get()]),
            )
            .await?)
    })
}

/// `gateway.session_recovery:SessionRecoveryMixin._claim_legacy_slack_key`
fn session_recovery_mixin_claim_legacy_slack_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let legacy_key = locals.take("legacy_key");
        if !world.is_true(&legacy_key).await? {
            return Ok(Val::Bool(false));
        }
        let scope_1 = world
            .call(
                &this,
                "_lazy",
                Args::new([
                    text("_legacy_slack_claim_lock"),
                    world.look_up("threading:Lock").await?,
                ]),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let claimed = world
                .call(
                    &this,
                    "_lazy",
                    Args::new([
                        text("_claimed_legacy_slack_keys"),
                        world.name("builtins:set")?,
                    ]),
                )
                .await?;
            if contains(world, &claimed, &legacy_key).await? {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            world
                .call(&claimed, "add", Args::new([legacy_key.clone()]))
                .await?;
            return Ok(Flow::Return(Val::Bool(true)));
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

/// `gateway.session_recovery:SessionRecoveryMixin._create_entry_from_recovered_row`
fn session_recovery_mixin_create_entry_from_recovered_row(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let session_key = locals.take("session_key");
        let source = locals.take("source");
        let sessionentry = world.look_up("gateway.session:SessionEntry").await?;
        let ts = world.closure("gateway.session_recovery:SessionRecoveryMixin._create_entry_from_recovered_row.<locals>._ts", &[], session_recovery_mixin_create_entry_from_recovered_row_ts, vec![Param { name: "value", kind: "", default: None }, Param { name: "default", kind: "", default: None }], &[]);
        let created_at = world
            .call(
                &ts,
                "__call__",
                Args::new([
                    world
                        .call(&row, "get", Args::new([text("started_at")]))
                        .await?,
                    world
                        .call(
                            &world.look_up("gateway.session_recovery:datetime").await?,
                            "fromtimestamp",
                            Args::new([Val::Int(0)]),
                        )
                        .await?,
                ]),
            )
            .await?;
        let last_activity = world
            .call(&row, "get", Args::new([text("last_activity_at")]))
            .await?;
        let updated_at = if !last_activity.is_none() {
            world
                .call(
                    &ts,
                    "__call__",
                    Args::new([last_activity.clone(), created_at.clone()]),
                )
                .await?
        } else {
            created_at.clone()
        };
        let mut had_activity = world
            .call(&row, "get", Args::new([text("_has_messages")]))
            .await?;
        if had_activity.is_none() {
            had_activity = {
                let first_1 = call(
                    world,
                    "builtins:bool",
                    Args::new([{
                        let first_2 = world
                            .call(&row, "get", Args::new([text("message_count")]))
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            Val::Int(0)
                        }
                    }]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::Bool(!last_activity.is_none())
                }
            };
        }
        let transport_profile_of = world
            .look_up("gateway.session_identity:transport_profile_of")
            .await?;
        world
            .call(
                &sessionentry,
                "__call__",
                Args::default()
                    .with("session_key", session_key.clone())
                    .with(
                        "session_id",
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &row, &text("id")).await?]),
                        )
                        .await?,
                    )
                    .with("created_at", created_at.clone())
                    .with("updated_at", updated_at.clone())
                    .with("origin", source.clone())
                    .with("display_name", world.get(&source, "chat_name").await?)
                    .with("platform", world.get(&source, "platform").await?)
                    .with("chat_type", world.get(&source, "chat_type").await?)
                    .with(
                        "reset_had_activity",
                        call(world, "builtins:bool", Args::new([had_activity.clone()])).await?,
                    )
                    .with(
                        "transport_profile",
                        world
                            .call(
                                &transport_profile_of,
                                "__call__",
                                Args::new([source.clone()]),
                            )
                            .await?,
                    ),
            )
            .await
    })
}

/// `gateway.session_recovery:SessionRecoveryMixin._create_entry_from_recovered_row.<locals>._ts`
fn session_recovery_mixin_create_entry_from_recovered_row_ts(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let default = locals.take("default");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.look_up("gateway.session_recovery:datetime").await?,
                        "fromtimestamp",
                        Args::new([
                            call(world, "builtins:float", Args::new([value.clone()])).await?
                        ]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(default.clone()));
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

/// `gateway.session_recovery:SessionRecoveryMixin.resolve_session_id_for_key`
fn session_recovery_mixin_resolve_session_id_for_key(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let not_after = locals.take("not_after");
        if !world.is_true(&session_key).await? {
            return Ok(Val::None);
        }
        let store = world
            .call(
                &this,
                "_persistence_for_key",
                Args::new([session_key.clone()]),
            )
            .await?;
        if store.is_none() {
            return Ok(Val::None);
        }
        let session_id = world
            .call(&this, "peek_session_id", Args::new([session_key.clone()]))
            .await?;
        if world.is_true(&session_id).await? {
            return Ok(Val::tuple([session_id.clone(), store.clone()]));
        }
        let parts = world
            .call(
                &call(world, "builtins:str", Args::new([session_key.clone()])).await?,
                "split",
                Args::new([text(":")]),
            )
            .await?;
        let platform = if (ordered(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(3),
            std::cmp::Ordering::is_ge,
        )
        .await?)
            && (equal(
                world,
                &item(world, &parts, &Val::Int(0)).await?,
                &text("agent"),
            )
            .await?)
        {
            item(world, &parts, &Val::Int(2)).await?
        } else {
            Val::None
        };
        if !world.is_true(&platform).await? {
            return Ok(Val::None);
        }
        let row = world
            .call(
                &this,
                "_peer_row",
                Args::new([store.clone()])
                    .with("source", platform.clone())
                    .with("session_key", session_key.clone())
                    .with("raise_on_lookup_error", Val::Bool(true)),
            )
            .await?;
        if !(world
            .is_instance(&row, &world.name("builtins:dict")?)
            .await?)
            || !(world
                .is_true(&world.call(&row, "get", Args::new([text("id")])).await?)
                .await?)
        {
            return Ok(Val::None);
        }
        let started_at = world
            .call(&row, "get", Args::new([text("started_at")]))
            .await?;
        if !not_after.is_none()
            && !started_at.is_none()
            && (ordered(
                world,
                &call(
                    world,
                    "math:floor",
                    Args::new([
                        call(world, "builtins:float", Args::new([started_at.clone()])).await?,
                    ]),
                )
                .await?,
                &call(world, "builtins:int", Args::new([not_after.clone()])).await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        Ok(Val::tuple([
            call(
                world,
                "builtins:str",
                Args::new([item(world, &row, &text("id")).await?]),
            )
            .await?,
            store.clone(),
        ]))
    })
}

/// `gateway.session_recovery:SessionRecoveryMixin._query_recoverable_row`
fn session_recovery_mixin_query_recoverable_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let source = locals.take("source");
        let now = locals.take("now");
        let raise_on_lookup_error = locals.take("raise_on_lookup_error");
        let legacy_key = world
            .call(
                &this,
                "_legacy_slack_session_key",
                Args::new([source.clone()]),
            )
            .await?;
        let mut recovered = world
            .call(
                &this,
                "_find_gateway_session_row",
                Args::default()
                    .with("session_key", session_key.clone())
                    .with("source", source.clone())
                    .with("allow_peer_fallback", Val::Bool(legacy_key.is_none()))
                    .with("raise_on_lookup_error", raise_on_lookup_error.clone()),
            )
            .await?;
        let mut migrated_legacy = Val::Bool(false);
        if !world.is_true(&recovered).await?
            && world.is_true(&legacy_key).await?
            && world
                .is_true(
                    &world
                        .call(
                            &this,
                            "_claim_legacy_slack_key",
                            Args::new([legacy_key.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            recovered = world
                .call(
                    &this,
                    "_find_gateway_session_row",
                    Args::default()
                        .with("session_key", legacy_key.clone())
                        .with("source", source.clone())
                        .with("allow_peer_fallback", Val::Bool(false))
                        .with("raise_on_lookup_error", raise_on_lookup_error.clone()),
                )
                .await?;
            migrated_legacy = call(world, "builtins:bool", Args::new([recovered.clone()])).await?;
        }
        if !(world
            .is_instance(&recovered, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::tuple([Val::None, Val::Bool(false)]));
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &this,
                        "_recovered_row_matches_source_scope",
                        Args::new([recovered.clone(), source.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::tuple([Val::None, Val::Bool(false)]));
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &this,
                        "_recovered_row_allowed_for_active_profile",
                        Args::default()
                            .with("requested_session_key", session_key.clone())
                            .with("recovered", recovered.clone()),
                    )
                    .await?,
            )
            .await?)
        {
            world.call(&world.look_up("gateway.session_recovery:logger").await?, "warning", Args::new([text("Gateway session DB recovery ignored %s for %s because the row belongs to a different profile"), world.call(&recovered, "get", Args::new([text("session_key")])).await?, session_key.clone()])).await?;
            return Ok(Val::tuple([Val::None, Val::Bool(false)]));
        }
        let entry = world
            .call(
                &this,
                "_create_entry_from_recovered_row",
                Args::default()
                    .with("row", recovered.clone())
                    .with("session_key", session_key.clone())
                    .with("source", source.clone())
                    .with("now", now.clone()),
            )
            .await?;
        Ok(Val::tuple([entry.clone(), migrated_legacy.clone()]))
    })
}

/// `gateway.session_recovery:SessionRecoveryMixin._adopt_legacy_slack_entry`
fn session_recovery_mixin_adopt_legacy_slack_entry(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let source = locals.take("source");
        let session_key = locals.take("session_key");
        let legacy_key = world
            .call(
                &this,
                "_legacy_slack_session_key",
                Args::new([source.clone()]),
            )
            .await?;
        if !world.is_true(&legacy_key).await? {
            return Ok(Val::None);
        }
        let mut migrated = Val::None;
        let mut save = Val::None;
        world.call(&this, "_ensure_loaded", Args::default()).await?;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let legacy_entry = world
                .call(
                    &world.get(&this, "_entries").await?,
                    "get",
                    Args::new([legacy_key.clone()]),
                )
                .await?;
            if (!contains(world, &world.get(&this, "_entries").await?, &session_key).await?)
                && !legacy_entry.is_none()
            {
                let origin_scope = call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        world.get(&legacy_entry, "origin").await?,
                        text("scope_id"),
                        Val::None,
                    ]),
                )
                .await?;
                let mut adopt = Val::None;
                if !origin_scope.is_none() {
                    adopt = Val::Bool(
                        equal(world, &origin_scope, &world.get(&source, "scope_id").await?).await?,
                    );
                } else {
                    adopt = Val::Bool(
                        equal(world, &world.get(&source, "chat_type").await?, &text("dm")).await?,
                    );
                }
                if world.is_true(&adopt).await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &this,
                                    "_claim_legacy_slack_key",
                                    Args::new([legacy_key.clone()]),
                                )
                                .await?,
                        )
                        .await?
                {
                    migrated = legacy_entry.clone();
                    world
                        .call(
                            &world.get(&this, "_state").await?,
                            "drop_routes_locked",
                            Args::new([list(vec![legacy_key.clone()])]),
                        )
                        .await?;
                    world
                        .set(&migrated, "session_key", session_key.clone())
                        .await?;
                    world.set(&migrated, "origin", source.clone()).await?;
                    world
                        .set(&migrated, "platform", world.get(&source, "platform").await?)
                        .await?;
                    world
                        .set(
                            &migrated,
                            "chat_type",
                            world.get(&source, "chat_type").await?,
                        )
                        .await?;
                    let new_3 = migrated.clone();
                    put_item(
                        world,
                        &world.get(&this, "_entries").await?,
                        &session_key,
                        new_3,
                    )
                    .await?;
                    save = world
                        .call(
                            &this,
                            "_routing_save_locked",
                            Args::new([session_key.clone()]),
                        )
                        .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !migrated.is_none() && !save.is_none() {
            world
                .call(
                    &this,
                    "_persist_routing_data",
                    Args::default().all(&save, world).await?,
                )
                .await?;
            world
                .call(
                    &this,
                    "_record_gateway_session_peer",
                    Args::new([
                        world.get(&migrated, "session_id").await?,
                        session_key.clone(),
                        source.clone(),
                    ])
                    .with("display_name", world.get(&migrated, "display_name").await?),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_recovery:SessionRecoveryMixin._row_settled`
fn session_recovery_mixin_row_settled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world.get(&this, "_rows_pending").await?,
                    "discard",
                    Args::new([session_id.clone()]),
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
        Ok(Val::None)
    })
}

/// `gateway.session_recovery:SessionRecoveryMixin._create_session_row`
fn session_recovery_mixin_create_session_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let db_create_kwargs = locals.take("db_create_kwargs");
        let origin = locals.take("origin");
        let display_name = locals.take("display_name");
        let log = locals.take("log");
        let mut done_1 = block(async {
            let newsession = world
                .look_up("persistence.conversation.sessions:NewSession")
                .await?;
            let spec = call(
                world,
                "builtins:dict",
                Args::new([db_create_kwargs.clone()]),
            )
            .await?;
            let origin_json = world
                .call(&spec, "pop", Args::new([text("origin_json")]))
                .await?;
            world
                .call(
                    &world
                        .get(
                            &world
                                .call(
                                    &this,
                                    "_persistence_for_key",
                                    Args::new([session_key.clone()]),
                                )
                                .await?,
                            "sessions",
                        )
                        .await?,
                    "create",
                    Args::new([world
                        .call(
                            &newsession,
                            "__call__",
                            Args::default().all_named(&spec, world).await?.with(
                                "origin",
                                if origin_json.is_none() {
                                    Val::None
                                } else {
                                    call(world, "json:loads", Args::new([origin_json.clone()]))
                                        .await?
                                },
                            ),
                        )
                        .await?]),
                )
                .await?;
            world
                .call(
                    &this,
                    "_record_gateway_session_peer",
                    Args::new([
                        item(world, &db_create_kwargs, &text("session_id")).await?,
                        session_key.clone(),
                        origin.clone(),
                    ])
                    .with("display_name", display_name.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    world.call(&log, "__call__", Args::new([e.clone()])).await?;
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
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_recovery:SessionRecoveryMixin._generate_session_key",
        session_recovery_mixin_generate_session_key
    ),
    code!(
        "gateway.session_recovery:SessionRecoveryMixin._claim_legacy_slack_key",
        session_recovery_mixin_claim_legacy_slack_key
    ),
    code!(
        "gateway.session_recovery:SessionRecoveryMixin._create_entry_from_recovered_row",
        session_recovery_mixin_create_entry_from_recovered_row
    ),
    code!(
        "gateway.session_recovery:SessionRecoveryMixin.resolve_session_id_for_key",
        session_recovery_mixin_resolve_session_id_for_key
    ),
    code!(
        "gateway.session_recovery:SessionRecoveryMixin._query_recoverable_row",
        session_recovery_mixin_query_recoverable_row
    ),
    code!(
        "gateway.session_recovery:SessionRecoveryMixin._adopt_legacy_slack_entry",
        session_recovery_mixin_adopt_legacy_slack_entry
    ),
    code!(
        "gateway.session_recovery:SessionRecoveryMixin._row_settled",
        session_recovery_mixin_row_settled
    ),
    code!(
        "gateway.session_recovery:SessionRecoveryMixin._create_session_row",
        session_recovery_mixin_create_session_row
    ),
];
