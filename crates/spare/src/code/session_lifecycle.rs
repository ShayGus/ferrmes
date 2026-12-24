//! `gateway.session_lifecycle` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_lifecycle:SessionLifecycleMixin._is_session_ended_in_db`
fn session_lifecycle_mixin_is_session_ended_in_db(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let session_key = locals.take("session_key");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if contains(
                world,
                &world.get(&this, "_rows_pending").await?,
                &session_id,
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let [part_3, part_4] = unpack(
            world,
            &world
                .call(
                    &this,
                    "_owned_row",
                    Args::new([session_id.clone(), session_key.clone()]),
                )
                .await?,
        )
        .await?;
        let answered = part_3;
        let row = part_4;
        if !world.is_true(&answered).await? {
            return Ok(Val::Bool(false));
        }
        Ok({
            let first_6 = Val::Bool(row.is_none());
            if world.is_true(&first_6).await? {
                first_6
            } else {
                {
                    let first_5 = Val::Bool(!world.get(&row, "end_reason").await?.is_none());
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        call(
                            world,
                            "gateway.session_lifecycle:is_delegate_child_row",
                            Args::new([world
                                .call(&row, "as_session_row", Args::default())
                                .await?]),
                        )
                        .await?
                    }
                }
            }
        })
    })
}

/// `gateway.session_lifecycle:SessionLifecycleMixin._update_entry`
fn session_lifecycle_mixin_update_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let mutate = locals.take("mutate");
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
                || matches!(
                    world
                        .call(&mutate, "__call__", Args::new([entry.clone()]))
                        .await?,
                    Val::Bool(false)
                )
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            save = if world
                .is_true(&world.get(&this, "_state.awaits_db_reconcile").await?)
                .await?
            {
                Val::None
            } else {
                world
                    .call(&this, "_routing_save_locked", Args::default())
                    .await?
            };
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if save.is_none() {
            world.call(&this, "_ensure_loaded", Args::default()).await?;
            let scope_3 = world.get(&this, "_lock").await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                save = world
                    .call(&this, "_routing_save_locked", Args::default())
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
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

/// `gateway.session_lifecycle:SessionLifecycleMixin._update_entry_metadata`
fn session_lifecycle_mixin_update_entry_metadata(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let mutate = locals.take("mutate");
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
            if entry.is_none()
                || matches!(
                    world
                        .call(&mutate, "__call__", Args::new([entry.clone()]))
                        .await?,
                    Val::Bool(false)
                )
            {
                return Ok(Flow::Return(Val::Bool(false)));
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
            .call(&this, "_save_entry", Args::new([session_key.clone()]))
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `gateway.session_lifecycle:SessionLifecycleMixin._update_all_entries_locked`
fn session_lifecycle_mixin_update_all_entries_locked(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mutate = locals.take("mutate");
        world.call(&this, "_ensure_loaded", Args::default()).await?;
        let mut changed = Val::None;
        let mut save = Val::None;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            changed = call(
                world,
                "builtins:sum",
                Args::new([list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(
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
                    while let Some(thing_5) = each_4.next(world).await? {
                        let entry = thing_5;
                        if !(world
                            .is_true(
                                &world
                                    .call(&mutate, "__call__", Args::new([entry.clone()]))
                                    .await?,
                            )
                            .await?)
                        {
                            continue;
                        }
                        all_3.push(Val::Int(1));
                    }
                    all_3
                })]),
            )
            .await?;
            let held = world.get(&this, "_unparsed_routes").await?;
            let mut each_6 = Each::of(
                world,
                &call(
                    world,
                    "builtins:list",
                    Args::new([world.call(&held, "items", Args::default()).await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9] = unpack(world, &thing_7).await?;
                let key = part_8;
                let data = part_9;
                let updated = call(
                    world,
                    "gateway.session_lifecycle:_apply_to_held_row",
                    Args::new([data.clone(), mutate.clone()]),
                )
                .await?;
                if !updated.is_none() {
                    let [part_10, part_11] = unpack(
                        world,
                        &Val::tuple([
                            updated.clone(),
                            op(world, Op::Add, &changed, &Val::Int(1)).await?,
                        ]),
                    )
                    .await?;
                    put_item(world, &held, &key, part_10).await?;
                    changed = part_11;
                }
            }
            save = if world.is_true(&changed).await? {
                world
                    .call(&this, "_routing_save_locked", Args::default())
                    .await?
            } else {
                Val::None
            };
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
            world.call(&this, "_ensure_loaded", Args::default()).await?;
        }
        Ok(changed.clone())
    })
}

/// `gateway.session_lifecycle:SessionLifecycleMixin.suspend_session`
fn session_lifecycle_mixin_suspend_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        world.call(&this, "_update_entry", Args::new([session_key.clone(), world.closure("gateway.session_lifecycle:SessionLifecycleMixin.suspend_session.<locals>.<lambda>", &[], session_lifecycle_mixin_suspend_session_lambda, vec![Param { name: "e", kind: "", default: None }], &[])])).await
    })
}

/// `gateway.session_lifecycle:SessionLifecycleMixin.suspend_session.<locals>.<lambda>`
fn session_lifecycle_mixin_suspend_session_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let e = locals.take("e");
        Ok(call(
            world,
            "builtins:setattr",
            Args::new([e.clone(), text("suspended"), Val::Bool(true)]),
        )
        .await?)
    })
}

/// `gateway.session_lifecycle:SessionLifecycleMixin._persist_turn_marker`
fn session_lifecycle_mixin_persist_turn_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let token = locals.shared("token");
        let started_at = locals.shared("started_at");
        let expected_token = locals.shared("expected_token");
        let prepare = world.closure("gateway.session_lifecycle:SessionLifecycleMixin._persist_turn_marker.<locals>._prepare", &[], session_lifecycle_mixin_persist_turn_marker_prepare, vec![Param { name: "entry", kind: "", default: None }], &[("expected_token", &expected_token), ("started_at", &started_at), ("token", &token)]);
        let publish = world.closure("gateway.session_lifecycle:SessionLifecycleMixin._persist_turn_marker.<locals>._publish", &[], session_lifecycle_mixin_persist_turn_marker_publish, vec![Param { name: "current", kind: "", default: None }, Param { name: "touched", kind: "", default: None }], &[("expected_token", &expected_token), ("started_at", &started_at), ("token", &token)]);
        world
            .call(
                &this,
                "_persist_entry_candidate",
                Args::new([session_key.clone(), prepare.clone(), publish.clone()]),
            )
            .await
    })
}

/// `gateway.session_lifecycle:SessionLifecycleMixin._persist_turn_marker.<locals>._prepare`
fn session_lifecycle_mixin_persist_turn_marker_prepare(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let expected_token = locals.shared("expected_token");
        let started_at = locals.shared("started_at");
        let token = locals.shared("token");
        if !expected_token.get().is_none()
            && (!equal(
                world,
                &world.get(&entry, "active_turn_token").await?,
                &expected_token.get(),
            )
            .await?)
        {
            return Ok(Val::tuple([text("abort"), Val::None, Val::None]));
        }
        let candidate = world.call(&entry, "to_dict", Args::default()).await?;
        put_item(world, &candidate, &text("active_turn_token"), token.get()).await?;
        put_item(
            world,
            &candidate,
            &text("active_turn_started_at"),
            call(
                world,
                "gateway.session_lifecycle:_iso",
                Args::new([started_at.get()]),
            )
            .await?,
        )
        .await?;
        let touched = if !started_at.get().is_none() {
            call(world, "gateway.session_lifecycle:_now", Args::default()).await?
        } else {
            Val::None
        };
        if !touched.is_none() {
            put_item(
                world,
                &candidate,
                &text("updated_at"),
                world.call(&touched, "isoformat", Args::default()).await?,
            )
            .await?;
        }
        Ok(Val::tuple([
            text("write"),
            candidate.clone(),
            touched.clone(),
        ]))
    })
}

/// `gateway.session_lifecycle:SessionLifecycleMixin._persist_turn_marker.<locals>._publish`
fn session_lifecycle_mixin_persist_turn_marker_publish(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current = locals.take("current");
        let touched = locals.take("touched");
        let expected_token = locals.shared("expected_token");
        let started_at = locals.shared("started_at");
        let token = locals.shared("token");
        if !expected_token.get().is_none()
            && (!equal(
                world,
                &world.get(&current, "active_turn_token").await?,
                &expected_token.get(),
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        world
            .set(&current, "active_turn_token", token.get())
            .await?;
        world
            .set(&current, "active_turn_started_at", started_at.get())
            .await?;
        if !touched.is_none() {
            world.set(&current, "updated_at", touched.clone()).await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `gateway.session_lifecycle:SessionLifecycleMixin.mark_turn_active`
fn session_lifecycle_mixin_mark_turn_active(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let token = world
            .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
            .await?;
        Ok(
            if world
                .is_true(
                    &world
                        .call(
                            &this,
                            "_persist_turn_marker",
                            Args::new([
                                session_key.clone(),
                                token.clone(),
                                world
                                    .call(
                                        &world
                                            .look_up("gateway.session_lifecycle:datetime")
                                            .await?,
                                        "now",
                                        Args::new([world
                                            .look_up("gateway.session_lifecycle:UTC")
                                            .await?]),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?,
                )
                .await?
            {
                token.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `gateway.session_lifecycle:SessionLifecycleMixin.turn_strikes`
fn session_lifecycle_mixin_turn_strikes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let max_age_seconds = locals.take("max_age_seconds");
        let keys = locals.take("keys");
        world
            .call(&this.get(), "_ensure_loaded", Args::default())
            .await?;
        let epoch_now = call(world, "time:time", Args::default()).await?;
        let conversation = world.closure(
            "gateway.session_lifecycle:SessionLifecycleMixin.turn_strikes.<locals>._conversation",
            &[],
            session_lifecycle_mixin_turn_strikes_conversation,
            vec![Param {
                name: "entry",
                kind: "",
                default: None,
            }],
            &[],
        );
        let entry_for = world.closure(
            "gateway.session_lifecycle:SessionLifecycleMixin.turn_strikes.<locals>._entry_for",
            &[],
            session_lifecycle_mixin_turn_strikes_entry_for,
            vec![Param {
                name: "key",
                kind: "",
                default: None,
            }],
            &[("self", &this)],
        );
        let scope_1 = world.get(&this.get(), "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut key = Val::None;
            let mut entry = Val::None;
            if !keys.is_none() {
                let out = NewDict::default().done();
                let mut tok = Val::None;
                let mut each_3 = Each::of(world, &keys).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    key = thing_4;
                    entry = world
                        .call(&entry_for, "__call__", Args::new([key.clone()]))
                        .await?;
                    if !entry.is_none() {
                        tok = if world
                            .is_true(
                                &call(
                                    world,
                                    "gateway.session_lifecycle:_is_live_turn_marker",
                                    Args::new([
                                        entry.clone(),
                                        epoch_now.clone(),
                                        max_age_seconds.clone(),
                                    ]),
                                )
                                .await?,
                            )
                            .await?
                        {
                            world.get(&entry, "active_turn_token").await?
                        } else {
                            Val::None
                        };
                        put_item(
                            world,
                            &out,
                            &key,
                            Val::tuple([
                                world
                                    .call(&conversation, "__call__", Args::new([entry.clone()]))
                                    .await?,
                                tok.clone(),
                            ]),
                        )
                        .await?;
                    }
                }
                return Ok(Flow::Return(out.clone()));
            }
            let live = {
                let new_5 = NewDict::default();
                let mut each_6 = Each::of(
                    world,
                    &world
                        .call(
                            &world.get(&this.get(), "_entries").await?,
                            "items",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let [part_8, part_9] = unpack(world, &thing_7).await?;
                    let key_2 = part_8;
                    let entry_2 = part_9;
                    if !(world
                        .is_true(
                            &call(
                                world,
                                "gateway.session_lifecycle:_is_live_turn_marker",
                                Args::new([
                                    entry_2.clone(),
                                    epoch_now.clone(),
                                    max_age_seconds.clone(),
                                ]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    new_5.put(
                        key_2.clone(),
                        Val::tuple([
                            world
                                .call(&conversation, "__call__", Args::new([entry_2.clone()]))
                                .await?,
                            world.get(&entry_2, "active_turn_token").await?,
                        ]),
                    );
                }
                new_5.done()
            };
            let mut each_10 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&this.get(), "_unparsed_routes").await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let [part_12, part_13] = unpack(world, &thing_11).await?;
                key = part_12;
                let data = part_13;
                if (!contains(world, &live, &key).await?)
                    && (!{
                        entry = call(
                            world,
                            "gateway.session_lifecycle:_held_row_entry",
                            Args::new([data.clone()]),
                        )
                        .await?;
                        entry.clone()
                    }
                    .is_none())
                    && world
                        .is_true(
                            &call(
                                world,
                                "gateway.session_lifecycle:_is_live_turn_marker",
                                Args::new([
                                    entry.clone(),
                                    epoch_now.clone(),
                                    max_age_seconds.clone(),
                                ]),
                            )
                            .await?,
                        )
                        .await?
                {
                    put_item(
                        world,
                        &live,
                        &key,
                        Val::tuple([
                            world
                                .call(&conversation, "__call__", Args::new([entry.clone()]))
                                .await?,
                            world.get(&entry, "active_turn_token").await?,
                        ]),
                    )
                    .await?;
                }
            }
            return Ok(Flow::Return(live.clone()));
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

/// `gateway.session_lifecycle:SessionLifecycleMixin.turn_strikes.<locals>._conversation`
fn session_lifecycle_mixin_turn_strikes_conversation(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        Ok(
            if world
                .is_true(&world.get(&entry, "created_at").await?)
                .await?
            {
                world
                    .call(
                        &world.get(&entry, "created_at").await?,
                        "isoformat",
                        Args::default(),
                    )
                    .await?
            } else {
                world.get(&entry, "session_id").await?
            },
        )
    })
}

/// `gateway.session_lifecycle:SessionLifecycleMixin.turn_strikes.<locals>._entry_for`
fn session_lifecycle_mixin_turn_strikes_entry_for(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let this = locals.shared("self");
        let entry = world
            .call(
                &world.get(&this.get(), "_entries").await?,
                "get",
                Args::new([key.clone()]),
            )
            .await?;
        if !entry.is_none() {
            return Ok(entry.clone());
        }
        let held = world
            .call(
                &world.get(&this.get(), "_unparsed_routes").await?,
                "get",
                Args::new([key.clone()]),
            )
            .await?;
        Ok(if !held.is_none() {
            call(
                world,
                "gateway.session_lifecycle:_held_row_entry",
                Args::new([held.clone()]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `gateway.session_lifecycle:SessionLifecycleMixin.suspend_sessions`
fn session_lifecycle_mixin_suspend_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_keys = locals.take("session_keys");
        let targets =
            Shared::of(call(world, "builtins:set", Args::new([session_keys.clone()])).await?);
        if !world.is_true(&targets.get()).await? {
            return Ok(list(vec![]));
        }
        let suspended = Shared::of(list(vec![]));
        let suspend = world.closure(
            "gateway.session_lifecycle:SessionLifecycleMixin.suspend_sessions.<locals>._suspend",
            &[],
            session_lifecycle_mixin_suspend_sessions_suspend,
            vec![Param {
                name: "entry",
                kind: "",
                default: None,
            }],
            &[("suspended", &suspended), ("targets", &targets)],
        );
        world
            .call(
                &this,
                "_update_all_entries_locked",
                Args::new([suspend.clone()]),
            )
            .await?;
        Ok(suspended.get())
    })
}

/// `gateway.session_lifecycle:SessionLifecycleMixin.suspend_sessions.<locals>._suspend`
fn session_lifecycle_mixin_suspend_sessions_suspend(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let suspended = locals.shared("suspended");
        let targets = locals.shared("targets");
        if (!contains(
            world,
            &targets.get(),
            &world.get(&entry, "session_key").await?,
        )
        .await?)
            || world
                .is_true(&world.get(&entry, "suspended").await?)
                .await?
        {
            return Ok(Val::Bool(false));
        }
        world.set(&entry, "suspended", Val::Bool(true)).await?;
        world
            .call(
                &suspended.get(),
                "append",
                Args::new([world.get(&entry, "session_key").await?]),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `gateway.session_lifecycle:SessionLifecycleMixin.discard_active_turn_markers`
fn session_lifecycle_mixin_discard_active_turn_markers(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let discard = world.closure("gateway.session_lifecycle:SessionLifecycleMixin.discard_active_turn_markers.<locals>._discard", &[], session_lifecycle_mixin_discard_active_turn_markers_discard, vec![Param { name: "entry", kind: "", default: None }], &[]);
        world
            .call(
                &this,
                "_update_all_entries_locked",
                Args::new([discard.clone()]),
            )
            .await
    })
}

/// `gateway.session_lifecycle:SessionLifecycleMixin.discard_active_turn_markers.<locals>._discard`
fn session_lifecycle_mixin_discard_active_turn_markers_discard(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        if !(world
            .is_true(&world.get(&entry, "active_turn_token").await?)
            .await?)
            && (world.get(&entry, "active_turn_started_at").await?.is_none())
        {
            return Ok(Val::Bool(false));
        }
        world.set(&entry, "active_turn_token", Val::None).await?;
        world
            .set(&entry, "active_turn_started_at", Val::None)
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `gateway.session_lifecycle:SessionLifecycleMixin.mark_resume_pending`
fn session_lifecycle_mixin_mark_resume_pending(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let reason = locals.shared("reason");
        let apply = world.closure(
            "gateway.session_lifecycle:SessionLifecycleMixin.mark_resume_pending.<locals>._apply",
            &[],
            session_lifecycle_mixin_mark_resume_pending_apply,
            vec![Param {
                name: "entry",
                kind: "",
                default: None,
            }],
            &[("reason", &reason)],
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

/// `gateway.session_lifecycle:SessionLifecycleMixin.mark_resume_pending.<locals>._apply`
fn session_lifecycle_mixin_mark_resume_pending_apply(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let reason = locals.shared("reason");
        if world
            .is_true(&world.get(&entry, "suspended").await?)
            .await?
        {
            return Ok(Val::Bool(false));
        }
        world.set(&entry, "resume_pending", Val::Bool(true)).await?;
        world.set(&entry, "resume_reason", reason.get()).await?;
        world
            .set(
                &entry,
                "last_resume_marked_at",
                call(world, "gateway.session_lifecycle:_now", Args::default()).await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_lifecycle:SessionLifecycleMixin.clear_resume_pending`
fn session_lifecycle_mixin_clear_resume_pending(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let prepare = world.closure("gateway.session_lifecycle:SessionLifecycleMixin.clear_resume_pending.<locals>._prepare", &[], session_lifecycle_mixin_clear_resume_pending_prepare, vec![Param { name: "entry", kind: "", default: None }], &[]);
        let publish = world.closure("gateway.session_lifecycle:SessionLifecycleMixin.clear_resume_pending.<locals>._publish", &[], session_lifecycle_mixin_clear_resume_pending_publish, vec![Param { name: "current", kind: "", default: None }, Param { name: "_state", kind: "", default: None }], &[]);
        world
            .call(
                &this,
                "_persist_entry_candidate",
                Args::new([session_key.clone(), prepare.clone(), publish.clone()]),
            )
            .await
    })
}

/// `gateway.session_lifecycle:SessionLifecycleMixin.clear_resume_pending.<locals>._prepare`
fn session_lifecycle_mixin_clear_resume_pending_prepare(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        if !(world
            .is_true(&world.get(&entry, "resume_pending").await?)
            .await?)
        {
            return Ok(Val::tuple([text("abort"), Val::None, Val::None]));
        }
        let candidate = world.call(&entry, "to_dict", Args::default()).await?;
        world
            .call(
                &candidate,
                "update",
                Args::default()
                    .with("resume_pending", Val::Bool(false))
                    .with("resume_reason", Val::None)
                    .with("last_resume_marked_at", Val::None),
            )
            .await?;
        Ok(Val::tuple([text("write"), candidate.clone(), Val::None]))
    })
}

/// `gateway.session_lifecycle:SessionLifecycleMixin.clear_resume_pending.<locals>._publish`
fn session_lifecycle_mixin_clear_resume_pending_publish(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current = locals.take("current");
        if !(world
            .is_true(&world.get(&current, "resume_pending").await?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        world
            .set(&current, "resume_pending", Val::Bool(false))
            .await?;
        world.set(&current, "resume_reason", Val::None).await?;
        world
            .set(&current, "last_resume_marked_at", Val::None)
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `gateway.session_lifecycle:SessionLifecycleMixin.prune_old_entries`
fn session_lifecycle_mixin_prune_old_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let max_age_days = locals.take("max_age_days");
        if max_age_days.is_none()
            || (ordered(
                world,
                &max_age_days,
                &Val::Int(0),
                std::cmp::Ordering::is_le,
            )
            .await?)
        {
            return Ok(Val::Int(0));
        }
        let cutoff = Shared::of(
            op(
                world,
                Op::Sub,
                &call(world, "gateway.session_lifecycle:_now", Args::default()).await?,
                &call(
                    world,
                    "gateway.session_lifecycle:timedelta",
                    Args::default().with("days", max_age_days.clone()),
                )
                .await?,
            )
            .await?,
        );
        let idle = world.closure(
            "gateway.session_lifecycle:SessionLifecycleMixin.prune_old_entries.<locals>._idle",
            &[],
            session_lifecycle_mixin_prune_old_entries_idle,
            vec![
                Param {
                    name: "key",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "entry",
                    kind: "",
                    default: None,
                },
            ],
            &[("cutoff", &cutoff), ("self", &this)],
        );
        world
            .call(&this.get(), "_ensure_loaded", Args::default())
            .await?;
        let mut removed_keys = Val::None;
        let mut save = Val::None;
        let scope_1 = world.get(&this.get(), "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let held = world.get(&this.get(), "_unparsed_routes").await?;
            removed_keys = list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:list",
                        Args::new([world
                            .call(
                                &world.get(&this.get(), "_entries").await?,
                                "items",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7] = unpack(world, &thing_5).await?;
                    let key = part_6;
                    let entry = part_7;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &idle,
                                    "__call__",
                                    Args::new([
                                        world.get(&entry, "session_key").await?,
                                        entry.clone(),
                                    ]),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_3.push(key.clone());
                }
                all_3
            });
            removed_keys = change(
                world,
                Op::Add,
                &removed_keys,
                &list({
                    let mut all_8 = Vec::new();
                    let mut each_9 =
                        Each::of(world, &world.call(&held, "items", Args::default()).await?)
                            .await?;
                    while let Some(thing_10) = each_9.next(world).await? {
                        let [part_11, part_12] = unpack(world, &thing_10).await?;
                        let key = part_11;
                        let data = part_12;
                        if !((!contains(world, &world.get(&this.get(), "_entries").await?, &key)
                            .await?)
                            && world
                                .is_true(
                                    &world
                                        .call(
                                            &idle,
                                            "__call__",
                                            Args::new([
                                                key.clone(),
                                                call(
                                                    world,
                                                    "gateway.session_lifecycle:_held_row_entry",
                                                    Args::new([data.clone()]),
                                                )
                                                .await?,
                                            ]),
                                        )
                                        .await?,
                                )
                                .await?)
                        {
                            continue;
                        }
                        all_8.push(key.clone());
                    }
                    all_8
                }),
            )
            .await?;
            world
                .call(
                    &world.get(&this.get(), "_state").await?,
                    "drop_routes_locked",
                    Args::new([removed_keys.clone()]),
                )
                .await?;
            save = if world.is_true(&removed_keys).await? {
                world
                    .call(&this.get(), "_routing_save_locked", Args::default())
                    .await?
            } else {
                Val::None
            };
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
                    &this.get(),
                    "_persist_routing_data",
                    Args::default().all(&save, world).await?,
                )
                .await?;
            world
                .call(&this.get(), "_ensure_loaded", Args::default())
                .await?;
        }
        if world.is_true(&removed_keys).await? {
            world
                .call(
                    &world.look_up("gateway.session_lifecycle:logger").await?,
                    "info",
                    Args::new([
                        text("SessionStore pruned %d entries older than %d days"),
                        call(world, "builtins:len", Args::new([removed_keys.clone()])).await?,
                        max_age_days.clone(),
                    ]),
                )
                .await?;
        }
        call(world, "builtins:len", Args::new([removed_keys.clone()])).await
    })
}

/// `gateway.session_lifecycle:SessionLifecycleMixin.prune_old_entries.<locals>._idle`
fn session_lifecycle_mixin_prune_old_entries_idle(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let entry = locals.take("entry");
        let cutoff = locals.shared("cutoff");
        let this = locals.shared("self");
        Ok(Val::Bool(
            !(world
                .is_true(&world.get(&entry, "suspended").await?)
                .await?)
                && (ordered(
                    world,
                    &world.get(&entry, "updated_at").await?,
                    &cutoff.get(),
                    std::cmp::Ordering::is_lt,
                )
                .await?)
                && !(world
                    .is_true(
                        &world
                            .call(
                                &this.get(),
                                "_has_active_processes_safe",
                                Args::new([key.clone()]).with("context", text("prune")),
                            )
                            .await?,
                    )
                    .await?),
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_lifecycle:SessionLifecycleMixin._is_session_ended_in_db",
        session_lifecycle_mixin_is_session_ended_in_db
    ),
    code!(
        "gateway.session_lifecycle:SessionLifecycleMixin._update_entry",
        session_lifecycle_mixin_update_entry
    ),
    code!(
        "gateway.session_lifecycle:SessionLifecycleMixin._update_entry_metadata",
        session_lifecycle_mixin_update_entry_metadata
    ),
    code!(
        "gateway.session_lifecycle:SessionLifecycleMixin._update_all_entries_locked",
        session_lifecycle_mixin_update_all_entries_locked
    ),
    code!(
        "gateway.session_lifecycle:SessionLifecycleMixin.suspend_session",
        session_lifecycle_mixin_suspend_session
    ),
    code!(
        "gateway.session_lifecycle:SessionLifecycleMixin._persist_turn_marker",
        session_lifecycle_mixin_persist_turn_marker
    ),
    code!(
        "gateway.session_lifecycle:SessionLifecycleMixin.mark_turn_active",
        session_lifecycle_mixin_mark_turn_active
    ),
    code!(
        "gateway.session_lifecycle:SessionLifecycleMixin.turn_strikes",
        session_lifecycle_mixin_turn_strikes
    ),
    code!(
        "gateway.session_lifecycle:SessionLifecycleMixin.suspend_sessions",
        session_lifecycle_mixin_suspend_sessions
    ),
    code!(
        "gateway.session_lifecycle:SessionLifecycleMixin.discard_active_turn_markers",
        session_lifecycle_mixin_discard_active_turn_markers
    ),
    code!(
        "gateway.session_lifecycle:SessionLifecycleMixin.mark_resume_pending",
        session_lifecycle_mixin_mark_resume_pending
    ),
    code!(
        "gateway.session_lifecycle:SessionLifecycleMixin.clear_resume_pending",
        session_lifecycle_mixin_clear_resume_pending
    ),
    code!(
        "gateway.session_lifecycle:SessionLifecycleMixin.prune_old_entries",
        session_lifecycle_mixin_prune_old_entries
    ),
];
