//! `gateway.session` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session:SessionSource.to_dict`
fn session_source_to_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let d = Shared::of({
            let new_1 = NewDict::default();
            new_1.put(
                text("platform"),
                world.get(&this.get(), "platform.value").await?,
            );
            new_1.done()
        });
        world
            .call(
                &d.get(),
                "update",
                Args::new([list({
                    let mut all_2 = Vec::new();
                    let mut each_3 =
                        Each::of(world, &world.get(&this.get(), "_ALWAYS_FIELDS").await?).await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let name = thing_4;
                        all_2.push(Val::tuple([
                            name.clone(),
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([this.get(), name.clone()]),
                            )
                            .await?,
                        ]));
                    }
                    all_2
                })]),
            )
            .await?;
        let optional = world.closure(
            "gateway.session:SessionSource.to_dict.<locals>._optional",
            &[],
            session_source_to_dict_optional,
            vec![Param {
                name: "names",
                kind: "",
                default: None,
            }],
            &[("d", &d), ("self", &this)],
        );
        world
            .call(
                &optional,
                "__call__",
                Args::new([world.get(&this.get(), "_OPTIONAL_PRE_SCOPE").await?]),
            )
            .await?;
        let scope = if !world.get(&this.get(), "scope_id").await?.is_none() {
            world.get(&this.get(), "scope_id").await?
        } else {
            world.get(&this.get(), "guild_id").await?
        };
        if world.is_true(&scope).await? {
            let value_5 = scope.clone();
            let new_6 = value_5.clone();
            put_item(world, &d.get(), &text("scope_id"), new_6).await?;
            let new_7 = value_5.clone();
            put_item(world, &d.get(), &text("guild_id"), new_7).await?;
        }
        world
            .call(
                &optional,
                "__call__",
                Args::new([world.get(&this.get(), "_OPTIONAL_POST_SCOPE").await?]),
            )
            .await?;
        if world
            .is_true(&world.get(&this.get(), "auto_thread_created").await?)
            .await?
        {
            let new_8 = Val::Bool(true);
            put_item(world, &d.get(), &text("auto_thread_created"), new_8).await?;
        }
        world
            .call(
                &optional,
                "__call__",
                Args::new([world.get(&this.get(), "_OPTIONAL_TAIL").await?]),
            )
            .await?;
        if world
            .is_true(&world.get(&this.get(), "shared_session").await?)
            .await?
        {
            let new_9 = Val::Bool(true);
            put_item(world, &d.get(), &text("shared_session"), new_9).await?;
        }
        Ok(d.get())
    })
}

/// `gateway.session:SessionSource.to_dict.<locals>._optional`
fn session_source_to_dict_optional(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let names = locals.take("names");
        let d = locals.shared("d");
        let this = locals.shared("self");
        let mut v = Val::None;
        world
            .call(
                &d.get(),
                "update",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &names).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let name = thing_3;
                        if !(world
                            .is_true(&{
                                v = call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([this.get(), name.clone()]),
                                )
                                .await?;
                                v.clone()
                            })
                            .await?)
                        {
                            continue;
                        }
                        all_1.push(Val::tuple([name.clone(), v.clone()]));
                    }
                    all_1
                })]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session:_SessionFlight.__init__`
fn session_flight_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "event",
                call(world, "threading:Event", Args::default()).await?,
            )
            .await?;
        world.set(&this, "result", Val::None).await?;
        world.set(&this, "error", Val::None).await?;
        Ok(Val::None)
    })
}

/// `gateway.session:_RouteDecision.schedule_reset`
fn route_decision_schedule_reset(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let reason = locals.take("reason");
        let ended = locals.take("ended");
        let had_activity = locals.take("had_activity");
        world.set(&this, "reset_reason", reason.clone()).await?;
        world
            .set(&this, "reset_had_activity", had_activity.clone())
            .await?;
        world
            .set(
                &this,
                "prev_session_id",
                world.get(&ended, "session_id").await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session:SessionStore.has_any_sessions`
fn session_store_has_any_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = world
            .call(&this, "_scoped_persistence", Args::default())
            .await?;
        if !store.is_none() {
            let mut done_1 = block(async {
                return Ok(Flow::Return(
                    world
                        .call(
                            &world.get(&store, "sessions").await?,
                            "count_at_least",
                            Args::new([Val::Int(2)]),
                        )
                        .await?,
                ));
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        world.call(&this, "_ensure_loaded", Args::default()).await?;
        let scope_3 = world.get(&this, "_lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            return Ok(Flow::Return(Val::Bool(
                ordered(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&this, "_entries").await?]),
                    )
                    .await?,
                    &Val::Int(1),
                    std::cmp::Ordering::is_gt,
                )
                .await?,
            )));
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session:SessionStore.adopt_compression_child`
fn session_store_adopt_compression_child(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let parent_session_id = locals.take("parent_session_id");
        let child_session_id = locals.take("child_session_id");
        world.call(&this, "_ensure_loaded", Args::default()).await?;
        let mut save = Val::None;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let entry = if world.is_true(&session_key).await? {
                world
                    .call(
                        &world.get(&this, "_entries").await?,
                        "get",
                        Args::new([session_key.clone()]),
                    )
                    .await?
            } else {
                Val::None
            };
            if !world.is_true(&session_key).await?
                || entry.is_none()
                || (!equal(
                    world,
                    &world.get(&entry, "session_id").await?,
                    &parent_session_id,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            world
                .set(&entry, "session_id", child_session_id.clone())
                .await?;
            save = world
                .call(
                    &this,
                    "_routing_save_locked",
                    Args::new([session_key.clone()]),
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
            .call(
                &this,
                "_persist_routing_data",
                Args::default().all(&save, world).await?,
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `gateway.session:SessionStore.update_session`
fn session_store_update_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let last_prompt_tokens = locals.take("last_prompt_tokens");
        let touch_activity = locals.take("touch_activity");
        let expected_session_id = locals.take("expected_session_id");
        world.call(&this, "_ensure_loaded", Args::default()).await?;
        let mut peer_sid = Val::None;
        let mut peer_origin = Val::None;
        let mut peer_name = Val::None;
        let mut peer_transport = Val::None;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let entry = world
                .call(
                    &world.get(&this, "_entries").await?,
                    "get",
                    Args::new([session_key.clone()]),
                )
                .await?;
            if entry.is_none()
                || (!contains(
                    world,
                    &Val::tuple([Val::None, world.get(&entry, "session_id").await?]),
                    &expected_session_id,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            if world.is_true(&touch_activity).await? {
                world
                    .set(
                        &entry,
                        "updated_at",
                        call(world, "gateway.session:_now", Args::default()).await?,
                    )
                    .await?;
            }
            if !last_prompt_tokens.is_none() {
                world
                    .set(&entry, "last_prompt_tokens", last_prompt_tokens.clone())
                    .await?;
            }
            let [part_3, part_4, part_5] = unpack(
                world,
                &Val::tuple([
                    world.get(&entry, "session_id").await?,
                    world.get(&entry, "origin").await?,
                    world.get(&entry, "display_name").await?,
                ]),
            )
            .await?;
            peer_sid = part_3;
            peer_origin = part_4;
            peer_name = part_5;
            peer_transport = world.get(&entry, "transport_profile").await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(&this, "_save_entry", Args::new([session_key.clone()]))
            .await?;
        world
            .call(
                &this,
                "_record_gateway_session_peer",
                Args::new([peer_sid.clone(), session_key.clone(), peer_origin.clone()])
                    .with("display_name", peer_name.clone())
                    .with("transport_profile", peer_transport.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session:SessionStore.get_session_metadata`
fn session_store_get_session_metadata(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let key = locals.take("key");
        let default = locals.take("default");
        world.call(&this, "_ensure_loaded", Args::default()).await?;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let entry = world
                .call(
                    &world.get(&this, "_entries").await?,
                    "get",
                    Args::new([session_key.clone()]),
                )
                .await?;
            return Ok(Flow::Return(if entry.is_none() {
                default.clone()
            } else {
                world
                    .call(
                        &world.get(&entry, "metadata").await?,
                        "get",
                        Args::new([key.clone(), default.clone()]),
                    )
                    .await?
            }));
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

/// `gateway.session:SessionStore.set_session_metadata`
fn session_store_set_session_metadata(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let key = locals.shared("key");
        let value = locals.shared("value");
        world
            .call(
                &this,
                "_update_entry_metadata",
                Args::new([
                    session_key.clone(),
                    world.closure(
                        "gateway.session:SessionStore.set_session_metadata.<locals>.<lambda>",
                        &[],
                        session_store_set_session_metadata_lambda,
                        vec![Param {
                            name: "e",
                            kind: "",
                            default: None,
                        }],
                        &[("key", &key), ("value", &value)],
                    ),
                ]),
            )
            .await
    })
}

/// `gateway.session:SessionStore.set_session_metadata.<locals>.<lambda>`
fn session_store_set_session_metadata_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let e = locals.take("e");
        let key = locals.shared("key");
        let value = locals.shared("value");
        Ok(world
            .call(
                &world.get(&e, "metadata").await?,
                "__setitem__",
                Args::new([key.get(), value.get()]),
            )
            .await?)
    })
}

/// `gateway.session:SessionStore.set_model_override`
fn session_store_set_model_override(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let override_ = locals.take("override");
        let replace = Shared::of(world.look_up("dataclasses:replace").await?);
        let cleaned = Shared::of(
            call(
                world,
                "gateway.session:sanitize_model_override",
                Args::new([override_.clone()]),
            )
            .await?,
        );
        let prepare = world.closure(
            "gateway.session:SessionStore.set_model_override.<locals>._prepare",
            &[],
            session_store_set_model_override_prepare,
            vec![Param {
                name: "entry",
                kind: "",
                default: None,
            }],
            &[("cleaned", &cleaned), ("replace", &replace)],
        );
        let publish = world.closure(
            "gateway.session:SessionStore.set_model_override.<locals>._publish",
            &[],
            session_store_set_model_override_publish,
            vec![
                Param {
                    name: "entry",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "_state",
                    kind: "",
                    default: None,
                },
            ],
            &[("cleaned", &cleaned)],
        );
        world
            .call(
                &this,
                "_persist_entry_candidate",
                Args::new([session_key.clone(), prepare.clone(), publish.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session:SessionStore.set_model_override.<locals>._prepare`
fn session_store_set_model_override_prepare(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let cleaned = locals.shared("cleaned");
        let replace = locals.shared("replace");
        if equal(
            world,
            &world.get(&entry, "model_override").await?,
            &cleaned.get(),
        )
        .await?
        {
            return Ok(Val::tuple([text("noop"), Val::None, Val::None]));
        }
        Ok(Val::tuple([
            text("write"),
            world
                .call(
                    &world
                        .call(
                            &replace.get(),
                            "__call__",
                            Args::new([entry.clone()]).with("model_override", cleaned.get()),
                        )
                        .await?,
                    "to_dict",
                    Args::default(),
                )
                .await?,
            Val::None,
        ]))
    })
}

/// `gateway.session:SessionStore.set_model_override.<locals>._publish`
fn session_store_set_model_override_publish(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let cleaned = locals.shared("cleaned");
        world.set(&entry, "model_override", cleaned.get()).await?;
        Ok(Val::Bool(true))
    })
}

/// `gateway.session:SessionStore.set_session_yolo`
fn session_store_set_session_yolo(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let enabled = locals.shared("enabled");
        let apply = world.closure(
            "gateway.session:SessionStore.set_session_yolo.<locals>._apply",
            &[],
            session_store_set_session_yolo_apply,
            vec![Param {
                name: "entry",
                kind: "",
                default: None,
            }],
            &[("enabled", &enabled)],
        );
        world
            .call(
                &this,
                "_update_entry",
                Args::new([session_key.clone(), apply.clone()]),
            )
            .await
    })
}

/// `gateway.session:SessionStore.set_session_yolo.<locals>._apply`
fn session_store_set_session_yolo_apply(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let enabled = locals.shared("enabled");
        if is_same(&world.get(&entry, "yolo").await?, &enabled.get()) {
            return Ok(Val::Bool(false));
        }
        world.set(&entry, "yolo", enabled.get()).await?;
        Ok(Val::None)
    })
}

/// `gateway.session:SessionStore.get_model_override`
fn session_store_get_model_override(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        world.call(&this, "_ensure_loaded", Args::default()).await?;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let entry = world
                .call(
                    &world.get(&this, "_entries").await?,
                    "get",
                    Args::new([session_key.clone()]),
                )
                .await?;
            return Ok(Flow::Return(
                if world.is_true(&entry).await?
                    && world
                        .is_true(&world.get(&entry, "model_override").await?)
                        .await?
                {
                    call(
                        world,
                        "builtins:dict",
                        Args::new([world.get(&entry, "model_override").await?]),
                    )
                    .await?
                } else {
                    Val::None
                },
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

/// `gateway.session:SessionStore.reset_session`
fn session_store_reset_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let display_name = locals.take("display_name");
        world.call(&this, "_ensure_loaded", Args::default()).await?;
        let mut old_entry = Val::None;
        let mut now = Val::None;
        let mut session_id = Val::None;
        let mut local = Val::None;
        let mut db_create_kwargs = Val::None;
        let mut new_entry = Val::None;
        let mut save = Val::None;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            old_entry = world
                .call(
                    &world.get(&this, "_entries").await?,
                    "get",
                    Args::new([session_key.clone()]),
                )
                .await?;
            if old_entry.is_none() {
                return Ok(Flow::Return(Val::None));
            }
            now = call(world, "gateway.session:_now", Args::default()).await?;
            session_id = call(
                world,
                "gateway.session:_new_session_id",
                Args::new([now.clone()]),
            )
            .await?;
            local = call(
                world,
                "builtins:bool",
                Args::new([{
                    let first_3 = world.get(&old_entry, "origin").await?;
                    if world.is_true(&first_3).await? {
                        Val::Bool(
                            equal(
                                world,
                                &world.get(&old_entry, "origin.platform").await?,
                                &world
                                    .get(&world.look_up("gateway.session:Platform").await?, "LOCAL")
                                    .await?,
                            )
                            .await?,
                        )
                    } else {
                        first_3
                    }
                }]),
            )
            .await?;
            if !world.is_true(&local).await? {
                db_create_kwargs = world
                    .call(
                        &this,
                        "_session_create_kwargs",
                        Args::default()
                            .with("session_id", session_id.clone())
                            .with("session_key", session_key.clone())
                            .with("origin", world.get(&old_entry, "origin").await?)
                            .with(
                                "source_value",
                                if world
                                    .is_true(&world.get(&old_entry, "platform").await?)
                                    .await?
                                {
                                    world.get(&old_entry, "platform.value").await?
                                } else {
                                    text("unknown")
                                },
                            )
                            .with("display_name", world.get(&old_entry, "display_name").await?)
                            .with(
                                "parent_session_id",
                                world.get(&old_entry, "session_id").await?,
                            ),
                    )
                    .await?;
                let [part_4, part_5] = unpack(
                    world,
                    &world
                        .call(
                            &this,
                            "_replace_route_locked",
                            Args::new([
                                session_key.clone(),
                                old_entry.clone(),
                                session_id.clone(),
                                now.clone(),
                            ])
                            .with(
                                "display_name",
                                if !display_name.is_none() {
                                    display_name.clone()
                                } else {
                                    world.get(&old_entry, "display_name").await?
                                },
                            )
                            .with("is_fresh_reset", Val::Bool(true)),
                        )
                        .await?,
                )
                .await?;
                new_entry = part_4;
                save = part_5;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&local).await? {
            let reset_local_session = world
                .look_up("gateway.session_local_recovery:reset_local_session")
                .await?;
            return world
                .call(
                    &reset_local_session,
                    "__call__",
                    Args::new([
                        this.clone(),
                        old_entry.clone(),
                        session_id.clone(),
                        now.clone(),
                        display_name.clone(),
                    ]),
                )
                .await;
        }
        let done_6 = block(async {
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
                    "_finish_route_transition",
                    Args::new([session_key.clone()])
                        .with("end_session_id", world.get(&old_entry, "session_id").await?)
                        .with("end_reason", text("session_reset"))
                        .with("create_kwargs", db_create_kwargs.clone())
                        .with("origin", world.get(&old_entry, "origin").await?)
                        .with("display_name", world.get(&new_entry, "display_name").await?)
                        .with("during", text(" during reset")),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        let end_7 = block(async {
            world
                .call(&this, "_row_settled", Args::new([session_id.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_7 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(
                &this,
                "_announce_route",
                Args::new([session_key.clone(), new_entry.clone()]),
            )
            .await?;
        Ok(new_entry.clone())
    })
}

/// `gateway.session:SessionStore.rekey_profile_routing`
fn session_store_rekey_profile_routing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let old_name = locals.take("old_name");
        let new_name = locals.take("new_name");
        let dc_replace = world.look_up("dataclasses:replace").await?;
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                world
                    .call(
                        &{
                            let first_1 = old_name.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                world
                    .call(
                        &{
                            let first_2 = new_name.clone();
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
            ]),
        )
        .await?;
        let old = part_3;
        let new = part_4;
        if !world.is_true(&old).await?
            || !world.is_true(&new).await?
            || (equal(world, &old, &new).await?)
        {
            return Ok(Val::Int(0));
        }
        let [part_5, part_6] = unpack(
            world,
            &Val::tuple([
                op(
                    world,
                    Op::Add,
                    &call(
                        world,
                        "gateway.session:_session_key_namespace",
                        Args::new([old.clone()]),
                    )
                    .await?,
                    &text(":"),
                )
                .await?,
                op(
                    world,
                    Op::Add,
                    &call(
                        world,
                        "gateway.session:_session_key_namespace",
                        Args::new([new.clone()]),
                    )
                    .await?,
                    &text(":"),
                )
                .await?,
            ]),
        )
        .await?;
        let old_ns = part_5;
        let new_ns = part_6;
        world.call(&this, "_ensure_loaded", Args::default()).await?;
        let mut moving = Val::None;
        let mut moving_held = Val::None;
        let mut save = Val::None;
        let scope_7 = world.get(&this, "_lock").await?;
        enter(world, &scope_7).await?;
        let done_8 = block(async {
            let held = world.get(&this, "_state.unparsed_routes").await?;
            moving = list({
                let mut all_9 = Vec::new();
                let mut each_10 = Each::of(world, &world.get(&this, "_entries").await?).await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let key_2 = thing_11;
                    if !(world
                        .is_true(
                            &world
                                .call(&key_2, "startswith", Args::new([old_ns.clone()]))
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_9.push(key_2.clone());
                }
                all_9
            });
            moving_held = list({
                let mut all_12 = Vec::new();
                let mut each_13 = Each::of(world, &held).await?;
                while let Some(thing_14) = each_13.next(world).await? {
                    let key_2 = thing_14;
                    if !(world
                        .is_true(
                            &world
                                .call(&key_2, "startswith", Args::new([old_ns.clone()]))
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_12.push(key_2.clone());
                }
                all_12
            });
            let collisions = list({
                let mut all_15 = Vec::new();
                let mut each_16 = Each::of(
                    world,
                    &Val::tuple({
                        let mut all_18 = Vec::new();
                        all_18.extend(world.items(&moving).await?);
                        all_18.extend(world.items(&moving_held).await?);
                        all_18
                    }),
                )
                .await?;
                while let Some(thing_17) = each_16.next(world).await? {
                    let key_2 = thing_17;
                    if !((contains(
                        world,
                        &world.get(&this, "_entries").await?,
                        &op(
                            world,
                            Op::Add,
                            &new_ns,
                            &item(
                                world,
                                &key_2,
                                &slice(
                                    world,
                                    call(world, "builtins:len", Args::new([old_ns.clone()]))
                                        .await?,
                                    Val::None,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                        )
                        .await?,
                    )
                    .await?)
                        || (contains(
                            world,
                            &held,
                            &op(
                                world,
                                Op::Add,
                                &new_ns,
                                &item(
                                    world,
                                    &key_2,
                                    &slice(
                                        world,
                                        call(world, "builtins:len", Args::new([old_ns.clone()]))
                                            .await?,
                                        Val::None,
                                        Val::None,
                                    )
                                    .await?,
                                )
                                .await?,
                            )
                            .await?,
                        )
                        .await?))
                    {
                        continue;
                    }
                    all_15.push(
                        op(
                            world,
                            Op::Add,
                            &new_ns,
                            &item(
                                world,
                                &key_2,
                                &slice(
                                    world,
                                    call(world, "builtins:len", Args::new([old_ns.clone()]))
                                        .await?,
                                    Val::None,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                        )
                        .await?,
                    );
                }
                all_15
            });
            if world.is_true(&collisions).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_19 = String::new();
                            shown_19.push_str("profile routing collision while renaming ");
                            shown_19 += &shown(world, &old, 'r', "").await?;
                            shown_19.push_str(" to ");
                            shown_19 += &shown(world, &new, 'r', "").await?;
                            shown_19.push_str(": ");
                            shown_19 += &shown(
                                world,
                                &item(world, &collisions, &Val::Int(0)).await?,
                                'r',
                                "",
                            )
                            .await?;
                            shown_19.push_str(" already exists");
                            Val::from(shown_19)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            let mut key = Val::None;
            let mut new_key = Val::None;
            let mut origin = Val::None;
            let mut each_20 = Each::of(world, &moving).await?;
            while let Some(thing_21) = each_20.next(world).await? {
                key = thing_21;
                new_key = op(
                    world,
                    Op::Add,
                    &new_ns,
                    &item(
                        world,
                        &key,
                        &slice(
                            world,
                            call(world, "builtins:len", Args::new([old_ns.clone()])).await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?;
                let entry = world
                    .call(
                        &world.get(&this, "_entries").await?,
                        "pop",
                        Args::new([key.clone()]),
                    )
                    .await?;
                origin = world.get(&entry, "origin").await?;
                if !origin.is_none()
                    && (equal(
                        world,
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([origin.clone(), text("profile"), Val::None]),
                        )
                        .await?,
                        &old,
                    )
                    .await?)
                {
                    origin = world
                        .call(
                            &dc_replace,
                            "__call__",
                            Args::new([origin.clone()]).with("profile", new.clone()),
                        )
                        .await?;
                }
                let new_22 = world
                    .call(
                        &dc_replace,
                        "__call__",
                        Args::new([entry.clone()])
                            .with("session_key", new_key.clone())
                            .with("origin", origin.clone()),
                    )
                    .await?;
                put_item(
                    world,
                    &world.get(&this, "_entries").await?,
                    &new_key,
                    new_22,
                )
                .await?;
            }
            let mut each_23 = Each::of(world, &moving_held).await?;
            while let Some(thing_24) = each_23.next(world).await? {
                key = thing_24;
                new_key = op(
                    world,
                    Op::Add,
                    &new_ns,
                    &item(
                        world,
                        &key,
                        &slice(
                            world,
                            call(world, "builtins:len", Args::new([old_ns.clone()])).await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?;
                let data = world.call(&held, "pop", Args::new([key.clone()])).await?;
                origin = item(world, &data, &text("origin")).await?;
                put_item(world, &held, &new_key, {
                    let new_25 = NewDict::default();
                    new_25.all(&data, world).await?;
                    new_25.put(text("session_key"), new_key.clone());
                    new_25.put(
                        text("origin"),
                        if equal(
                            world,
                            &world
                                .call(&origin, "get", Args::new([text("profile")]))
                                .await?,
                            &old,
                        )
                        .await?
                        {
                            {
                                let new_26 = NewDict::default();
                                new_26.all(&origin, world).await?;
                                new_26.put(text("profile"), new.clone());
                                new_26.done()
                            }
                        } else {
                            origin.clone()
                        },
                    );
                    new_25.done()
                })
                .await?;
            }
            world
                .call(
                    &world.get(&this, "_state").await?,
                    "drop_routes_locked",
                    Args::new([list({
                        let mut all_27 = Vec::new();
                        all_27.extend(world.items(&moving).await?);
                        all_27.extend(world.items(&moving_held).await?);
                        all_27
                    })]),
                )
                .await?;
            save = if world.is_true(&moving).await? || world.is_true(&moving_held).await? {
                world
                    .call(
                        &this,
                        "_routing_save_locked",
                        Args::default()
                            .all(
                                &world
                                    .iterator(&list({
                                        let mut all_28 = Vec::new();
                                        let mut each_29 = Each::of(world, &moving).await?;
                                        while let Some(thing_30) = each_29.next(world).await? {
                                            let key_2 = thing_30;
                                            all_28.push(
                                                op(
                                                    world,
                                                    Op::Add,
                                                    &new_ns,
                                                    &item(
                                                        world,
                                                        &key_2,
                                                        &slice(
                                                            world,
                                                            call(
                                                                world,
                                                                "builtins:len",
                                                                Args::new([old_ns.clone()]),
                                                            )
                                                            .await?,
                                                            Val::None,
                                                            Val::None,
                                                        )
                                                        .await?,
                                                    )
                                                    .await?,
                                                )
                                                .await?,
                                            );
                                        }
                                        all_28
                                    }))
                                    .await?,
                                world,
                            )
                            .await?,
                    )
                    .await?
            } else {
                Val::None
            };
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_7, done_8).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !save.is_none() {
            world
                .call(
                    &this,
                    "_persist_routing_data",
                    Args::default().all(&save, world).await?,
                )
                .await?;
        }
        op(
            world,
            Op::Add,
            &call(world, "builtins:len", Args::new([moving.clone()])).await?,
            &call(world, "builtins:len", Args::new([moving_held.clone()])).await?,
        )
        .await
    })
}

/// `gateway.session:SessionStore.purge_profile_routing`
fn session_store_purge_profile_routing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let profile = locals.take("profile");
        let name = world
            .call(
                &{
                    let first_1 = profile.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&name).await? {
            return Ok(Val::Int(0));
        }
        let ns = op(
            world,
            Op::Add,
            &call(
                world,
                "gateway.session:_session_key_namespace",
                Args::new([name.clone()]),
            )
            .await?,
            &text(":"),
        )
        .await?;
        world.call(&this, "_ensure_loaded", Args::default()).await?;
        let mut dropped = Val::None;
        let mut save = Val::None;
        let scope_2 = world.get(&this, "_lock").await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            let held = world.get(&this, "_state.unparsed_routes").await?;
            dropped = list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &world.get(&this, "_entries").await?).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let key = thing_6;
                    if !(world
                        .is_true(
                            &world
                                .call(&key, "startswith", Args::new([ns.clone()]))
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_4.push(key.clone());
                }
                all_4
            });
            dropped = change(
                world,
                Op::Add,
                &dropped,
                &list({
                    let mut all_7 = Vec::new();
                    let mut each_8 = Each::of(world, &held).await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        let key = thing_9;
                        if !(world
                            .is_true(
                                &world
                                    .call(&key, "startswith", Args::new([ns.clone()]))
                                    .await?,
                            )
                            .await?
                            && (!contains(world, &world.get(&this, "_entries").await?, &key)
                                .await?))
                        {
                            continue;
                        }
                        all_7.push(key.clone());
                    }
                    all_7
                }),
            )
            .await?;
            world
                .call(
                    &world.get(&this, "_state").await?,
                    "drop_routes_locked",
                    Args::new([dropped.clone()]),
                )
                .await?;
            save = if world.is_true(&dropped).await? {
                world
                    .call(&this, "_routing_save_locked", Args::default())
                    .await?
            } else {
                Val::None
            };
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !save.is_none() {
            world
                .call(
                    &this,
                    "_persist_routing_data",
                    Args::default().all(&save, world).await?,
                )
                .await?;
        }
        call(world, "builtins:len", Args::new([dropped.clone()])).await
    })
}

/// `gateway.session:SessionStore.remove_by_session_id`
fn session_store_remove_by_session_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        if !world.is_true(&session_id).await? {
            return Ok(Val::Int(0));
        }
        world.call(&this, "_ensure_loaded", Args::default()).await?;
        let mut save = Val::None;
        let mut dropped = Val::None;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            dropped = world
                .call(
                    &world.get(&this, "_state").await?,
                    "route_keys_for_sessions_locked",
                    Args::new([set(world, vec![session_id.clone()]).await?]),
                )
                .await?;
            world
                .call(
                    &world.get(&this, "_state").await?,
                    "drop_routes_locked",
                    Args::new([dropped.clone()]),
                )
                .await?;
            if world.is_true(&dropped).await? {
                world
                    .call(
                        &world.get(&this, "_state.session_owner_hints").await?,
                        "pop",
                        Args::new([session_id.clone(), Val::None]),
                    )
                    .await?;
                save = world
                    .call(&this, "_routing_save_locked", Args::default())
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
        if !save.is_none() {
            world
                .call(
                    &this,
                    "_persist_routing_data",
                    Args::default().all(&save, world).await?,
                )
                .await?;
        }
        if world.is_true(&dropped).await? {
            world
                .call(
                    &world.look_up("gateway.session:logger").await?,
                    "info",
                    Args::new([
                        text("SessionStore removed %d routing entr%s for deleted session %s"),
                        call(world, "builtins:len", Args::new([dropped.clone()])).await?,
                        if equal(
                            world,
                            &call(world, "builtins:len", Args::new([dropped.clone()])).await?,
                            &Val::Int(1),
                        )
                        .await?
                        {
                            text("y")
                        } else {
                            text("ies")
                        },
                        session_id.clone(),
                    ]),
                )
                .await?;
        }
        call(world, "builtins:len", Args::new([dropped.clone()])).await
    })
}

/// `gateway.session:SessionStore.release_route`
fn session_store_release_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let session_id = locals.take("session_id");
        world.call(&this, "_ensure_loaded", Args::default()).await?;
        let mut save = Val::None;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let entry = world
                .call(
                    &world.get(&this, "_entries").await?,
                    "get",
                    Args::new([session_key.clone()]),
                )
                .await?;
            if entry.is_none()
                || (!equal(world, &world.get(&entry, "session_id").await?, &session_id).await?)
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            world
                .call(
                    &world.get(&this, "_state").await?,
                    "drop_routes_locked",
                    Args::new([list(vec![session_key.clone()])]),
                )
                .await?;
            save = world
                .call(&this, "_routing_save_locked", Args::default())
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
            .call(
                &this,
                "_persist_routing_data",
                Args::default().all(&save, world).await?,
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `gateway.session:SessionStore.restore_route`
fn session_store_restore_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let entry = locals.take("entry");
        let expected_session_id = locals.take("expected_session_id");
        world.call(&this, "_ensure_loaded", Args::default()).await?;
        let mut save = Val::None;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let current = world
                .call(
                    &world.get(&this, "_entries").await?,
                    "get",
                    Args::new([world.get(&entry, "session_key").await?]),
                )
                .await?;
            if current.is_none()
                || (!equal(
                    world,
                    &world.get(&current, "session_id").await?,
                    &expected_session_id,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let new_3 = entry.clone();
            put_item(
                world,
                &world.get(&this, "_entries").await?,
                &world.get(&entry, "session_key").await?,
                new_3,
            )
            .await?;
            save = world
                .call(
                    &this,
                    "_routing_save_locked",
                    Args::new([world.get(&entry, "session_key").await?]),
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
            .call(
                &this,
                "_persist_routing_data",
                Args::default().all(&save, world).await?,
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &this,
                        "_persistence_for_key",
                        Args::new([world.get(&entry, "session_key").await?]),
                    )
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &this,
                    "_reopen_session_row",
                    Args::new([
                        world.get(&entry, "session_key").await?,
                        world.get(&entry, "session_id").await?,
                    ]),
                )
                .await?;
        }
        world
            .call(
                &this,
                "_announce_route",
                Args::new([world.get(&entry, "session_key").await?, entry.clone()]),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `gateway.session:SessionStore.list_sessions`
fn session_store_list_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let active_minutes = locals.take("active_minutes");
        world.call(&this, "_ensure_loaded", Args::default()).await?;
        let mut entries = Val::None;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            entries = call(
                world,
                "builtins:list",
                Args::new([world
                    .call(
                        &world.get(&this, "_entries").await?,
                        "values",
                        Args::default(),
                    )
                    .await?]),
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
        if !active_minutes.is_none() {
            let cutoff = op(
                world,
                Op::Sub,
                &call(world, "gateway.session:_now", Args::default()).await?,
                &call(
                    world,
                    "gateway.session:timedelta",
                    Args::default().with("minutes", active_minutes.clone()),
                )
                .await?,
            )
            .await?;
            entries = list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &entries).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let e = thing_5;
                    if !(ordered(
                        world,
                        &world
                            .call(
                                &world.get(&e, "updated_at").await?,
                                "timestamp",
                                Args::default(),
                            )
                            .await?,
                        &world.call(&cutoff, "timestamp", Args::default()).await?,
                        std::cmp::Ordering::is_ge,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_3.push(e.clone());
                }
                all_3
            });
        }
        world
            .call(
                &entries,
                "sort",
                Args::default()
                    .with(
                        "key",
                        world.closure(
                            "gateway.session:SessionStore.list_sessions.<locals>.<lambda>",
                            &[],
                            session_store_list_sessions_lambda,
                            vec![Param {
                                name: "e",
                                kind: "",
                                default: None,
                            }],
                            &[],
                        ),
                    )
                    .with("reverse", Val::Bool(true)),
            )
            .await?;
        Ok(entries.clone())
    })
}

/// `gateway.session:SessionStore.list_sessions.<locals>.<lambda>`
fn session_store_list_sessions_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let e = locals.take("e");
        Ok(world
            .call(
                &world.get(&e, "updated_at").await?,
                "timestamp",
                Args::default(),
            )
            .await?)
    })
}

/// `gateway.session:SessionStore.lookup_by_session_id`
fn session_store_lookup_by_session_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        if !world.is_true(&session_id).await? {
            return Ok(Val::None);
        }
        world.call(&this, "_ensure_loaded", Args::default()).await?;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return({
                let mut found_3 = None;
                let mut each_5 = Each::of(
                    world,
                    &world
                        .call(
                            &world.get(&this, "_entries").await?,
                            "values",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                'search_4: while let Some(thing_6) = each_5.next(world).await? {
                    let e = thing_6;
                    if !(equal(world, &world.get(&e, "session_id").await?, &session_id).await?) {
                        continue;
                    }
                    found_3 = Some(e.clone());
                    break 'search_4;
                }
                match found_3 {
                    Some(found_3) => found_3,
                    None => Val::None,
                }
            }));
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

/// `gateway.session:SessionStore.lookup_by_session_key`
fn session_store_lookup_by_session_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        if !world.is_true(&session_key).await? {
            return Ok(Val::None);
        }
        world.call(&this, "_ensure_loaded", Args::default()).await?;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_entries").await?,
                        "get",
                        Args::new([session_key.clone()]),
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

/// `gateway.session:SessionStore.peek_session_id`
fn session_store_peek_session_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        if !world.is_true(&session_key).await? {
            return Ok(Val::None);
        }
        world.call(&this, "_ensure_loaded", Args::default()).await?;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let entry = world
                .call(
                    &world.get(&this, "_entries").await?,
                    "get",
                    Args::new([session_key.clone()]),
                )
                .await?;
            return Ok(Flow::Return(if world.is_true(&entry).await? {
                world.get(&entry, "session_id").await?
            } else {
                Val::None
            }));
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

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session:SessionSource.to_dict",
        session_source_to_dict
    ),
    code!(
        "gateway.session:_SessionFlight.__init__",
        session_flight_init
    ),
    code!(
        "gateway.session:_RouteDecision.schedule_reset",
        route_decision_schedule_reset
    ),
    code!(
        "gateway.session:SessionStore.has_any_sessions",
        session_store_has_any_sessions
    ),
    code!(
        "gateway.session:SessionStore.adopt_compression_child",
        session_store_adopt_compression_child
    ),
    code!(
        "gateway.session:SessionStore.update_session",
        session_store_update_session
    ),
    code!(
        "gateway.session:SessionStore.get_session_metadata",
        session_store_get_session_metadata
    ),
    code!(
        "gateway.session:SessionStore.set_session_metadata",
        session_store_set_session_metadata
    ),
    code!(
        "gateway.session:SessionStore.set_model_override",
        session_store_set_model_override
    ),
    code!(
        "gateway.session:SessionStore.set_session_yolo",
        session_store_set_session_yolo
    ),
    code!(
        "gateway.session:SessionStore.get_model_override",
        session_store_get_model_override
    ),
    code!(
        "gateway.session:SessionStore.reset_session",
        session_store_reset_session
    ),
    code!(
        "gateway.session:SessionStore.rekey_profile_routing",
        session_store_rekey_profile_routing
    ),
    code!(
        "gateway.session:SessionStore.purge_profile_routing",
        session_store_purge_profile_routing
    ),
    code!(
        "gateway.session:SessionStore.remove_by_session_id",
        session_store_remove_by_session_id
    ),
    code!(
        "gateway.session:SessionStore.release_route",
        session_store_release_route
    ),
    code!(
        "gateway.session:SessionStore.restore_route",
        session_store_restore_route
    ),
    code!(
        "gateway.session:SessionStore.list_sessions",
        session_store_list_sessions
    ),
    code!(
        "gateway.session:SessionStore.lookup_by_session_id",
        session_store_lookup_by_session_id
    ),
    code!(
        "gateway.session:SessionStore.lookup_by_session_key",
        session_store_lookup_by_session_key
    ),
    code!(
        "gateway.session:SessionStore.peek_session_id",
        session_store_peek_session_id
    ),
];
