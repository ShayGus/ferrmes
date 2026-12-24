//! `gateway.session_persistence` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_persistence:_fails_only_on_platform`
fn fails_only_on_platform(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let platform = world.look_up("gateway.config:Platform").await?;
        let sessionentry = world.look_up("gateway.session:SessionEntry").await?;
        let origin = world
            .call(&data, "get", Args::new([text("origin")]))
            .await?;
        let name = if world
            .is_instance(&origin, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&origin, "get", Args::new([text("platform")]))
                .await?
        } else {
            Val::None
        };
        let mut done_1 = block(async {
            world
                .call(&platform, "__call__", Args::new([name.clone()]))
                .await?;
            return Ok(Flow::Return(Val::Bool(false)));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:TypeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_3 = block(async {
            world
                .call(
                    &sessionentry,
                    "from_dict",
                    Args::new([call(
                        world,
                        "gateway.session_persistence:_with_platform",
                        Args::new([data.clone(), text("local")]),
                    )
                    .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:KeyError")?,
                    world.name("builtins:TypeError")?,
                ]),
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `gateway.session_persistence:_held_row_entry`
fn held_row_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let sessionentry = world.look_up("gateway.session:SessionEntry").await?;
        world
            .call(
                &sessionentry,
                "from_dict",
                Args::new([call(
                    world,
                    "gateway.session_persistence:_with_platform",
                    Args::new([data.clone(), text("local")]),
                )
                .await?]),
            )
            .await
    })
}

/// `gateway.session_persistence:_apply_to_held_row`
fn apply_to_held_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let mutate = locals.take("mutate");
        let entry = call(
            world,
            "gateway.session_persistence:_held_row_entry",
            Args::new([data.clone()]),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(&mutate, "__call__", Args::new([entry.clone()]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "gateway.session_persistence:_with_platform",
            Args::new([
                {
                    let new_1 = NewDict::default();
                    new_1.all(&data, world).await?;
                    new_1
                        .all(
                            &world.call(&entry, "to_dict", Args::default()).await?,
                            world,
                        )
                        .await?;
                    new_1.done()
                },
                item(
                    world,
                    &item(world, &data, &text("origin")).await?,
                    &text("platform"),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin.retire_runtime_sessions`
fn session_persistence_mixin_retire_runtime_sessions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_ids = locals.take("session_ids");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let targets = call(world, "builtins:set", Args::new([session_ids.clone()])).await?;
            let state = world.get(&this, "_state").await?;
            if !(world.is_true(&world.get(&state, "loaded").await?).await?)
                || world
                    .is_true(&world.get(&state, "reconcile_in_progress").await?)
                    .await?
            {
                world
                    .call(
                        &world.get(&state, "retired_during_load").await?,
                        "update",
                        Args::new([targets.clone()]),
                    )
                    .await?;
            }
            world
                .call(
                    &state,
                    "drop_routes_locked",
                    Args::new([world
                        .call(
                            &state,
                            "route_keys_for_sessions_locked",
                            Args::new([targets.clone()]),
                        )
                        .await?]),
                )
                .await?;
            let mut each_3 = Each::of(world, &targets).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let sid = thing_4;
                world
                    .call(
                        &world.get(&state, "session_owner_hints").await?,
                        "pop",
                        Args::new([sid.clone(), Val::None]),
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

/// `gateway.session_persistence:SessionPersistenceMixin.fence_retired_routes`
fn session_persistence_mixin_fence_retired_routes(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_ids = locals.take("session_ids");
        let namespace = locals.take("namespace");
        let expiring = locals.take("expiring");
        let store = world.get(&this, "_routing_persistence").await?;
        if store.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("routing store unavailable for deletion fence")]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &world.get(&store, "routing").await?,
                "fence_retired_routes",
                Args::new([session_ids.clone()])
                    .with("namespace", namespace.clone())
                    .with("expiring", expiring.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin.strip_retired_mirror_routes`
fn session_persistence_mixin_strip_retired_mirror_routes(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_ids = locals.take("session_ids");
        let store = world.get(&this, "_routing_persistence").await?;
        let sessions_file = op(
            world,
            Op::Div,
            &world.get(&this, "sessions_dir").await?,
            &text("sessions.json"),
        )
        .await?;
        if store.is_none()
            || !(world
                .is_true(
                    &world
                        .call(&sessions_file, "exists", Args::default())
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let targets = if session_ids.is_none() {
            Val::None
        } else {
            call(world, "builtins:set", Args::new([session_ids.clone()])).await?
        };
        let scope_1 = world.get(&this, "_state.save_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut data = Val::None;
            let scope_3 = call(
                world,
                "builtins:open",
                Args::new([sessions_file.clone(), text("r")]).with("encoding", text("utf-8-sig")),
            )
            .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let f = entered_5;
                data = call(world, "json:load", Args::new([f.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            if !(world
                .is_instance(&data, &world.name("builtins:dict")?)
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let kept = NewDict::default().done();
            let mut each_6 =
                Each::of(world, &world.call(&data, "items", Args::default()).await?).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9] = unpack(world, &thing_7).await?;
                let key = part_8;
                let entry = part_9;
                let sid = if world
                    .is_instance(&entry, &world.name("builtins:dict")?)
                    .await?
                {
                    world
                        .call(&entry, "get", Args::new([text("session_id")]))
                        .await?
                } else {
                    Val::None
                };
                if world
                    .is_true(
                        &world
                            .call(&key, "startswith", Args::new([text("_")]))
                            .await?,
                    )
                    .await?
                    || !(world
                        .is_instance(&sid, &world.name("builtins:str")?)
                        .await?)
                    || (!targets.is_none() && (!contains(world, &targets, &sid).await?))
                    || !(world
                        .is_true(
                            &world
                                .call(
                                    &world.get(&store, "routing").await?,
                                    "route_retired",
                                    Args::new([
                                        key.clone(),
                                        call(
                                            world,
                                            "json:dumps",
                                            Args::new([{
                                                let new_10 = NewDict::default();
                                                new_10.put(text("session_id"), sid.clone());
                                                new_10.done()
                                            }]),
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?,
                        )
                        .await?)
                {
                    put_item(world, &kept, &key, entry.clone()).await?;
                }
            }
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([kept.clone()])).await?,
                &call(world, "builtins:len", Args::new([data.clone()])).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                call(
                    world,
                    "gateway.session_persistence:atomic_json_write",
                    Args::new([sessions_file.clone(), kept.clone()]).with("mode", Val::Int(384)),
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

/// `gateway.session_persistence:SessionPersistenceMixin._profile_home_for_key`
fn session_persistence_mixin_profile_home_for_key(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let profile = world
            .call(
                &this,
                "_named_profile_for_key",
                Args::new([session_key.clone()]),
            )
            .await?;
        if profile.is_none() {
            return Ok(Val::None);
        }
        let cache = world.get(&this, "_profile_home_cache").await?;
        if contains(world, &cache, &profile).await? {
            return item(world, &cache, &profile).await;
        }
        let mut home = Val::None;
        let mut done_1 = block(async {
            let get_profile_dir = world.look_up("hermes_cli.profiles:get_profile_dir").await?;
            let profile_exists = world.look_up("hermes_cli.profiles:profile_exists").await?;
            if world
                .is_true(
                    &world
                        .call(&profile_exists, "__call__", Args::new([profile.clone()]))
                        .await?,
                )
                .await?
            {
                home = call(
                    world,
                    "gateway.session_persistence:Path",
                    Args::new([world
                        .call(&get_profile_dir, "__call__", Args::new([profile.clone()]))
                        .await?]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("gateway.session_persistence:logger").await?,
                            "debug",
                            Args::new([
                                text("Could not resolve profile home for %r: %s"),
                                session_key.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    home = Val::None;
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
        if !home.is_none() {
            put_item(world, &cache, &profile, home.clone()).await?;
        }
        Ok(home.clone())
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin._owner_key_for_session_id`
fn session_persistence_mixin_owner_key_for_session_id(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        if !world.is_true(&session_id).await? {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let mut each_2 = Each::of(
                world,
                &call(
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
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let entry = thing_3;
                if equal(world, &world.get(&entry, "session_id").await?, &session_id).await? {
                    return Ok(Flow::Return(world.get(&entry, "session_key").await?));
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(
                &world.get(&this, "_state.session_owner_hints").await?,
                "get",
                Args::new([session_id.clone()]),
            )
            .await
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin._ensure_loaded`
fn session_persistence_mixin_ensure_loaded(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world.is_true(&world.get(&this, "_loaded").await?).await?
                && !(world
                    .is_true(&world.get(&this, "_state.awaits_db_reconcile").await?)
                    .await?)
            {
                world
                    .call(&this, "_promote_held_routes_locked", Args::default())
                    .await?;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &world.get(&this, "_state").await?,
                                "db_retry_due",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?)
                {
                    return Ok(Flow::Return(Val::None));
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
        let scope_3 = world.get(&this, "_state.load_lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let mut loaded = Val::None;
            let mut settled = Val::None;
            let scope_5 = world.get(&this, "_lock").await?;
            enter(world, &scope_5).await?;
            let done_6 = block(async {
                loaded = world.get(&this, "_loaded").await?;
                settled = {
                    let first_7 = loaded.clone();
                    if world.is_true(&first_7).await? {
                        Val::Bool(
                            !(world
                                .is_true(&world.get(&this, "_state.awaits_db_reconcile").await?)
                                .await?),
                        )
                    } else {
                        first_7
                    }
                };
                if world.is_true(&settled).await? {
                    world
                        .call(&this, "_promote_held_routes_locked", Args::default())
                        .await?;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &world.get(&this, "_state").await?,
                                    "db_retry_due",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        return Ok(Flow::Return(Val::None));
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_5, done_6).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            if !world.is_true(&loaded).await? {
                world
                    .call(&this, "_cold_load_unlocked", Args::default())
                    .await?;
            } else if !world.is_true(&settled).await? {
                world
                    .call(
                        &this,
                        "_reconcile_recovered_routing_unlocked",
                        Args::default(),
                    )
                    .await?;
            } else {
                world
                    .call(&this, "_retry_routing_db_sync_unlocked", Args::default())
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
        Ok(Val::None)
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin._cold_load_unlocked`
fn session_persistence_mixin_cold_load_unlocked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "sessions_dir").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        let loaded_entries = NewDict::default().done();
        let loaded_held = NewDict::default().done();
        let db_load_succeeded = world
            .call(
                &this,
                "_load_routing_rows_into",
                Args::new([loaded_entries.clone(), loaded_held.clone()]),
            )
            .await?;
        let db_had_entries = {
            let first_1 = db_load_succeeded.clone();
            if world.is_true(&first_1).await? {
                call(world, "builtins:bool", Args::new([loaded_entries.clone()])).await?
            } else {
                first_1
            }
        };
        let mirror_retired = world
            .call(
                &this,
                "_import_legacy_sessions_json_into",
                Args::new([
                    loaded_entries.clone(),
                    loaded_held.clone(),
                    db_had_entries.clone(),
                ]),
            )
            .await?;
        world
            .call(
                &this,
                "_heal_missing_origins",
                Args::new([world
                    .call(&loaded_entries, "values", Args::default())
                    .await?]),
            )
            .await?;
        let pre_prune_baseline = if world.is_true(&db_load_succeeded).await? {
            Val::None
        } else {
            {
                let new_2 = NewDict::default();
                new_2.all(&loaded_held, world).await?;
                new_2
                    .all(
                        &{
                            let new_3 = NewDict::default();
                            let mut each_4 = Each::of(
                                world,
                                &world
                                    .call(&loaded_entries, "items", Args::default())
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_5) = each_4.next(world).await? {
                                let [part_6, part_7] = unpack(world, &thing_5).await?;
                                let key_2 = part_6;
                                let entry_2 = part_7;
                                new_3.put(
                                    key_2.clone(),
                                    world.call(&entry_2, "to_dict", Args::default()).await?,
                                );
                            }
                            new_3.done()
                        },
                        world,
                    )
                    .await?;
                new_2.done()
            }
        };
        let scope_8 = world.get(&this, "_lock").await?;
        enter(world, &scope_8).await?;
        let done_9 = block(async {
            if world.is_true(&world.get(&this, "_loaded").await?).await? {
                world
                    .call(&this, "_promote_held_routes_locked", Args::default())
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_8, done_9).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let deferred_reopens = list(vec![]);
        let pre_prune_entries =
            call(world, "builtins:dict", Args::new([loaded_entries.clone()])).await?;
        let [part_10, part_11] = unpack(
            world,
            &world
                .call(
                    &this,
                    "_prune_stale_entries_dict",
                    Args::new([loaded_entries.clone(), loaded_held.clone()])
                        .with("defer_reopens", deferred_reopens.clone()),
                )
                .await?,
        )
        .await?;
        let stale_keys = part_10;
        let recovered_keys = part_11;
        let needs_save = call(
            world,
            "builtins:bool",
            Args::new([{
                let first_13 = {
                    let first_14 = mirror_retired.clone();
                    if world.is_true(&first_14).await? {
                        db_load_succeeded.clone()
                    } else {
                        first_14
                    }
                };
                if world.is_true(&first_13).await? {
                    first_13
                } else {
                    {
                        let first_12 = stale_keys.clone();
                        if world.is_true(&first_12).await? {
                            first_12
                        } else {
                            recovered_keys.clone()
                        }
                    }
                }
            }]),
        )
        .await?;
        let mut save = Val::None;
        let mut reopens_to_run = list(vec![]);
        let mut handed_back = Val::None;
        let scope_15 = world.get(&this, "_lock").await?;
        enter(world, &scope_15).await?;
        let done_16 = block(async {
            if world.is_true(&world.get(&this, "_loaded").await?).await? {
                world
                    .call(&this, "_promote_held_routes_locked", Args::default())
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            let retired_ids = world.get(&this, "_state.retired_during_load").await?;
            let held = world.get(&this, "_unparsed_routes").await?;
            let mut key = Val::None;
            let mut each_17 = Each::of(
                world,
                &world
                    .call(&loaded_entries, "items", Args::default())
                    .await?,
            )
            .await?;
            while let Some(thing_18) = each_17.next(world).await? {
                let [part_19, part_20] = unpack(world, &thing_18).await?;
                key = part_19;
                let entry = part_20;
                if !contains(world, &retired_ids, &world.get(&entry, "session_id").await?).await? {
                    world
                        .call(
                            &world.get(&this, "_entries").await?,
                            "setdefault",
                            Args::new([key.clone(), entry.clone()]),
                        )
                        .await?;
                }
            }
            let mut each_21 = Each::of(
                world,
                &world.call(&loaded_held, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_22) = each_21.next(world).await? {
                let [part_23, part_24] = unpack(world, &thing_22).await?;
                key = part_23;
                let data = part_24;
                if (!contains(
                    world,
                    &retired_ids,
                    &world
                        .call(&data, "get", Args::new([text("session_id")]))
                        .await?,
                )
                .await?)
                    && (!contains(world, &world.get(&this, "_entries").await?, &key).await?)
                {
                    world
                        .call(&held, "setdefault", Args::new([key.clone(), data.clone()]))
                        .await?;
                }
            }
            reopens_to_run = list({
                let mut all_25 = Vec::new();
                let mut each_26 = Each::of(world, &deferred_reopens).await?;
                while let Some(thing_27) = each_26.next(world).await? {
                    let [part_28, part_29] = unpack(world, &thing_27).await?;
                    let k = part_28;
                    let owner = part_29;
                    if !((!contains(world, &retired_ids, &owner).await?)
                        && (is_same(
                            &world
                                .call(
                                    &world.get(&this, "_entries").await?,
                                    "get",
                                    Args::new([k.clone()]),
                                )
                                .await?,
                            &world
                                .call(&loaded_entries, "get", Args::new([k.clone()]))
                                .await?,
                        )))
                    {
                        continue;
                    }
                    all_25.push(Val::tuple([k.clone(), owner.clone()]));
                }
                all_25
            });
            world
                .call(
                    &world.get(&this, "_rows_pending").await?,
                    "update",
                    Args::new([list({
                        let mut all_30 = Vec::new();
                        let mut each_31 = Each::of(world, &reopens_to_run).await?;
                        while let Some(thing_32) = each_31.next(world).await? {
                            let [part_33, part_34] = unpack(world, &thing_32).await?;
                            let _unused = part_33;
                            let owner = part_34;
                            all_30.push(owner.clone());
                        }
                        all_30
                    })]),
                )
                .await?;
            handed_back = {
                let new_35 = NewDict::default();
                let mut each_36 = Each::of(world, &reopens_to_run).await?;
                while let Some(thing_37) = each_36.next(world).await? {
                    let [part_38, part_39] = unpack(world, &thing_37).await?;
                    let k = part_38;
                    let _unused = part_39;
                    new_35.put(
                        k.clone(),
                        Val::tuple([item(world, &loaded_entries, &k).await?, {
                            let new_40 = NewDict::default();
                            let mut each_41 = Each::of(
                                world,
                                &world
                                    .look_up("gateway.session_persistence:_HAND_BACK_FIELDS")
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_42) = each_41.next(world).await? {
                                let f = thing_42;
                                new_40.put(
                                    f.clone(),
                                    call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([
                                            item(world, &loaded_entries, &k).await?,
                                            f.clone(),
                                        ]),
                                    )
                                    .await?,
                                );
                            }
                            new_40.done()
                        }]),
                    );
                }
                new_35.done()
            };
            world.call(&retired_ids, "clear", Args::default()).await?;
            world.set(&this, "_loaded", Val::Bool(true)).await?;
            world
                .set(&this, "_routing_db_loaded", db_load_succeeded.clone())
                .await?;
            let new_43 = pre_prune_baseline.clone();
            world
                .set(
                    &world.get(&this, "_state").await?,
                    "routing_fallback_baseline",
                    new_43,
                )
                .await?;
            world
                .call(&this, "_promote_held_routes_locked", Args::default())
                .await?;
            if world.is_true(&needs_save).await? {
                save = world
                    .call(&this, "_routing_save_locked", Args::default())
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_15, done_16).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_true(
                &world
                    .call(
                        &this,
                        "_reopen_handed_back_owners_unlocked",
                        Args::new([
                            reopens_to_run.clone(),
                            handed_back.clone(),
                            pre_prune_entries.clone(),
                        ]),
                    )
                    .await?,
            )
            .await?
            && !save.is_none()
        {
            let scope_44 = world.get(&this, "_lock").await?;
            enter(world, &scope_44).await?;
            let done_45 = block(async {
                save = world
                    .call(&this, "_routing_save_locked", Args::default())
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_44, done_45).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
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
        if world.is_true(&mirror_retired).await?
            && world.is_true(&db_load_succeeded).await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([this.clone(), text("_write_sessions_json"), Val::Bool(true)]),
                    )
                    .await?,
                )
                .await?)
        {
            let mut done_46 = block(async {
                world
                    .call(&this, "strip_retired_mirror_routes", Args::default())
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_47) = &done_46 {
                let error_47 = error_47.clone();
                if takes(world, &error_47, &world.name("builtins:Exception")?).await? {
                    done_46 = block(async {
world.call(&world.look_up("gateway.session_persistence:logger").await?, "warning", Args::new([text("gateway.session: could not strip retired routes from sessions.json")]).with("exc_info", error_47.clone())).await?;
Ok(Flow::Next)
}).await;
                }
            }
            match done_46? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::None)
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin._reopen_handed_back_owners_unlocked`
fn session_persistence_mixin_reopen_handed_back_owners_unlocked(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let reopens = locals.take("reopens");
        let handed_back = locals.take("handed_back");
        let delegate_entries = locals.take("delegate_entries");
        let failed = list(vec![]);
        let mut key = Val::None;
        let mut owner = Val::None;
        let mut exc = Val::None;
        let mut each_1 = Each::of(world, &reopens).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            key = part_3;
            owner = part_4;
            let store = world
                .call(&this, "_persistence_for_key", Args::new([key.clone()]))
                .await?;
            let mut done_5 = block(async {
                if !store.is_none() {
                    world
                        .call(
                            &world.get(&store, "sessions").await?,
                            "reopen",
                            Args::new([owner.clone()]),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_6.clone());
                    done_5 = block(async {
world.call(&world.look_up("gateway.session_persistence:logger").await?, "warning", Args::new([text("gateway.session: could not reopen %s to hand route %r back; keeping its delegate route for a retry: %s"), owner.clone(), key.clone(), exc.clone()]).with("exc_info", error_6.clone())).await?;
world.call(&failed, "append", Args::new([key.clone()])).await?;
Ok(Flow::Next)
}).await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        if !world.is_true(&reopens).await? {
            return Ok(Val::Bool(false));
        }
        let scope_7 = world.get(&this, "_lock").await?;
        enter(world, &scope_7).await?;
        let done_8 = block(async {
            let mut field = Val::None;
            let mut value = Val::None;
            let mut each_9 = Each::of(world, &failed).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                key = thing_10;
                let [part_11, part_12] =
                    unpack(world, &item(world, &handed_back, &key).await?).await?;
                let published = part_11;
                let handed = part_12;
                if !is_same(
                    &world
                        .call(
                            &world.get(&this, "_entries").await?,
                            "get",
                            Args::new([key.clone()]),
                        )
                        .await?,
                    &published,
                ) {
                    continue;
                }
                let mut each_13 =
                    Each::of(world, &world.call(&handed, "items", Args::default()).await?).await?;
                while let Some(thing_14) = each_13.next(world).await? {
                    let [part_15, part_16] = unpack(world, &thing_14).await?;
                    field = part_15;
                    value = part_16;
                    if equal(
                        world,
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([published.clone(), field.clone()]),
                        )
                        .await?,
                        &value,
                    )
                    .await?
                    {
                        call(
                            world,
                            "builtins:setattr",
                            Args::new([
                                published.clone(),
                                field.clone(),
                                call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([
                                        item(world, &delegate_entries, &key).await?,
                                        field.clone(),
                                    ]),
                                )
                                .await?,
                            ]),
                        )
                        .await?;
                    }
                }
            }
            let pending = world.get(&this, "_rows_pending").await?;
            let mut each_17 = Each::of(world, &reopens).await?;
            while let Some(thing_18) = each_17.next(world).await? {
                let [part_19, part_20] = unpack(world, &thing_18).await?;
                let _unused = part_19;
                owner = part_20;
                world
                    .call(&pending, "discard", Args::new([owner.clone()]))
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_7, done_8).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(world, "builtins:bool", Args::new([failed.clone()])).await
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin._reconcile_recovered_routing_unlocked`
fn session_persistence_mixin_reconcile_recovered_routing_unlocked(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = world.get(&this, "_routing_persistence").await?;
        if store.is_none() {
            return Ok(Val::None);
        }
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let new_3 = Val::Bool(true);
            world
                .set(
                    &world.get(&this, "_state").await?,
                    "reconcile_in_progress",
                    new_3,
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
        let done_4 = block(async {
            world
                .call(
                    &this,
                    "_reconcile_durable_rows_unlocked",
                    Args::new([store.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        let end_5 = block(async {
            let scope_6 = world.get(&this, "_lock").await?;
            enter(world, &scope_6).await?;
            let done_7 = block(async {
                let new_8 = Val::Bool(false);
                world
                    .set(
                        &world.get(&this, "_state").await?,
                        "reconcile_in_progress",
                        new_8,
                    )
                    .await?;
                world
                    .call(
                        &world.get(&this, "_state.retired_during_load").await?,
                        "clear",
                        Args::default(),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_6, done_7).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_5 {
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

/// `gateway.session_persistence:SessionPersistenceMixin._reconcile_durable_rows_unlocked`
fn session_persistence_mixin_reconcile_durable_rows_unlocked(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = locals.take("store");
        let mut durable = Val::None;
        let mut exc = Val::None;
        let mut done_1 = block(async {
            durable = world
                .call(
                    &world.get(&store, "routing").await?,
                    "load_routing_entries",
                    Args::default().with(
                        "routing_scope",
                        world.call(&this, "_routing_scope", Args::default()).await?,
                    ),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("gateway.session_persistence:logger").await?,
                            "warning",
                            Args::new([
                                text("gateway.session: recovered state.db routing load failed: %s"),
                                exc.clone(),
                            ])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let parsed = list(vec![]);
        let parsed_entries = list(vec![]);
        let mut key = Val::None;
        let mut each_3 = Each::of(
            world,
            &world.call(&durable, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            key = part_5;
            let entry_json = part_6;
            let durable_entry = world
                .call(
                    &this,
                    "_routing_entry_from_json",
                    Args::new([key.clone(), entry_json.clone()]),
                )
                .await?;
            world
                .call(
                    &parsed,
                    "append",
                    Args::new([Val::tuple([
                        key.clone(),
                        durable_entry.clone(),
                        entry_json.clone(),
                    ])]),
                )
                .await?;
            if !durable_entry.is_none() {
                world
                    .call(
                        &parsed_entries,
                        "append",
                        Args::new([durable_entry.clone()]),
                    )
                    .await?;
            }
        }
        world
            .call(
                &this,
                "_heal_missing_origins",
                Args::new([parsed_entries.clone()]),
            )
            .await?;
        let durable_rows = world
            .call(&this, "_parsed_routing_rows", Args::new([durable.clone()]))
            .await?;
        let mut missing_entries = Val::None;
        let scope_7 = world.get(&this, "_lock").await?;
        enter(world, &scope_7).await?;
        let done_8 = block(async {
            missing_entries = list({
                let mut all_9 = Vec::new();
                let mut each_10 = Each::of(
                    world,
                    &world
                        .call(
                            &world.get(&this, "_entries").await?,
                            "items",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let [part_12, part_13] = unpack(world, &thing_11).await?;
                    let k = part_12;
                    let e = part_13;
                    if !(world.get(&e, "origin").await?.is_none()) {
                        continue;
                    }
                    all_9.push(Val::tuple([
                        k.clone(),
                        world.get(&e, "session_id").await?,
                        e.clone(),
                    ]));
                }
                all_9
            });
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_7, done_8).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let healed_fallback = NewDict::default().done();
        let mut sid = Val::None;
        let mut origin = Val::None;
        let mut each_14 = Each::of(world, &missing_entries).await?;
        while let Some(thing_15) = each_14.next(world).await? {
            let [part_16, part_17, part_18] = unpack(world, &thing_15).await?;
            key = part_16;
            sid = part_17;
            let entry = part_18;
            origin = world
                .call(&this, "_stored_origin", Args::new([entry.clone()]))
                .await?;
            if !origin.is_none() {
                put_item(
                    world,
                    &healed_fallback,
                    &key,
                    Val::tuple([sid.clone(), origin.clone()]),
                )
                .await?;
            }
        }
        let mut save = Val::None;
        let scope_19 = world.get(&this, "_lock").await?;
        enter(world, &scope_19).await?;
        let done_20 = block(async {
            let merged = world
                .call(
                    &this,
                    "_merge_recovered_routing_locked",
                    Args::new([parsed.clone()]),
                )
                .await?;
            if world.is_true(&merged).await? {
                let mut each_21 = Each::of(
                    world,
                    &world
                        .call(&healed_fallback, "items", Args::default())
                        .await?,
                )
                .await?;
                while let Some(thing_22) = each_21.next(world).await? {
                    let [part_23, part_24] = unpack(world, &thing_22).await?;
                    key = part_23;
                    let [part_25, part_26] = unpack(world, &part_24).await?;
                    sid = part_25;
                    origin = part_26;
                    let live = world
                        .call(
                            &world.get(&this, "_entries").await?,
                            "get",
                            Args::new([key.clone()]),
                        )
                        .await?;
                    if !live.is_none()
                        && (equal(world, &world.get(&live, "session_id").await?, &sid).await?)
                        && (world.get(&live, "origin").await?.is_none())
                    {
                        world.set(&live, "origin", origin.clone()).await?;
                    }
                }
            }
            world
                .call(&this, "_promote_held_routes_locked", Args::default())
                .await?;
            if world.is_true(&merged).await?
                && (!equal(
                    world,
                    &world
                        .call(&this, "_routing_data_locked", Args::default())
                        .await?,
                    &durable_rows,
                )
                .await?)
            {
                save = world
                    .call(&this, "_routing_save_locked", Args::default())
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_19, done_20).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !save.is_none() {
            let mut saved = Val::None;
            let mut done_27 = block(async {
                saved = world
                    .call(
                        &this,
                        "_persist_routing_data",
                        Args::default().all(&save, world).await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_28) = &done_27 {
                let error_28 = error_28.clone();
                if takes(world, &error_28, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_28.clone());
                    done_27 = block(async {
saved = Val::Bool(false);
world.call(&world.look_up("gateway.session_persistence:logger").await?, "warning", Args::new([text("gateway.session: could not persist routing reconciled after state.db recovery: %s"), exc.clone()]).with("exc_info", error_28.clone())).await?;
Ok(Flow::Next)
}).await;
                }
            }
            match done_27? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if !world.is_true(&saved).await? {
                let scope_29 = world.get(&this, "_state.save_lock").await?;
                enter(world, &scope_29).await?;
                let done_30 = block(async {
                    world
                        .call(
                            &world.get(&this, "_state").await?,
                            "mark_db_sync",
                            Args::default().with("failed", Val::Bool(true)),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_29, done_30).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => {}
                }
            }
        }
        Ok(Val::None)
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin._merge_recovered_routing_locked`
fn session_persistence_mixin_merge_recovered_routing_locked(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let parsed = locals.take("parsed");
        let state = world.get(&this, "_state").await?;
        let baseline = world.get(&state, "routing_fallback_baseline").await?;
        if world
            .is_true(&world.get(&state, "routing_db_loaded").await?)
            .await?
            || baseline.is_none()
        {
            return Ok(Val::Bool(false));
        }
        let retired_ids = world.get(&state, "retired_during_load").await?;
        let current = world
            .call(&this, "_routing_data_locked", Args::default())
            .await?;
        let held = world.get(&state, "unparsed_routes").await?;
        let mut raw = Val::None;
        let mut each_1 = Each::of(world, &parsed).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5] = unpack(world, &thing_2).await?;
            let key = part_3;
            let durable_entry = part_4;
            let entry_json = part_5;
            if durable_entry.is_none() {
                if world.is_true(&retired_ids).await? {
                    let scope_6 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([world.name("builtins:ValueError")?]),
                    )
                    .await?;
                    enter(world, &scope_6).await?;
                    let done_7 = block(async {
                        raw = call(world, "json:loads", Args::new([entry_json.clone()])).await?;
                        if world
                            .is_instance(&raw, &world.name("builtins:dict")?)
                            .await?
                            && (contains(
                                world,
                                &retired_ids,
                                &world
                                    .call(&raw, "get", Args::new([text("session_id")]))
                                    .await?,
                            )
                            .await?)
                        {
                            return Ok(Flow::Continue);
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_6, done_7).await? {
                        Flow::Next => {}
                        Flow::Return(value) => return Ok(value),
                        Flow::Break => break,
                        Flow::Continue => continue,
                    }
                }
                if (!contains(world, &world.get(&this, "_entries").await?, &key).await?)
                    && ((!contains(world, &baseline, &key).await?)
                        || ((contains(world, &held, &key).await?)
                            && (equal(
                                world,
                                &item(world, &held, &key).await?,
                                &item(world, &baseline, &key).await?,
                            )
                            .await?)))
                {
                    world
                        .call(
                            &this,
                            "_keep_unparsed_route",
                            Args::new([key.clone(), entry_json.clone()]).with("held", held.clone()),
                        )
                        .await?;
                }
                continue;
            }
            if contains(
                world,
                &retired_ids,
                &world.get(&durable_entry, "session_id").await?,
            )
            .await?
            {
                continue;
            }
            if !contains(world, &baseline, &key).await? {
                world
                    .call(
                        &world.get(&this, "_entries").await?,
                        "setdefault",
                        Args::new([key.clone(), durable_entry.clone()]),
                    )
                    .await?;
            } else if !contains(world, &current, &key).await? {
                continue;
            } else if equal(
                world,
                &item(world, &current, &key).await?,
                &item(world, &baseline, &key).await?,
            )
            .await?
            {
                let new_8 = durable_entry.clone();
                put_item(world, &world.get(&this, "_entries").await?, &key, new_8).await?;
                world
                    .call(&held, "pop", Args::new([key.clone(), Val::None]))
                    .await?;
            }
        }
        world.call(&retired_ids, "clear", Args::default()).await?;
        world
            .set(&state, "routing_db_loaded", Val::Bool(true))
            .await?;
        world
            .set(&state, "routing_fallback_baseline", Val::None)
            .await?;
        world
            .set(
                &state,
                "db_replace_floor",
                world.get(&state, "routing_generation").await?,
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin._routing_scope`
fn session_persistence_mixin_routing_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "gateway.session_persistence:Path",
                                Args::new([world.get(&this, "sessions_dir").await?]),
                            )
                            .await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "builtins:str",
                            Args::new([world.get(&this, "sessions_dir").await?]),
                        )
                        .await?,
                    ));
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

/// `gateway.session_persistence:SessionPersistenceMixin._chat_labels_meta_key`
fn session_persistence_mixin_chat_labels_meta_key(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform = locals.take("platform");
        let scope_id = locals.take("scope_id");
        let chat_id = locals.take("chat_id");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("gateway_chat_labels:");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([platform.clone(), text("value"), platform.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(":");
            shown_1 += &shown(
                world,
                &{
                    let first_2 = scope_id.clone();
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("")
                    }
                },
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(":");
            shown_1 += &shown(world, &chat_id, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin.chat_labels`
fn session_persistence_mixin_chat_labels(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let platform = locals.take("platform");
        let scope_id = locals.take("scope_id");
        let chat_id = locals.take("chat_id");
        let store = world.get(&this, "_routing_persistence").await?;
        if store.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:LookupError",
                    Args::new([text("session database unavailable")]),
                )
                .await?,
            )
            .await);
        }
        let raw = world
            .call(
                &world.get(&store, "state_meta").await?,
                "get",
                Args::new([world
                    .call(
                        &this,
                        "_chat_labels_meta_key",
                        Args::new([platform.clone(), scope_id.clone(), chat_id.clone()]),
                    )
                    .await?]),
            )
            .await?;
        if !world.is_true(&raw).await? {
            return Ok(Val::None);
        }
        let [part_1, part_2] = unpack(
            world,
            &call(world, "json:loads", Args::new([raw.clone()])).await?,
        )
        .await?;
        let chat_name = part_1;
        let chat_topic = part_2;
        Ok(Val::tuple([chat_name.clone(), chat_topic.clone()]))
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin._load_routing_rows_into`
fn session_persistence_mixin_load_routing_rows_into(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let entries = locals.take("entries");
        let held = locals.take("held");
        let store = world.get(&this, "_routing_persistence").await?;
        if store.is_none() {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &world.get(&store, "routing").await?,
                                "load_routing_entries",
                                Args::default().with(
                                    "routing_scope",
                                    world.call(&this, "_routing_scope", Args::default()).await?,
                                ),
                            )
                            .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let key = part_4;
                let entry_json = part_5;
                let entry = world
                    .call(
                        &this,
                        "_routing_entry_from_json",
                        Args::new([key.clone(), entry_json.clone()]),
                    )
                    .await?;
                if !entry.is_none() {
                    put_item(world, &entries, &key, entry.clone()).await?;
                } else {
                    world
                        .call(
                            &this,
                            "_keep_unparsed_route",
                            Args::new([key.clone(), entry_json.clone()]).with("held", held.clone()),
                        )
                        .await?;
                }
            }
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_6.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("gateway.session_persistence:logger").await?,
                            "warning",
                            Args::new([
                                text("gateway.session: state.db routing load failed: %s"),
                                e.clone(),
                            ])
                            .with("exc_info", error_6.clone()),
                        )
                        .await?;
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
        Ok(Val::None)
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin._keep_unparsed_route`
fn session_persistence_mixin_keep_unparsed_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let entry_json = locals.take("entry_json");
        let held = locals.take("held");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:ValueError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let data = call(world, "json:loads", Args::new([entry_json.clone()])).await?;
            if world
                .is_instance(&data, &world.name("builtins:dict")?)
                .await?
                && world
                    .is_true(
                        &world
                            .call(&data, "get", Args::new([text("session_id")]))
                            .await?,
                    )
                    .await?
                && world
                    .is_true(
                        &call(
                            world,
                            "gateway.session_persistence:_fails_only_on_platform",
                            Args::new([data.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                let target = if !held.is_none() {
                    held.clone()
                } else {
                    world.get(&this, "_unparsed_routes").await?
                };
                put_item(world, &target, &key, data.clone()).await?;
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

/// `gateway.session_persistence:SessionPersistenceMixin._promote_held_routes_locked`
fn session_persistence_mixin_promote_held_routes_locked(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let platform = world.look_up("gateway.config:Platform").await?;
        let held = world.get(&this, "_unparsed_routes").await?;
        let mut entry = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:list",
                Args::new([world.call(&held, "items", Args::default()).await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let key = part_3;
            let data = part_4;
            if !contains(world, &world.get(&this, "_entries").await?, &key).await? {
                if !contains(
                    world,
                    &world.get(&platform, "_value2member_map_").await?,
                    &world
                        .call(
                            &item(world, &data, &text("origin")).await?,
                            "get",
                            Args::new([text("platform")]),
                        )
                        .await?,
                )
                .await?
                {
                    continue;
                }
                entry = world
                    .call(
                        &this,
                        "_routing_entry_from_json",
                        Args::new([
                            key.clone(),
                            call(world, "json:dumps", Args::new([data.clone()])).await?,
                        ]),
                    )
                    .await?;
                if entry.is_none() {
                    continue;
                }
                let new_5 = entry.clone();
                put_item(world, &world.get(&this, "_entries").await?, &key, new_5).await?;
            }
            remove_item(world, &held, &key).await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin._ensure_loaded_locked`
fn session_persistence_mixin_ensure_loaded_locked(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.is_true(&world.get(&this, "_loaded").await?).await? {
            let owes_save = world
                .call(
                    &this,
                    "_reconcile_recovered_routing_locked",
                    Args::default(),
                )
                .await?;
            world
                .call(&this, "_promote_held_routes_locked", Args::default())
                .await?;
            if world.is_true(&owes_save).await? {
                world.call(&this, "_save", Args::default()).await?;
            } else if world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "_state").await?,
                            "db_retry_due",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
                && (!world.get(&this, "_routing_persistence").await?.is_none())
            {
                let mut done_1 = block(async {
                    world.call(&this, "_save", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_2) = &done_1 {
                    let error_2 = error_2.clone();
                    if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                        let exc = Val::from(error_2.clone());
                        done_1 = block(async {
                            world
                                .call(
                                    &world.look_up("gateway.session_persistence:logger").await?,
                                    "warning",
                                    Args::new([
                                        text(
                                            "gateway.session: routing retry to state.db failed: %s",
                                        ),
                                        exc.clone(),
                                    ])
                                    .with("exc_info", error_2.clone()),
                                )
                                .await?;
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
            }
            return Ok(Val::None);
        }
        world
            .call(
                &world.get(&this, "sessions_dir").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        let db_load_succeeded = world
            .call(
                &this,
                "_load_routing_rows_into",
                Args::new([
                    world.get(&this, "_entries").await?,
                    world.get(&this, "_unparsed_routes").await?,
                ]),
            )
            .await?;
        let db_had_entries = {
            let first_3 = db_load_succeeded.clone();
            if world.is_true(&first_3).await? {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world.get(&this, "_entries").await?]),
                )
                .await?
            } else {
                first_3
            }
        };
        let mirror_retired = world
            .call(
                &this,
                "_import_legacy_sessions_json_into",
                Args::new([
                    world.get(&this, "_entries").await?,
                    world.get(&this, "_unparsed_routes").await?,
                    db_had_entries.clone(),
                ]),
            )
            .await?;
        world.set(&this, "_loaded", Val::Bool(true)).await?;
        world
            .set(&this, "_routing_db_loaded", db_load_succeeded.clone())
            .await?;
        world
            .call(
                &this,
                "_heal_missing_origins",
                Args::new([world
                    .call(
                        &world.get(&this, "_entries").await?,
                        "values",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
        let new_4 = if world.is_true(&db_load_succeeded).await? {
            Val::None
        } else {
            world
                .call(&this, "_routing_data_locked", Args::default())
                .await?
        };
        world
            .set(
                &world.get(&this, "_state").await?,
                "routing_fallback_baseline",
                new_4,
            )
            .await?;
        if world.is_true(&mirror_retired).await? && world.is_true(&db_load_succeeded).await? {
            world.call(&this, "_save", Args::default()).await?;
            if !(world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([this.clone(), text("_write_sessions_json"), Val::Bool(true)]),
                    )
                    .await?,
                )
                .await?)
            {
                let mut done_5 = block(async {
                    world
                        .call(&this, "strip_retired_mirror_routes", Args::default())
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_6) = &done_5 {
                    let error_6 = error_6.clone();
                    if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                        done_5 = block(async {
world.call(&world.look_up("gateway.session_persistence:logger").await?, "warning", Args::new([text("gateway.session: could not strip retired routes from sessions.json")]).with("exc_info", error_6.clone())).await?;
Ok(Flow::Next)
}).await;
                    }
                }
                match done_5? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => {}
                }
            }
        }
        world
            .call(&this, "_prune_stale_sessions_locked", Args::default())
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin._heal_missing_origins`
fn session_persistence_mixin_heal_missing_origins(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let entries = locals.take("entries");
        let mut each_1 = Each::of(world, &entries).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            if world.get(&entry, "origin").await?.is_none() {
                world
                    .set(
                        &entry,
                        "origin",
                        world
                            .call(&this, "_stored_origin", Args::new([entry.clone()]))
                            .await?,
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin._import_legacy_sessions_json_into`
fn session_persistence_mixin_import_legacy_sessions_json_into(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let entries = locals.take("entries");
        let held = locals.take("held");
        let db_had_entries = locals.take("db_had_entries");
        let sessionentry = world.look_up("gateway.session:SessionEntry").await?;
        let sessions_file = op(
            world,
            Op::Div,
            &world.get(&this, "sessions_dir").await?,
            &text("sessions.json"),
        )
        .await?;
        let mut retired = Val::Int(0);
        if !(world
            .is_true(
                &world
                    .call(&sessions_file, "exists", Args::default())
                    .await?,
            )
            .await?)
        {
            return Ok(retired.clone());
        }
        let mut e = Val::None;
        let mut done_1 = block(async {
let mut data = Val::None;
let scope_2 = call(world, "builtins:open", Args::new([sessions_file.clone(), text("r")]).with("encoding", text("utf-8-sig"))).await?;
let entered_4 = enter(world, &scope_2).await?;
let done_3 = block(async {
let f = entered_4;
data = call(world, "json:load", Args::new([f.clone()])).await?;
Ok(Flow::Next)
}).await;
match leave(world, &scope_2, done_3).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
let mut imported = Val::Int(0);
let mut store = Val::None;
let mut each_5 = Each::of(world, &world.call(&data, "items", Args::default()).await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let [part_7, part_8] = unpack(world, &thing_6).await?;
let key = part_7;
let entry_data = part_8;
if world.is_true(&world.call(&key, "startswith", Args::new([text("_")])).await?).await? || (contains(world, &entries, &key).await?) || (contains(world, &held, &key).await?) {
continue;
}
if !(world.is_instance(&entry_data, &world.name("builtins:dict")?).await?) {
world.call(&world.look_up("gateway.session_persistence:logger").await?, "warning", Args::new([text("Skipping invalid session entry %r: expected dict, got %s"), key.clone(), world.get(&call(world, "builtins:type", Args::new([entry_data.clone()])).await?, "__name__").await?])).await?;
continue;
}
let mut done_9 = block(async {
store = world.get(&this, "_routing_persistence").await?;
if !store.is_none() && world.is_true(&world.call(&world.get(&store, "routing").await?, "route_retired", Args::new([key.clone(), call(world, "json:dumps", Args::new([{ let new_10 = NewDict::default();
new_10.put(text("session_id"), item(world, &entry_data, &text("session_id")).await?);
new_10.done() }])).await?])).await?).await? {
retired = change(world, Op::Add, &retired, &Val::Int(1)).await?;
return Ok(Flow::Continue);
}
put_item(world, &entries, &key, world.call(&sessionentry, "from_dict", Args::new([entry_data.clone()])).await?).await?;
imported = change(world, Op::Add, &imported, &Val::Int(1)).await?;
Ok(Flow::Next)
}).await;
if let Err(error_11) = &done_9 {
let error_11 = error_11.clone();
if takes(world, &error_11, &Val::tuple([world.name("builtins:ValueError")?, world.name("builtins:KeyError")?, world.name("builtins:TypeError")?])).await? {
e = Val::from(error_11.clone());
done_9 = block(async {
world.call(&world.look_up("gateway.session_persistence:logger").await?, "warning", Args::new([text("Skipping invalid session entry %r: %s"), key.clone(), e.clone()])).await?;
world.call(&this, "_keep_unparsed_route", Args::new([key.clone(), call(world, "json:dumps", Args::new([entry_data.clone()])).await?]).with("held", held.clone())).await?;
Ok(Flow::Next)
}).await;
}
}
match done_9? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
Flow::Break => break,
Flow::Continue => continue,
}
}
if world.is_true(&imported).await? && world.is_true(&db_had_entries).await? {
world.call(&world.look_up("gateway.session_persistence:logger").await?, "info", Args::new([text("gateway.session: imported %d legacy sessions.json entr%s missing from state.db routing table"), imported.clone(), if equal(world, &imported, &Val::Int(1)).await? { text("y") } else { text("ies") }])).await?;
}
Ok(Flow::Next)
}).await;
        if let Err(error_12) = &done_1 {
            let error_12 = error_12.clone();
            if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
                e = Val::from(error_12.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("gateway.session_persistence:logger").await?,
                            "warning",
                            Args::new([
                                text("gateway.session: failed to load legacy sessions.json: %s"),
                                e.clone(),
                            ])
                            .with("exc_info", error_12.clone()),
                        )
                        .await?;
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
        Ok(retired.clone())
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin._prune_stale_entries_dict`
fn session_persistence_mixin_prune_stale_entries_dict(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let entries = locals.take("entries");
        let held = locals.take("held");
        let defer_reopens = locals.take("defer_reopens");
        if !world.is_true(&entries).await? {
            return Ok(Val::tuple([list(vec![]), Val::Int(0)]));
        }
        let stale_keys = list(vec![]);
        let mut recovered_keys = Val::Int(0);
        let mut key = Val::None;
        let mut done_1 = block(async {
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:list",
                    Args::new([world.call(&entries, "items", Args::default()).await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                key = part_4;
                let entry = part_5;
                let store = world
                    .call(&this, "_persistence_for_key", Args::new([key.clone()]))
                    .await?;
                if store.is_none() {
                    continue;
                }
                let row = world
                    .call(
                        &world.get(&store, "sessions").await?,
                        "get",
                        Args::new([world.get(&entry, "session_id").await?]),
                    )
                    .await?;
                if row.is_none() || (world.get(&row, "end_reason").await?.is_none()) {
                    continue;
                }
                let verdict = world
                    .call(
                        &this,
                        "_stale_entry_verdict",
                        Args::new([key.clone(), entry.clone(), row.clone()])
                            .with("defer_reopens", defer_reopens.clone()),
                    )
                    .await?;
                if equal(world, &verdict, &text("prune")).await? {
                    world
                        .call(&stale_keys, "append", Args::new([key.clone()]))
                        .await?;
                } else if !verdict.is_none() {
                    put_item(world, &entries, &key, verdict.clone()).await?;
                    recovered_keys = change(world, Op::Add, &recovered_keys, &Val::Int(1)).await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_6.clone());
                done_1 = block(async {
world.call(&world.look_up("gateway.session_persistence:logger").await?, "warning", Args::new([text("gateway.session: stale-entry pruning skipped due to DB error: %s"), exc.clone()]).with("exc_info", error_6.clone())).await?;
return Ok(Flow::Return(Val::tuple([list(vec![]), Val::Int(0)])));
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut each_7 = Each::of(world, &stale_keys).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            key = thing_8;
            world
                .call(&entries, "pop", Args::new([key.clone(), Val::None]))
                .await?;
            world
                .call(&held, "pop", Args::new([key.clone(), Val::None]))
                .await?;
        }
        Ok(Val::tuple([stale_keys.clone(), recovered_keys.clone()]))
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin._stale_entry_verdict`
fn session_persistence_mixin_stale_entry_verdict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let entry = locals.take("entry");
        let row = locals.take("row");
        let defer_reopens = locals.take("defer_reopens");
        let now = world.look_up("gateway.session_lifecycle:_now").await?;
        let local_target = world
            .call(&this, "_local_receipt_target", Args::new([entry.clone()]))
            .await?;
        if !local_target.is_none() {
            if equal(
                world,
                &local_target,
                &world.get(&entry, "session_id").await?,
            )
            .await?
            {
                return Ok(Val::None);
            }
            let copy = world.look_up("copy").await?;
            let repointed = world
                .call(&copy, "copy", Args::new([entry.clone()]))
                .await?;
            world
                .set(&repointed, "session_id", local_target.clone())
                .await?;
            world.call(&world.look_up("gateway.session_persistence:logger").await?, "warning", Args::new([text("gateway.session: repointing stale sessions.json entry %r from ended %s (end_reason=%r) to its local receipt target %s"), key.clone(), world.get(&entry, "session_id").await?, world.get(&row, "end_reason").await?, local_target.clone()])).await?;
            return Ok(repointed.clone());
        }
        let mut recovered_entry = Val::None;
        let is_delegate_child_row = world
            .look_up("gateway.session_lifecycle:is_delegate_child_row")
            .await?;
        if (!world.get(&entry, "origin").await?.is_none())
            && world
                .is_true(
                    &world
                        .call(
                            &is_delegate_child_row,
                            "__call__",
                            Args::new([world
                                .call(&row, "as_session_row", Args::default())
                                .await?]),
                        )
                        .await?,
                )
                .await?
            && !(world
                .is_true(
                    &world
                        .call(&this, "_route_reset_reason", Args::new([entry.clone()]))
                        .await?,
                )
                .await?)
        {
            let owner = world
                .call(
                    &this,
                    "_poisoned_route_owner",
                    Args::new([key.clone(), world.get(&entry, "session_id").await?]),
                )
                .await?;
            if !owner.is_none() {
                if !defer_reopens.is_none() {
                    world
                        .call(
                            &defer_reopens,
                            "append",
                            Args::new([Val::tuple([key.clone(), owner.clone()])]),
                        )
                        .await?;
                } else {
                    world
                        .call(
                            &world
                                .get(
                                    &world
                                        .call(
                                            &this,
                                            "_persistence_for_key",
                                            Args::new([key.clone()]),
                                        )
                                        .await?,
                                    "sessions",
                                )
                                .await?,
                            "reopen",
                            Args::new([owner.clone()]),
                        )
                        .await?;
                }
                let restored = world
                    .call(
                        &this,
                        "_owner_route_entry",
                        Args::new([entry.clone(), owner.clone()]),
                    )
                    .await?;
                world.call(&world.look_up("gateway.session_persistence:logger").await?, "warning", Args::new([text("gateway.session: route %r was taken over by delegate session %s; handed back to its chat session %s"), key.clone(), world.get(&entry, "session_id").await?, owner.clone()])).await?;
                return Ok(restored.clone());
            }
        }
        if !world.get(&entry, "origin").await?.is_none() {
            let mut done_1 = block(async {
                recovered_entry = world
                    .call(
                        &this,
                        "_recover_session_from_db",
                        Args::default()
                            .with("session_key", key.clone())
                            .with("source", world.get(&entry, "origin").await?)
                            .with("now", world.call(&now, "__call__", Args::default()).await?)
                            .with("raise_on_lookup_error", Val::Bool(true)),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    let exc = Val::from(error_2.clone());
                    done_1 = block(async {
world.call(&world.look_up("gateway.session_persistence:logger").await?, "debug", Args::new([text("gateway.session: recovery lookup failed for stale sessions.json entry %r -> %s: %s"), key.clone(), world.get(&entry, "session_id").await?, exc.clone()])).await?;
return Ok(Flow::Return(Val::None));
}).await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if !recovered_entry.is_none()
            && (!equal(
                world,
                &world.get(&recovered_entry, "session_id").await?,
                &world.get(&entry, "session_id").await?,
            )
            .await?)
        {
            world.call(&world.look_up("gateway.session_persistence:logger").await?, "warning", Args::new([text("gateway.session: repointing stale sessions.json entry %r from ended %s (end_reason=%r) to recovered %s"), key.clone(), world.get(&entry, "session_id").await?, world.get(&row, "end_reason").await?, world.get(&recovered_entry, "session_id").await?])).await?;
            if world
                .is_true(&world.get(&entry, "prompt_pin").await?)
                .await?
                && (equal(
                    world,
                    &world
                        .call(
                            &this,
                            "_compression_tip_for_session_id",
                            Args::new([world.get(&entry, "session_id").await?])
                                .with("session_key", key.clone()),
                        )
                        .await?,
                    &world.get(&recovered_entry, "session_id").await?,
                )
                .await?)
            {
                world
                    .set(
                        &recovered_entry,
                        "prompt_pin",
                        world.get(&entry, "prompt_pin").await?,
                    )
                    .await?;
            }
            return Ok(recovered_entry.clone());
        }
        if !recovered_entry.is_none() {
            world.call(&world.look_up("gateway.session_persistence:logger").await?, "info", Args::new([text("gateway.session: reopened ended session %s for sessions.json entry %r (end_reason=%r); keeping route"), world.get(&entry, "session_id").await?, key.clone(), world.get(&row, "end_reason").await?])).await?;
            return Ok(Val::None);
        }
        world.call(&world.look_up("gateway.session_persistence:logger").await?, "warning", Args::new([text("gateway.session: pruning stale sessions.json entry %r -> %s (end_reason=%r); left by a crashed gateway"), key.clone(), world.get(&entry, "session_id").await?, world.get(&row, "end_reason").await?])).await?;
        Ok(text("prune"))
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin._reconcile_recovered_routing_locked`
fn session_persistence_mixin_reconcile_recovered_routing_locked(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_true(&world.get(&this, "_state.awaits_db_reconcile").await?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let store = world.get(&this, "_routing_persistence").await?;
        if store.is_none() {
            return Ok(Val::Bool(false));
        }
        let mut durable = Val::None;
        let mut done_1 = block(async {
            durable = world
                .call(
                    &world.get(&store, "routing").await?,
                    "load_routing_entries",
                    Args::default().with(
                        "routing_scope",
                        world.call(&this, "_routing_scope", Args::default()).await?,
                    ),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("gateway.session_persistence:logger").await?,
                            "warning",
                            Args::new([
                                text("gateway.session: recovered state.db routing load failed: %s"),
                                exc.clone(),
                            ])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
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
        let parsed = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &world.call(&durable, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let key = part_6;
                let entry_json = part_7;
                all_3.push(Val::tuple([
                    key.clone(),
                    world
                        .call(
                            &this,
                            "_routing_entry_from_json",
                            Args::new([key.clone(), entry_json.clone()]),
                        )
                        .await?,
                    entry_json.clone(),
                ]));
            }
            all_3
        });
        if !(world
            .is_true(
                &world
                    .call(
                        &this,
                        "_merge_recovered_routing_locked",
                        Args::new([parsed.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        world
            .call(
                &this,
                "_heal_missing_origins",
                Args::new([world
                    .call(
                        &world.get(&this, "_entries").await?,
                        "values",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::Bool(
            !equal(
                world,
                &world
                    .call(&this, "_routing_data_locked", Args::default())
                    .await?,
                &world
                    .call(&this, "_parsed_routing_rows", Args::new([durable.clone()]))
                    .await?,
            )
            .await?,
        ))
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin._persist_routing_data`
fn session_persistence_mixin_persist_routing_data(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut data = locals.take("data");
        let generation = locals.take("generation");
        let scope_1 = world.get(&this, "_state.save_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let state = world.get(&this, "_state").await?;
if ordered(world, &generation, &world.get(&state, "persisted_routing_generation").await?, std::cmp::Ordering::is_le).await? {
return Ok(Flow::Return(Val::Bool(true)));
}
let fast_persisted = world.get(&state, "fast_persisted_entries").await?;
let newer = NewDict::default().done();
let mut key = Val::None;
let mut revision = Val::None;
let mut entry_json = Val::None;
let mut each_3 = Each::of(world, &Val::tuple([fast_persisted.clone(), world.get(&state, "key_persistence_fences").await?])).await?;
while let Some(thing_4) = each_3.next(world).await? {
let source = thing_4;
let mut each_5 = Each::of(world, &call(world, "builtins:list", Args::new([world.call(&source, "items", Args::default()).await?])).await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let [part_7, part_8] = unpack(world, &thing_6).await?;
key = part_7;
let [part_9, part_10] = unpack(world, &part_8).await?;
revision = part_9;
entry_json = part_10;
if (ordered(world, &revision, &generation, std::cmp::Ordering::is_gt).await?) && (ordered(world, &revision, &item(world, &world.call(&newer, "get", Args::new([key.clone(), Val::tuple([Val::Int(0), text("")])])).await?, &Val::Int(0)).await?, std::cmp::Ordering::is_gt).await?) {
put_item(world, &newer, &key, Val::tuple([revision.clone(), entry_json.clone()])).await?;
}
}
}
let mut each_11 = Each::of(world, &world.call(&newer, "items", Args::default()).await?).await?;
while let Some(thing_12) = each_11.next(world).await? {
let [part_13, part_14] = unpack(world, &thing_12).await?;
key = part_13;
let [part_15, part_16] = unpack(world, &part_14).await?;
let _unused = part_15;
entry_json = part_16;
put_item(world, &data, &key, call(world, "json:loads", Args::new([entry_json.clone()])).await?).await?;
}
let applied = { let new_17 = NewDict::default();
let mut each_18 = Each::of(world, &world.call(&newer, "items", Args::default()).await?).await?;
while let Some(thing_19) = each_18.next(world).await? {
let [part_20, part_21] = unpack(world, &thing_19).await?;
let key_2 = part_20;
let [part_22, part_23] = unpack(world, &part_21).await?;
let revision_2 = part_22;
let _unused = part_23;
new_17.put(key_2.clone(), revision_2.clone());
}
new_17.done() };
let mut db_saved = Val::Bool(false);
let db_due = world.call(&state, "db_index_replace_allowed", Args::new([generation.clone()])).await?;
let store = if world.is_true(&db_due).await? { world.get(&this, "_routing_persistence").await? } else { Val::None };
let mut exc = Val::None;
if !store.is_none() {
let mut done_24 = block(async {
let retired = world.call(&world.get(&store, "routing").await?, "replace_routing_entries", Args::new([{ let new_25 = NewDict::default();
let mut each_26 = Each::of(world, &world.call(&data, "items", Args::default()).await?).await?;
while let Some(thing_27) = each_26.next(world).await? {
let [part_28, part_29] = unpack(world, &thing_27).await?;
let k = part_28;
let v = part_29;
new_25.put(k.clone(), call(world, "json:dumps", Args::new([v.clone()])).await?);
}
new_25.done() }]).with("routing_scope", world.call(&this, "_routing_scope", Args::default()).await?)).await?;
db_saved = Val::Bool(true);
if world.is_true(&retired).await? {
data = { let new_30 = NewDict::default();
let mut each_31 = Each::of(world, &world.call(&data, "items", Args::default()).await?).await?;
while let Some(thing_32) = each_31.next(world).await? {
let [part_33, part_34] = unpack(world, &thing_32).await?;
let k = part_33;
let v = part_34;
if !(!contains(world, &retired, &k).await?) { continue; }
new_30.put(k.clone(), v.clone());
}
new_30.done() };
}
Ok(Flow::Next)
}).await;
if let Err(error_35) = &done_24 {
let error_35 = error_35.clone();
if takes(world, &error_35, &world.name("builtins:Exception")?).await? {
exc = Val::from(error_35.clone());
done_24 = block(async {
world.call(&world.look_up("gateway.session_persistence:logger").await?, "warning", Args::new([text("gateway.session: state.db routing save failed: %s"), exc.clone()])).await?;
Ok(Flow::Next)
}).await;
}
}
match done_24? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
}
let mut db_failed = { let first_36 = db_due.clone();
if world.is_true(&first_36).await? { Val::Bool(!world.is_true(&db_saved).await?) } else { first_36 } };
let mirrored = NewDict::default().done();
let mut mirror_written = Val::Bool(false);
loop {
let write_mirror = { let first_37 = call(world, "builtins:getattr", Args::new([this.clone(), text("_write_sessions_json"), Val::Bool(true)])).await?;
if world.is_true(&first_37).await? { first_37 } else { Val::Bool(!world.is_true(&db_saved).await?) } };
let late = { let new_38 = NewDict::default();
let mut each_39 = Each::of(world, &call(world, "builtins:list", Args::new([world.call(&world.get(&state, "key_persistence_fences").await?, "items", Args::default()).await?])).await?).await?;
while let Some(thing_40) = each_39.next(world).await? {
let [part_41, part_42] = unpack(world, &thing_40).await?;
let key_2 = part_41;
let fence = part_42;
if !(ordered(world, &item(world, &fence, &Val::Int(0)).await?, &call(world, "builtins:max", Args::new([world.call(&applied, "get", Args::new([key_2.clone(), generation.clone()])).await?, world.call(&mirrored, "get", Args::new([key_2.clone(), generation.clone()])).await?])).await?, std::cmp::Ordering::is_gt).await?) { continue; }
new_38.put(key_2.clone(), fence.clone());
}
new_38.done() };
if !world.is_true(&late).await? && (world.is_true(&mirror_written).await? || !world.is_true(&write_mirror).await?) {
break;
}
let mut each_43 = Each::of(world, &world.call(&late, "items", Args::default()).await?).await?;
while let Some(thing_44) = each_43.next(world).await? {
let [part_45, part_46] = unpack(world, &thing_44).await?;
key = part_45;
let [part_47, part_48] = unpack(world, &part_46).await?;
revision = part_47;
entry_json = part_48;
if world.is_true(&db_saved).await? && !store.is_none() {
let mut done_49 = block(async {
world.call(&world.get(&store, "routing").await?, "upsert_routing_entry", Args::new([key.clone(), entry_json.clone()]).with("routing_scope", world.call(&this, "_routing_scope", Args::default()).await?)).await?;
put_item(world, &fast_persisted, &key, Val::tuple([revision.clone(), entry_json.clone()])).await?;
put_item(world, &applied, &key, revision.clone()).await?;
Ok(Flow::Next)
}).await;
if let Err(error_50) = &done_49 {
let error_50 = error_50.clone();
if takes(world, &error_50, &world.name("builtins:Exception")?).await? {
exc = Val::from(error_50.clone());
done_49 = block(async {
world.call(&world.look_up("gateway.session_persistence:logger").await?, "warning", Args::new([text("gateway.session: routing write-back of %r failed: %s"), key.clone(), exc.clone()]).with("exc_info", error_50.clone())).await?;
let [part_51, part_52, part_53] = unpack(world, &Val::tuple([Val::Bool(false), Val::Bool(true), Val::Bool(false)])).await?;
db_saved = part_51;
db_failed = part_52;
mirror_written = part_53;
Ok(Flow::Next)
}).await;
}
}
match done_49? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
Flow::Break => break,
Flow::Continue => continue,
}
}
put_item(world, &data, &key, call(world, "json:loads", Args::new([entry_json.clone()])).await?).await?;
put_item(world, &mirrored, &key, revision.clone()).await?;
mirror_written = Val::Bool(false);
}
if world.is_true(&write_mirror).await? && !world.is_true(&mirror_written).await? {
if world.is_true(&db_failed).await? {
world.call(&state, "mark_db_sync", Args::default().with("failed", Val::Bool(true))).await?;
}
world.call(&this, "_write_routing_mirror", Args::new([data.clone(), db_saved.clone()])).await?;
mirror_written = Val::Bool(true);
}
}
if world.is_true(&db_due).await? {
world.call(&state, "mark_db_sync", Args::default().with("failed", db_failed.clone())).await?;
}
world.set(&state, "persisted_routing_generation", generation.clone()).await?;
let mut each_54 = Each::of(world, &list({ let mut all_56 = Vec::new();
let mut each_57 = Each::of(world, &world.call(&fast_persisted, "items", Args::default()).await?).await?;
while let Some(thing_58) = each_57.next(world).await? {
let [part_59, part_60] = unpack(world, &thing_58).await?;
let k = part_59;
let [part_61, part_62] = unpack(world, &part_60).await?;
let rev = part_61;
let _unused = part_62;
if !(ordered(world, &rev, &generation, std::cmp::Ordering::is_le).await?) { continue; }
all_56.push(k.clone());
}
all_56 })).await?;
while let Some(thing_55) = each_54.next(world).await? {
key = thing_55;
remove_item(world, &fast_persisted, &key).await?;
}
return Ok(Flow::Return(Val::Bool(!world.is_true(&db_failed).await?)));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin._save_sessions_json`
fn session_persistence_mixin_save_sessions_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        call(
            world,
            "gateway.session_persistence:atomic_json_write",
            Args::new([
                op(
                    world,
                    Op::Div,
                    &world.get(&this, "sessions_dir").await?,
                    &text("sessions.json"),
                )
                .await?,
                {
                    let new_1 = NewDict::default();
                    new_1.put(
                        text("_README"),
                        world
                            .look_up("gateway.session_persistence:_SESSIONS_JSON_README")
                            .await?,
                    );
                    new_1.all(&data, world).await?;
                    new_1.done()
                },
            ])
            .with("mode", Val::Int(384)),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin._save_entries`
fn session_persistence_mixin_save_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut data = Val::None;
        let mut generation = Val::None;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4] = unpack(
                world,
                &world
                    .call(&this, "_snapshot_routing_locked", Args::default())
                    .await?,
            )
            .await?;
            data = part_3;
            generation = part_4;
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
                Args::new([data.clone(), generation.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin._save_entry`
fn session_persistence_mixin_save_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let entry_data = locals.take("entry_data");
        let lock_held = locals.take("lock_held");
        let mut revision = locals.take("revision");
        let guard = if world.is_true(&lock_held).await? {
            call(world, "contextlib:nullcontext", Args::default()).await?
        } else {
            world.get(&this, "_lock").await?
        };
        let mut entry_json = Val::None;
        if !revision.is_none() && !entry_data.is_none() {
            entry_json = call(
                world,
                "json:dumps",
                Args::new([call(world, "builtins:dict", Args::new([entry_data.clone()])).await?]),
            )
            .await?;
        } else {
            let scope_1 = guard.clone();
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                let entry = world
                    .call(
                        &world.get(&this, "_entries").await?,
                        "get",
                        Args::new([session_key.clone()]),
                    )
                    .await?;
                if entry.is_none() {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
                let serialized = if !entry_data.is_none() {
                    call(world, "builtins:dict", Args::new([entry_data.clone()])).await?
                } else {
                    world.call(&entry, "to_dict", Args::default()).await?
                };
                let [part_3, part_4] = unpack(
                    world,
                    &Val::tuple([
                        call(world, "json:dumps", Args::new([serialized.clone()])).await?,
                        world
                            .call(
                                &world.get(&this, "_state").await?,
                                "bump_key_revision_locked",
                                Args::new([session_key.clone()]),
                            )
                            .await?,
                    ]),
                )
                .await?;
                entry_json = part_3;
                revision = part_4;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let state = world.get(&this, "_state").await?;
        let store = world.get(&this, "_routing_persistence").await?;
        if !store.is_none() {
            let scope_5 = guard.clone();
            enter(world, &scope_5).await?;
            let done_6 = block(async {
                if !equal(
                    world,
                    &world
                        .call(
                            &world.get(&state, "key_revisions").await?,
                            "get",
                            Args::new([session_key.clone()]),
                        )
                        .await?,
                    &revision,
                )
                .await?
                {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_5, done_6).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            let fences = world.get(&state, "key_persistence_fences").await?;
            let mut done_7 = block(async {
                let scope_8 = world.get(&state, "save_lock").await?;
                enter(world, &scope_8).await?;
                let done_9 = block(async {
                    if ordered(
                        world,
                        &world.get(&state, "persisted_routing_generation").await?,
                        &revision,
                        std::cmp::Ordering::is_ge,
                    )
                    .await?
                    {
                        return Ok(Flow::Return(Val::Bool(false)));
                    }
                    let fast_persisted = world.get(&state, "fast_persisted_entries").await?;
                    let persisted = world
                        .call(&fast_persisted, "get", Args::new([session_key.clone()]))
                        .await?;
                    if !persisted.is_none()
                        && (ordered(
                            world,
                            &item(world, &persisted, &Val::Int(0)).await?,
                            &revision,
                            std::cmp::Ordering::is_ge,
                        )
                        .await?)
                    {
                        return Ok(Flow::Return(Val::Bool(false)));
                    }
                    let mut fence = world
                        .call(&fences, "get", Args::new([session_key.clone()]))
                        .await?;
                    if !fence.is_none()
                        && (ordered(
                            world,
                            &item(world, &fence, &Val::Int(0)).await?,
                            &revision,
                            std::cmp::Ordering::is_gt,
                        )
                        .await?)
                    {
                        return Ok(Flow::Return(Val::Bool(false)));
                    }
                    let scope = world.call(&this, "_routing_scope", Args::default()).await?;
                    world
                        .call(
                            &world.get(&store, "routing").await?,
                            "upsert_routing_entry",
                            Args::new([session_key.clone(), entry_json.clone()])
                                .with("routing_scope", scope.clone()),
                        )
                        .await?;
                    put_item(
                        world,
                        &fast_persisted,
                        &session_key,
                        Val::tuple([revision.clone(), entry_json.clone()]),
                    )
                    .await?;
                    let mut written_rev = revision.clone();
                    let mut repaired = Val::Bool(false);
                    loop {
                        fence = world
                            .call(&fences, "get", Args::new([session_key.clone()]))
                            .await?;
                        if fence.is_none()
                            || (ordered(
                                world,
                                &item(world, &fence, &Val::Int(0)).await?,
                                &written_rev,
                                std::cmp::Ordering::is_le,
                            )
                            .await?)
                        {
                            break;
                        }
                        world
                            .call(
                                &world.get(&store, "routing").await?,
                                "upsert_routing_entry",
                                Args::new([
                                    session_key.clone(),
                                    item(world, &fence, &Val::Int(1)).await?,
                                ])
                                .with("routing_scope", scope.clone()),
                            )
                            .await?;
                        put_item(world, &fast_persisted, &session_key, fence.clone()).await?;
                        written_rev = item(world, &fence, &Val::Int(0)).await?;
                        repaired = Val::Bool(true);
                    }
                    if world.is_true(&repaired).await? {
                        return Ok(Flow::Return(Val::Bool(false)));
                    }
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_8, done_9).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                return Ok(Flow::Return(Val::Bool(true)));
            })
            .await;
            if let Err(error_10) = &done_7 {
                let error_10 = error_10.clone();
                if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                    let exc = Val::from(error_10.clone());
                    done_7 = block(async {
world.call(&world.look_up("gateway.session_persistence:logger").await?, "warning", Args::new([text("gateway.session: single-entry routing save failed for %r (%s); falling back to full index rewrite"), session_key.clone(), exc.clone()])).await?;
Ok(Flow::Next)
}).await;
                }
            }
            match done_7? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if !entry_data.is_none() {
            let mut fallback_data = Val::None;
            let scope_11 = guard.clone();
            enter(world, &scope_11).await?;
            let done_12 = block(async {
                if !equal(
                    world,
                    &world
                        .call(
                            &world.get(&state, "key_revisions").await?,
                            "get",
                            Args::new([session_key.clone(), revision.clone()]),
                        )
                        .await?,
                    &revision,
                )
                .await?
                {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
                fallback_data = world
                    .call(&this, "_routing_data_locked", Args::default())
                    .await?;
                world
                    .set(
                        &state,
                        "last_full_snapshot_generation",
                        call(
                            world,
                            "builtins:max",
                            Args::new([
                                world.get(&state, "last_full_snapshot_generation").await?,
                                revision.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_11, done_12).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            put_item(
                world,
                &fallback_data,
                &session_key,
                call(world, "builtins:dict", Args::new([entry_data.clone()])).await?,
            )
            .await?;
            world
                .call(
                    &this,
                    "_persist_routing_data",
                    Args::new([fallback_data.clone(), revision.clone()]),
                )
                .await?;
            return Ok(Val::Bool(true));
        }
        world.call(&this, "_save_entries", Args::default()).await?;
        Ok(Val::Bool(true))
    })
}

/// `gateway.session_persistence:SessionPersistenceMixin.publish_external_route`
fn session_persistence_mixin_publish_external_route(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let entry = locals.take("entry");
        let entry_json = call(
            world,
            "json:dumps",
            Args::new([world.call(&entry, "to_dict", Args::default()).await?]),
        )
        .await?;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &this,
                    "_publish_route_locked",
                    Args::new([entry.clone(), entry_json.clone()]),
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

/// `gateway.session_persistence:SessionPersistenceMixin._persist_entry_candidate`
fn session_persistence_mixin_persist_entry_candidate(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let prepare_locked = locals.take("prepare_locked");
        let publish_locked = locals.take("publish_locked");
        let scope_1 = world
            .call(
                &world.get(&this, "_state").await?,
                "key_write_lock",
                Args::new([session_key.clone()]),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world.call(&this, "_ensure_loaded", Args::default()).await?;
            let mut entry = Val::None;
            let mut action = Val::None;
            let mut candidate = Val::None;
            let mut state = Val::None;
            let mut observed = Val::None;
            let mut revision = Val::None;
            let mut current = Val::None;
            let mut index = Val::None;
            loop {
                let scope_3 = world.get(&this, "_lock").await?;
                enter(world, &scope_3).await?;
                let done_4 = block(async {
                    entry = world
                        .call(
                            &world.get(&this, "_entries").await?,
                            "get",
                            Args::new([session_key.clone()]),
                        )
                        .await?;
                    if entry.is_none() {
                        return Ok(Flow::Return(Val::Bool(false)));
                    }
                    let [part_5, part_6, part_7] = unpack(
                        world,
                        &world
                            .call(&prepare_locked, "__call__", Args::new([entry.clone()]))
                            .await?,
                    )
                    .await?;
                    action = part_5;
                    candidate = part_6;
                    state = part_7;
                    if equal(world, &action, &text("abort")).await? {
                        return Ok(Flow::Return(Val::Bool(false)));
                    }
                    if equal(world, &action, &text("noop")).await? {
                        return Ok(Flow::Return(Val::Bool(true)));
                    }
                    observed = entry.clone();
                    revision = world
                        .call(
                            &world.get(&this, "_state").await?,
                            "bump_key_revision_locked",
                            Args::new([session_key.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_3, done_4).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break | Flow::Continue => continue,
                }
                let saved = world
                    .call(
                        &this,
                        "_save_entry",
                        Args::new([session_key.clone()])
                            .with("entry_data", candidate.clone())
                            .with("revision", revision.clone()),
                    )
                    .await?;
                let scope_8 = world.get(&this, "_lock").await?;
                enter(world, &scope_8).await?;
                let done_9 = block(async {
                    current = world
                        .call(
                            &world.get(&this, "_entries").await?,
                            "get",
                            Args::new([session_key.clone()]),
                        )
                        .await?;
                    if !is_same(&current, &observed) {
                        return Ok(Flow::Return(Val::Bool(false)));
                    }
                    index = world.get(&this, "_state").await?;
                    if matches!(saved.clone(), Val::Bool(false))
                        || (!equal(
                            world,
                            &world
                                .call(
                                    &world.get(&index, "key_revisions").await?,
                                    "get",
                                    Args::new([session_key.clone()]),
                                )
                                .await?,
                            &revision,
                        )
                        .await?)
                        || (ordered(
                            world,
                            &world.get(&index, "last_full_snapshot_generation").await?,
                            &revision,
                            std::cmp::Ordering::is_gt,
                        )
                        .await?)
                        || (ordered(
                            world,
                            &world.get(&index, "persisted_routing_generation").await?,
                            &revision,
                            std::cmp::Ordering::is_gt,
                        )
                        .await?)
                    {
                        return Ok(Flow::Continue);
                    }
                    return Ok(Flow::Return(
                        call(
                            world,
                            "builtins:bool",
                            Args::new([world
                                .call(
                                    &publish_locked,
                                    "__call__",
                                    Args::new([current.clone(), state.clone()]),
                                )
                                .await?]),
                        )
                        .await?,
                    ));
                })
                .await;
                match leave(world, &scope_8, done_9).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break | Flow::Continue => continue,
                }
            }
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
        "gateway.session_persistence:_fails_only_on_platform",
        fails_only_on_platform
    ),
    code!(
        "gateway.session_persistence:_held_row_entry",
        held_row_entry
    ),
    code!(
        "gateway.session_persistence:_apply_to_held_row",
        apply_to_held_row
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin.retire_runtime_sessions",
        session_persistence_mixin_retire_runtime_sessions
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin.fence_retired_routes",
        session_persistence_mixin_fence_retired_routes
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin.strip_retired_mirror_routes",
        session_persistence_mixin_strip_retired_mirror_routes
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._profile_home_for_key",
        session_persistence_mixin_profile_home_for_key
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._owner_key_for_session_id",
        session_persistence_mixin_owner_key_for_session_id
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._ensure_loaded",
        session_persistence_mixin_ensure_loaded
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._cold_load_unlocked",
        session_persistence_mixin_cold_load_unlocked
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._reopen_handed_back_owners_unlocked",
        session_persistence_mixin_reopen_handed_back_owners_unlocked
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._reconcile_recovered_routing_unlocked",
        session_persistence_mixin_reconcile_recovered_routing_unlocked
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._reconcile_durable_rows_unlocked",
        session_persistence_mixin_reconcile_durable_rows_unlocked
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._merge_recovered_routing_locked",
        session_persistence_mixin_merge_recovered_routing_locked
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._routing_scope",
        session_persistence_mixin_routing_scope
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._chat_labels_meta_key",
        session_persistence_mixin_chat_labels_meta_key
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin.chat_labels",
        session_persistence_mixin_chat_labels
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._load_routing_rows_into",
        session_persistence_mixin_load_routing_rows_into
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._keep_unparsed_route",
        session_persistence_mixin_keep_unparsed_route
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._promote_held_routes_locked",
        session_persistence_mixin_promote_held_routes_locked
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._ensure_loaded_locked",
        session_persistence_mixin_ensure_loaded_locked
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._heal_missing_origins",
        session_persistence_mixin_heal_missing_origins
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._import_legacy_sessions_json_into",
        session_persistence_mixin_import_legacy_sessions_json_into
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._prune_stale_entries_dict",
        session_persistence_mixin_prune_stale_entries_dict
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._stale_entry_verdict",
        session_persistence_mixin_stale_entry_verdict
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._reconcile_recovered_routing_locked",
        session_persistence_mixin_reconcile_recovered_routing_locked
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._persist_routing_data",
        session_persistence_mixin_persist_routing_data
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._save_sessions_json",
        session_persistence_mixin_save_sessions_json
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._save_entries",
        session_persistence_mixin_save_entries
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._save_entry",
        session_persistence_mixin_save_entry
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin.publish_external_route",
        session_persistence_mixin_publish_external_route
    ),
    code!(
        "gateway.session_persistence:SessionPersistenceMixin._persist_entry_candidate",
        session_persistence_mixin_persist_entry_candidate
    ),
];
