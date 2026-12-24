//! `agent.onboarding_record` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.onboarding_record:on_ended`
fn on_ended(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let listener = locals.take("listener");
        world
            .call(
                &world
                    .look_up("agent.onboarding_record:_ended_listeners")
                    .await?,
                "append",
                Args::new([listener.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `agent.onboarding_record:_reader`
fn reader(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let persistence = locals.take("persistence");
        let writer_interface = world
            .look_up("agent.agent_init_session:writer_interface")
            .await?;
        let persistence_2 = world.look_up("persistence_assembly:Persistence").await?;
        Ok({
            let first_1 = world
                .call(
                    &writer_interface,
                    "__call__",
                    Args::new([persistence.clone(), db.clone()]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                if world.is_instance(&db, &persistence_2).await? {
                    db.clone()
                } else {
                    Val::None
                }
            }
        })
    })
}

/// `agent.onboarding_record:load`
fn load(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let session_id = locals.take("session_id");
        let persistence = locals.take("persistence");
        if db.is_none() || !world.is_true(&session_id).await? {
            return Ok(Val::None);
        }
        let store = call(
            world,
            "agent.onboarding_record:_reader",
            Args::new([db.clone(), persistence.clone()]),
        )
        .await?;
        let record = if !store.is_none() {
            world
                .call(
                    &world.get(&store, "sessions").await?,
                    "get_model_config_value",
                    Args::new([
                        session_id.clone(),
                        world.look_up("agent.onboarding_record:KEY").await?,
                    ]),
                )
                .await?
        } else {
            world
                .call(
                    &db,
                    "get_session_model_config_value",
                    Args::new([
                        session_id.clone(),
                        world.look_up("agent.onboarding_record:KEY").await?,
                    ]),
                )
                .await?
        };
        Ok(
            if world
                .is_instance(&record, &world.name("builtins:dict")?)
                .await?
            {
                record.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `agent.onboarding_record:_announce`
fn announce(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let run_id = locals.take("run_id");
        let session_id = locals.take("session_id");
        let outcome = locals.take("outcome");
        let ended = {
            let new_1 = NewDict::default();
            new_1.put(text("run_id"), {
                let first_2 = run_id.clone();
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("")
                }
            });
            new_1.put(text("stored_session_id"), session_id.clone());
            new_1.put(text("outcome"), outcome.clone());
            new_1.done()
        };
        let mut each_3 = Each::of(
            world,
            &world
                .look_up("agent.onboarding_record:_ended_listeners")
                .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let listener = thing_4;
            world
                .call(&listener, "__call__", Args::new([ended.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.onboarding_record:_transition`
fn transition(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let session_id = locals.take("session_id");
        let event = locals.shared("event");
        let persistence = locals.take("persistence");
        let holder = Shared::of(NewDict::default().done());
        let update = world.closure(
            "agent.onboarding_record:_transition.<locals>.update",
            &[],
            transition_update,
            vec![Param {
                name: "current",
                kind: "",
                default: None,
            }],
            &[("event", &event), ("holder", &holder)],
        );
        let writer_interface = world
            .look_up("agent.agent_init_session:writer_interface")
            .await?;
        let store = world
            .call(
                &writer_interface,
                "__call__",
                Args::new([persistence.clone(), db.clone()]),
            )
            .await?;
        if store.is_none() {
            world
                .call(
                    &db,
                    "update_conversation_model_config_value",
                    Args::new([
                        session_id.clone(),
                        world.look_up("agent.onboarding_record:KEY").await?,
                        update.clone(),
                    ]),
                )
                .await?;
        } else {
            let advanced = world
                .call(
                    &world.get(&store, "sessions").await?,
                    "advance_onboarding_run",
                    Args::new([session_id.clone(), event.get()])
                        .with("now", call(world, "time:time", Args::default()).await?),
                )
                .await?;
            if !world.get(&advanced, "step").await?.is_none() {
                world
                    .call(
                        &holder.get(),
                        "update",
                        Args::default()
                            .with("was_active", world.get(&advanced, "was_active").await?)
                            .with("step", world.get(&advanced, "step").await?),
                    )
                    .await?;
            }
        }
        let step = world
            .call(&holder.get(), "get", Args::new([text("step")]))
            .await?;
        if !step.is_none()
            && world
                .is_true(&item(world, &holder.get(), &text("was_active")).await?)
                .await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "agent.onboarding_record:is_active",
                        Args::new([world.get(&step, "record").await?]),
                    )
                    .await?,
                )
                .await?)
        {
            call(
                world,
                "agent.onboarding_record:_announce",
                Args::new([
                    world
                        .call(
                            &world.get(&step, "record").await?,
                            "get",
                            Args::new([text("run_id")]),
                        )
                        .await?,
                    session_id.clone(),
                    item(world, &world.get(&step, "record").await?, &text("ended_by")).await?,
                ]),
            )
            .await?;
        }
        if !step.is_none()
            && !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&step, "record").await?,
                            "get",
                            Args::new([text("sessionless")]),
                        )
                        .await?,
                )
                .await?)
            && !(world
                .is_true(
                    &call(
                        world,
                        "agent.onboarding_record:is_active",
                        Args::new([world.get(&step, "record").await?]),
                    )
                    .await?,
                )
                .await?)
            && (call(
                world,
                "agent.onboarding_record:active_session_id",
                Args::new([db.clone()]).with("persistence", persistence.clone()),
            )
            .await?
            .is_none())
        {
            call(
                world,
                "agent.onboarding_record:_close_install_flag",
                Args::default(),
            )
            .await?;
        }
        Ok(step.clone())
    })
}

/// `agent.onboarding_record:_transition.<locals>.update`
fn transition_update(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current = locals.take("current");
        let event = locals.shared("event");
        let holder = locals.shared("holder");
        world.call(&holder.get(), "clear", Args::default()).await?;
        if !(world
            .is_instance(&current, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(current.clone());
        }
        let new_1 = call(
            world,
            "agent.onboarding_record:is_active",
            Args::new([current.clone()]),
        )
        .await?;
        put_item(world, &holder.get(), &text("was_active"), new_1).await?;
        let new_2 = call(
            world,
            "agent.onboarding_record:apply",
            Args::new([
                current.clone(),
                event.get(),
                world
                    .call(
                        &world.look_up("agent.onboarding_record:Facts").await?,
                        "from_stored",
                        Args::new([item(world, &current, &text("facts")).await?]),
                    )
                    .await?,
            ])
            .with("now", call(world, "time:time", Args::default()).await?),
        )
        .await?;
        put_item(world, &holder.get(), &text("step"), new_2).await?;
        world
            .get(&item(world, &holder.get(), &text("step")).await?, "record")
            .await
    })
}

/// `agent.onboarding_record:_close_install_flag`
fn close_install_flag(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_mod = world.look_up("hermes_cli.config").await?;
        let set_run = world.look_up("hermes_cli.onboarding_run:set_run").await?;
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        let profile_build_flag = world.look_up("agent.onboarding:PROFILE_BUILD_FLAG").await?;
        let mut section = world
            .call(
                &world
                    .call(
                        &config_mod,
                        "read_user_config_raw",
                        Args::new([op(
                            world,
                            Op::Div,
                            &world
                                .call(&get_default_hermes_root, "__call__", Args::default())
                                .await?,
                            &text("config.yaml"),
                        )
                        .await?]),
                    )
                    .await?,
                "get",
                Args::new([text("onboarding")]),
            )
            .await?;
        section = if world
            .is_instance(&section, &world.name("builtins:dict")?)
            .await?
        {
            section.clone()
        } else {
            NewDict::default().done()
        };
        let seen = if world
            .is_instance(
                &world
                    .call(&section, "get", Args::new([text("seen")]))
                    .await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            world
                .call(&section, "get", Args::new([text("seen")]))
                .await?
        } else {
            NewDict::default().done()
        };
        if (!matches!(
            world
                .call(&section, "get", Args::new([text("run")]))
                .await?,
            Val::Bool(false)
        )) || !(world
            .is_true(
                &world
                    .call(&seen, "get", Args::new([profile_build_flag.clone()]))
                    .await?,
            )
            .await?)
        {
            world
                .call(
                    &set_run,
                    "__call__",
                    Args::new([Val::Bool(false)]).with("mark_profile_offered", Val::Bool(true)),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.onboarding_record:start`
fn start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let session_id = locals.take("session_id");
        let facts = locals.take("facts");
        let persistence = locals.take("persistence");
        let set_run = world.look_up("hermes_cli.onboarding_run:set_run").await?;
        let writer_interface = world
            .look_up("agent.agent_init_session:writer_interface")
            .await?;
        let record = call(
            world,
            "agent.onboarding_record:new_record",
            Args::new([facts.clone()])
                .with("now", call(world, "time:time", Args::default()).await?)
                .with(
                    "run_id",
                    world
                        .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                        .await?,
                ),
        )
        .await?;
        let store = world
            .call(
                &writer_interface,
                "__call__",
                Args::new([persistence.clone(), db.clone()]),
            )
            .await?;
        let patch = if !store.is_none() {
            world.get(&store, "sessions.patch_model_config").await?
        } else {
            world.get(&db, "patch_session_model_config").await?
        };
        world
            .call(
                &patch,
                "__call__",
                Args::new([session_id.clone(), {
                    let new_1 = NewDict::default();
                    new_1.put(
                        world.look_up("agent.onboarding_record:KEY").await?,
                        record.clone(),
                    );
                    new_1.done()
                }]),
            )
            .await?;
        world
            .call(&set_run, "__call__", Args::new([Val::Bool(true)]))
            .await?;
        Ok(record.clone())
    })
}

/// `agent.onboarding_record:advance`
fn advance(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let session_id = locals.take("session_id");
        let event = locals.take("event");
        let persistence = locals.take("persistence");
        let step = if !db.is_none() && world.is_true(&session_id).await? {
            call(
                world,
                "agent.onboarding_record:_transition",
                Args::new([db.clone(), session_id.clone(), event.clone()])
                    .with("persistence", persistence.clone()),
            )
            .await?
        } else {
            Val::None
        };
        if step.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:LookupError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("session ");
                        shown_1 += &shown(world, &session_id, ' ', "").await?;
                        shown_1.push_str(" has no onboarding run");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(step.clone())
    })
}

/// `agent.onboarding_record:run_tips`
fn run_tips(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let persistence = locals.take("persistence");
        let store = call(
            world,
            "agent.onboarding_record:_reader",
            Args::new([db.clone(), persistence.clone()]),
        )
        .await?;
        let mut ids = Val::None;
        let mut resolve = Val::None;
        if !store.is_none() {
            let [part_1, part_2] = unpack(
                world,
                &Val::tuple([
                    world
                        .call(
                            &world.get(&store, "sessions").await?,
                            "session_ids_with_model_config_key",
                            Args::new([world.look_up("agent.onboarding_record:KEY").await?]),
                        )
                        .await?,
                    world.get(&store, "lineage.resolve_resume_target").await?,
                ]),
            )
            .await?;
            ids = part_1;
            resolve = part_2;
        } else {
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    world
                        .call(
                            &db,
                            "session_ids_with_model_config_key",
                            Args::new([world.look_up("agent.onboarding_record:KEY").await?]),
                        )
                        .await?,
                    world.get(&db, "resolve_resume_session_id").await?,
                ]),
            )
            .await?;
            ids = part_3;
            resolve = part_4;
        }
        call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([list({
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(world, &ids).await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let sid = thing_7;
                            all_5.push({
                                let first_8 = world
                                    .call(&resolve, "__call__", Args::new([sid.clone()]))
                                    .await?;
                                if world.is_true(&first_8).await? {
                                    first_8
                                } else {
                                    sid.clone()
                                }
                            });
                        }
                        all_5
                    })]),
                )
                .await?]),
        )
        .await
    })
}

/// `agent.onboarding_record:open_session_ids`
fn open_session_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let persistence = locals.take("persistence");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "agent.onboarding_record:run_tips",
                    Args::new([db.clone()]).with("persistence", persistence.clone()),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let tip = thing_3;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "agent.onboarding_record:is_active",
                            Args::new([call(
                                world,
                                "agent.onboarding_record:load",
                                Args::new([db.clone(), tip.clone()])
                                    .with("persistence", persistence.clone()),
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_1.push(tip.clone());
            }
            all_1
        }))
    })
}

/// `agent.onboarding_record:active_session_id`
fn active_session_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let persistence = locals.take("persistence");
        call(
            world,
            "builtins:next",
            Args::new([
                call(
                    world,
                    "builtins:iter",
                    Args::new([call(
                        world,
                        "agent.onboarding_record:open_session_ids",
                        Args::new([db.clone()]).with("persistence", persistence.clone()),
                    )
                    .await?]),
                )
                .await?,
                Val::None,
            ]),
        )
        .await
    })
}

/// `agent.onboarding_record:delete_chat`
fn delete_chat(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let session_id = locals.take("session_id");
        let delete = locals.take("delete");
        let persistence = locals.take("persistence");
        let set_run = world.look_up("hermes_cli.onboarding_run:set_run").await?;
        let writer_interface = world
            .look_up("agent.agent_init_session:writer_interface")
            .await?;
        let store = world
            .call(
                &writer_interface,
                "__call__",
                Args::new([persistence.clone(), db.clone()]),
            )
            .await?;
        let record = call(
            world,
            "agent.onboarding_record:load",
            Args::new([db.clone(), session_id.clone()]).with("persistence", persistence.clone()),
        )
        .await?;
        let resolve = if !store.is_none() {
            world.get(&store, "lineage.resolve_resume_target").await?
        } else {
            world.get(&db, "resolve_resume_session_id").await?
        };
        let live = {
            let first_2 = call(
                world,
                "agent.onboarding_record:is_active",
                Args::new([record.clone()]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                Val::Bool(
                    equal(
                        world,
                        &{
                            let first_1 = world
                                .call(&resolve, "__call__", Args::new([session_id.clone()]))
                                .await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                session_id.clone()
                            }
                        },
                        &session_id,
                    )
                    .await?,
                )
            } else {
                first_2
            }
        };
        let last = {
            let first_7 = live.clone();
            if world.is_true(&first_7).await? {
                Val::Bool({
                    let mut found_3 = true;
                    let mut each_5 = Each::of(
                        world,
                        &call(
                            world,
                            "agent.onboarding_record:open_session_ids",
                            Args::new([db.clone()]).with("persistence", persistence.clone()),
                        )
                        .await?,
                    )
                    .await?;
                    'search_4: while let Some(thing_6) = each_5.next(world).await? {
                        let sid_2 = thing_6;
                        if !(equal(world, &sid_2, &session_id).await?) {
                            found_3 = false;
                            break 'search_4;
                        }
                    }
                    found_3
                })
            } else {
                first_7
            }
        };
        if world.is_true(&last).await? {
            call(
                world,
                "agent.onboarding_record:_close_install_flag",
                Args::default(),
            )
            .await?;
        }
        let mut deleted = Val::Bool(false);
        let done_8 = block(async {
            deleted = world.call(&delete, "__call__", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_9 = block(async {
            if world.is_true(&last).await? && !world.is_true(&deleted).await? {
                world
                    .call(&set_run, "__call__", Args::new([Val::Bool(true)]))
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_9 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_8? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&deleted).await? {
            return Ok(Val::Bool(false));
        }
        if world.is_true(&live).await? {
            let mut scan = Val::None;
            let mut patch = Val::None;
            if !store.is_none() {
                let [part_10, part_11] = unpack(
                    world,
                    &Val::tuple([
                        world
                            .get(&store, "sessions.session_ids_with_model_config_key")
                            .await?,
                        world.get(&store, "sessions.patch_model_config").await?,
                    ]),
                )
                .await?;
                scan = part_10;
                patch = part_11;
            } else {
                let [part_12, part_13] = unpack(
                    world,
                    &Val::tuple([
                        world.get(&db, "session_ids_with_model_config_key").await?,
                        world.get(&db, "patch_session_model_config").await?,
                    ]),
                )
                .await?;
                scan = part_12;
                patch = part_13;
            }
            let run_id = if world
                .is_instance(&record, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&record, "get", Args::new([text("run_id")]))
                    .await?
            } else {
                Val::None
            };
            let mut older = Val::None;
            let mut each_14 = Each::of(
                world,
                &if world.is_true(&run_id).await? {
                    world
                        .call(
                            &scan,
                            "__call__",
                            Args::new([world.look_up("agent.onboarding_record:KEY").await?]),
                        )
                        .await?
                } else {
                    Val::tuple([])
                },
            )
            .await?;
            while let Some(thing_15) = each_14.next(world).await? {
                let sid = thing_15;
                if equal(
                    world,
                    &world
                        .call(
                            &{
                                let first_17 = {
                                    older = call(
                                        world,
                                        "agent.onboarding_record:load",
                                        Args::new([db.clone(), sid.clone()])
                                            .with("persistence", persistence.clone()),
                                    )
                                    .await?;
                                    older.clone()
                                };
                                if world.is_true(&first_17).await? {
                                    first_17
                                } else {
                                    NewDict::default().done()
                                }
                            },
                            "get",
                            Args::new([text("run_id")]),
                        )
                        .await?,
                    &run_id,
                )
                .await?
                {
                    world
                        .call(
                            &patch,
                            "__call__",
                            Args::new([sid.clone(), {
                                let new_16 = NewDict::default();
                                new_16.put(
                                    world.look_up("agent.onboarding_record:KEY").await?,
                                    call(
                                        world,
                                        "agent.onboarding_record:_end_deleted",
                                        Args::new([older.clone()]),
                                    )
                                    .await?,
                                );
                                new_16.done()
                            }]),
                        )
                        .await?;
                }
            }
            call(
                world,
                "agent.onboarding_record:_announce",
                Args::new([
                    world
                        .call(&record, "get", Args::new([text("run_id")]))
                        .await?,
                    session_id.clone(),
                    text("deleted"),
                ]),
            )
            .await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `agent.onboarding_record:_end_deleted`
fn end_deleted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current = locals.take("current");
        if !(world
            .is_true(
                &call(
                    world,
                    "agent.onboarding_record:is_active",
                    Args::new([current.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(current.clone());
        }
        world
            .get(
                &call(
                    world,
                    "agent.onboarding_record:apply",
                    Args::new([
                        current.clone(),
                        call(
                            world,
                            "agent.onboarding_record:End",
                            Args::new([text("deleted")]),
                        )
                        .await?,
                        world
                            .call(
                                &world.look_up("agent.onboarding_record:Facts").await?,
                                "from_stored",
                                Args::new([item(world, &current, &text("facts")).await?]),
                            )
                            .await?,
                    ])
                    .with("now", call(world, "time:time", Args::default()).await?),
                )
                .await?,
                "record",
            )
            .await
    })
}

/// `agent.onboarding_record:observe_tool_result`
fn observe_tool_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let name = locals.take("name");
        let args_ = locals.take("args");
        let result = locals.take("result");
        if !(world
            .is_true(
                &call(
                    world,
                    "agent.onboarding_record:applies_to",
                    Args::new([name.clone()]),
                )
                .await?,
            )
            .await?)
            || (!contains(
                world,
                &{
                    let first_1 = call(
                        world,
                        "builtins:getattr",
                        Args::new([agent.clone(), text("valid_tool_names"), Val::None]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::tuple([])
                    }
                },
                &text("setup_beat"),
            )
            .await?)
        {
            return Ok(result.clone());
        }
        let agent_interface = world
            .look_up("agent.agent_init_session:agent_interface")
            .await?;
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "builtins:getattr",
                    Args::new([agent.clone(), text("_session_db"), Val::None]),
                )
                .await?,
                {
                    let first_2 = call(
                        world,
                        "builtins:getattr",
                        Args::new([agent.clone(), text("session_id"), text("")]),
                    )
                    .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("")
                    }
                },
            ]),
        )
        .await?;
        let db = part_3;
        let session_id = part_4;
        let persistence = world
            .call(&agent_interface, "__call__", Args::new([agent.clone()]))
            .await?;
        let mut done_5 = block(async {
            let parsed = if world
                .is_instance(&result, &world.name("builtins:str")?)
                .await?
            {
                call(world, "json:loads", Args::new([result.clone()])).await?
            } else {
                result.clone()
            };
            if world
                .is_instance(&parsed, &world.name("builtins:dict")?)
                .await?
                && (!call(
                    world,
                    "agent.onboarding_record:load",
                    Args::new([db.clone(), session_id.clone()])
                        .with("persistence", persistence.clone()),
                )
                .await?
                .is_none())
            {
                let step = call(
                    world,
                    "agent.onboarding_record:advance",
                    Args::new([
                        db.clone(),
                        session_id.clone(),
                        call(
                            world,
                            "agent.onboarding_record:Applied",
                            Args::new([
                                name.clone(),
                                call(
                                    world,
                                    "builtins:dict",
                                    Args::new([{
                                        let first_6 = args_.clone();
                                        if world.is_true(&first_6).await? {
                                            first_6
                                        } else {
                                            NewDict::default().done()
                                        }
                                    }]),
                                )
                                .await?,
                                parsed.clone(),
                            ]),
                        )
                        .await?,
                    ])
                    .with("persistence", persistence.clone()),
                )
                .await?;
                let text_ = call(
                    world,
                    "agent.onboarding_record:reminder",
                    Args::new([
                        world.get(&step, "reminder").await?,
                        world.get(&step, "record").await?,
                        world
                            .call(
                                &world.look_up("agent.onboarding_record:Facts").await?,
                                "from_stored",
                                Args::new([item(
                                    world,
                                    &world.get(&step, "record").await?,
                                    &text("facts"),
                                )
                                .await?]),
                            )
                            .await?,
                    ]),
                )
                .await?;
                if world.is_true(&text_).await?
                    && world
                        .is_instance(&result, &world.name("builtins:str")?)
                        .await?
                {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "json:dumps",
                            Args::new([{
                                let new_7 = NewDict::default();
                                new_7.all(&parsed, world).await?;
                                new_7.put(text("reminder"), text_.clone());
                                new_7.done()
                            }])
                            .with("ensure_ascii", Val::Bool(false)),
                        )
                        .await?,
                    ));
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_5 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_5 = block(async {
                    world
                        .call(
                            &world.look_up("agent.onboarding_record:logger").await?,
                            "warning",
                            Args::new([
                                text("onboarding: %s result did not update the run record"),
                                name.clone(),
                            ])
                            .with("exc_info", error_8.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(result.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.onboarding_record:on_ended", on_ended),
    code!("agent.onboarding_record:_reader", reader),
    code!("agent.onboarding_record:load", load),
    code!("agent.onboarding_record:_announce", announce),
    code!("agent.onboarding_record:_transition", transition),
    code!(
        "agent.onboarding_record:_close_install_flag",
        close_install_flag
    ),
    code!("agent.onboarding_record:start", start),
    code!("agent.onboarding_record:advance", advance),
    code!("agent.onboarding_record:run_tips", run_tips),
    code!("agent.onboarding_record:open_session_ids", open_session_ids),
    code!(
        "agent.onboarding_record:active_session_id",
        active_session_id
    ),
    code!("agent.onboarding_record:delete_chat", delete_chat),
    code!("agent.onboarding_record:_end_deleted", end_deleted),
    code!(
        "agent.onboarding_record:observe_tool_result",
        observe_tool_result
    ),
];
