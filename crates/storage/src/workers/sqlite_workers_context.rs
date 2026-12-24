//! `persistence.sqlite.workers._context` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.workers._context:worker_context`
fn worker_context(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        if world.is_true(&payload).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._context:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT s.*, COALESCE(sp.prompt, s.system_prompt) AS _system_prompt_resolved, COALESCE(tp.prompt, s.tool_names) AS _tool_names_resolved FROM sessions s LEFT JOIN system_prompts sp ON sp.hash=s.system_prompt_hash LEFT JOIN system_prompts tp ON tp.hash=s.tool_names WHERE s.id=?"), Val::tuple([session_id.clone()])])).await?, "fetchone", Args::default()).await?;
        let session_row_dict = world
            .look_up("persistence.sqlite.conversation._store.core:_session_row_dict")
            .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("session"),
                world
                    .call(&session_row_dict, "__call__", Args::new([row.clone()]))
                    .await?,
            );
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._context:worker_prompt`
fn worker_prompt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        if (!equal(
            world,
            &call(world, "builtins:set", Args::new([payload.clone()])).await?,
            &set(world, vec![text("system_prompt")]).await?,
        )
        .await?)
            || !((item(world, &payload, &text("system_prompt"))
                .await?
                .is_none())
                || world
                    .is_instance(
                        &item(world, &payload, &text("system_prompt")).await?,
                        &world.name("builtins:str")?,
                    )
                    .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._context:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET system_prompt_hash=?, system_prompt=NULL WHERE id=?"),
                    Val::tuple([
                        world
                            .call(
                                &holder,
                                "_store_system_prompt",
                                Args::new([
                                    conn.clone(),
                                    item(world, &payload, &text("system_prompt")).await?,
                                ]),
                            )
                            .await?,
                        session_id.clone(),
                    ]),
                ]),
            )
            .await?;
        let delete_unreferenced_system_prompts = world
            .look_up(
                "persistence.sqlite.conversation._store.core:_delete_unreferenced_system_prompts",
            )
            .await?;
        world
            .call(
                &delete_unreferenced_system_prompts,
                "__call__",
                Args::new([conn.clone()]),
            )
            .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("value"), Val::None);
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._context:worker_sidecars`
fn worker_sidecars(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        if (!equal(
            world,
            &call(world, "builtins:set", Args::new([payload.clone()])).await?,
            &set(world, vec![text("patch")]).await?,
        )
        .await?)
            || !(world
                .is_instance(
                    &item(world, &payload, &text("patch")).await?,
                    &world.name("builtins:dict")?,
                )
                .await?)
            || world
                .is_true(
                    &op(
                        world,
                        Op::Sub,
                        &call(
                            world,
                            "builtins:set",
                            Args::new([item(world, &payload, &text("patch")).await?]),
                        )
                        .await?,
                        &world
                            .look_up("persistence.sqlite.workers._context:SIDECAR_KEYS")
                            .await?,
                    )
                    .await?,
                )
                .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._context:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let merge_model_config_json = world
            .look_up("persistence.sqlite.conversation._store.sessions:_merge_model_config_json")
            .await?;
        let merged = world
            .call(
                &merge_model_config_json,
                "__call__",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    item(world, &payload, &text("patch")).await?,
                ])
                .with("on_missing", text("raise")),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET model_config=? WHERE id=?"),
                    Val::tuple([merged.clone(), session_id.clone()]),
                ]),
            )
            .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("value"), Val::None);
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._context:worker_tool_names`
fn worker_tool_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        if !equal(
            world,
            &call(world, "builtins:set", Args::new([payload.clone()])).await?,
            &set(world, vec![text("tool_names")]).await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._context:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let pin = item(world, &payload, &text("tool_names")).await?;
        if !pin.is_none() {
            if !(world
                .is_instance(
                    &pin,
                    &Val::tuple([world.name("builtins:list")?, world.name("builtins:dict")?]),
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._context:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
            if world
                .is_instance(&pin, &world.name("builtins:list")?)
                .await?
                && !({
                    let mut found_1 = true;
                    let mut each_3 = Each::of(world, &pin).await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let n = thing_4;
                        if !(world.is_instance(&n, &world.name("builtins:str")?).await?
                            && ('compare: {
                                let side_7 = Val::Int(0);
                                let side_5 =
                                    call(world, "builtins:len", Args::new([n.clone()])).await?;
                                if !(ordered(world, &side_7, &side_5, std::cmp::Ordering::is_lt)
                                    .await?)
                                {
                                    break 'compare false;
                                }
                                let side_6 = Val::Int(256);
                                if !(ordered(world, &side_5, &side_6, std::cmp::Ordering::is_le)
                                    .await?)
                                {
                                    break 'compare false;
                                }
                                true
                            }))
                        {
                            found_1 = false;
                            break 'search_2;
                        }
                    }
                    found_1
                })
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._context:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
            let backend = if world
                .is_instance(&pin, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(
                        &pin,
                        "get",
                        Args::new([text("delegation_backend"), text("")]),
                    )
                    .await?
            } else {
                text("")
            };
            if world
                .is_instance(&pin, &world.name("builtins:dict")?)
                .await?
                && (!('compare: {
                    let side_10 = set(world, vec![text("version"), text("tools")]).await?;
                    let side_8 = call(world, "builtins:set", Args::new([pin.clone()])).await?;
                    if !(ordered(world, &side_10, &side_8, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    let side_9 = set(
                        world,
                        vec![text("version"), text("tools"), text("delegation_backend")],
                    )
                    .await?;
                    if !(ordered(world, &side_8, &side_9, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    true
                }) || !(world
                    .is_instance(
                        &item(world, &pin, &text("version")).await?,
                        &world.name("builtins:str")?,
                    )
                    .await?)
                    || !(world
                        .is_instance(
                            &item(world, &pin, &text("tools")).await?,
                            &world.name("builtins:list")?,
                        )
                        .await?)
                    || !(world
                        .is_instance(&backend, &world.name("builtins:str")?)
                        .await?)
                    || (ordered(
                        world,
                        &call(world, "builtins:len", Args::new([backend.clone()])).await?,
                        &Val::Int(64),
                        std::cmp::Ordering::is_gt,
                    )
                    .await?))
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._context:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let encoded = if pin.is_none() {
            Val::None
        } else {
            call(world, "json:dumps", Args::new([pin.clone()])).await?
        };
        if !encoded.is_none()
            && (ordered(
                world,
                &call(world, "builtins:len", Args::new([encoded.clone()])).await?,
                &op(
                    world,
                    Op::Mul,
                    &op(world, Op::Mul, &Val::Int(4), &Val::Int(1024)).await?,
                    &Val::Int(1024),
                )
                .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._context:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET tool_names=? WHERE id=?"),
                    Val::tuple([
                        world
                            .call(
                                &holder,
                                "_store_system_prompt",
                                Args::new([conn.clone(), encoded.clone()]),
                            )
                            .await?,
                        session_id.clone(),
                    ]),
                ]),
            )
            .await?;
        let delete_unreferenced_system_prompts = world
            .look_up(
                "persistence.sqlite.conversation._store.core:_delete_unreferenced_system_prompts",
            )
            .await?;
        world
            .call(
                &delete_unreferenced_system_prompts,
                "__call__",
                Args::new([conn.clone()]),
            )
            .await?;
        Ok({
            let new_11 = NewDict::default();
            new_11.put(text("value"), Val::None);
            new_11.done()
        })
    })
}

/// `persistence.sqlite.workers._context:worker_tail_role`
fn worker_tail_role(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        if world.is_true(&payload).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._context:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT role FROM messages WHERE session_id=? AND active=1 AND role NOT IN ('session_meta','system') ORDER BY id DESC LIMIT 1"), Val::tuple([session_id.clone()])])).await?, "fetchone", Args::default()).await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("value"),
                if world.is_true(&row).await? {
                    item(world, &row, &Val::Int(0)).await?
                } else {
                    Val::None
                },
            );
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._context:worker_row_role`
fn worker_row_role(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        if (!equal(
            world,
            &call(world, "builtins:set", Args::new([payload.clone()])).await?,
            &set(world, vec![text("row_id")]).await?,
        )
        .await?)
            || (!is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([item(world, &payload, &text("row_id")).await?]),
                )
                .await?,
                &world.name("builtins:int")?,
            ))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._context:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT role FROM messages WHERE id=? AND session_id=? AND active=1"), Val::tuple([item(world, &payload, &text("row_id")).await?, session_id.clone()])])).await?, "fetchone", Args::default()).await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("value"),
                if world.is_true(&row).await? {
                    item(world, &row, &Val::Int(0)).await?
                } else {
                    Val::None
                },
            );
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._context:stamp_cache_generation`
fn stamp_cache_generation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let clock = locals.take("clock");
        let archived_rows_sql = world
            .look_up("persistence.sqlite.conversation._store.usage:_ARCHIVED_ROWS_SQL")
            .await?;
        let mut event = Val::None;
        let mut done_1 = block(async {
            event = call(world, "json:loads", Args::new([clock.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(clock.clone()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_instance(&event, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(clock.clone());
        }
        put_item(
            world,
            &event,
            &text("generation"),
            call(
                world,
                "builtins:int",
                Args::new([item(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([
                                        archived_rows_sql.clone(),
                                        Val::tuple([session_id.clone()]),
                                    ]),
                                )
                                .await?,
                            "fetchone",
                            Args::default(),
                        )
                        .await?,
                    &Val::Int(0),
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        call(
            world,
            "json:dumps",
            Args::new([event.clone()]).with("separators", Val::tuple([text(","), text(":")])),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.workers._context:worker_context",
        worker_context
    ),
    code!(
        "persistence.sqlite.workers._context:worker_prompt",
        worker_prompt
    ),
    code!(
        "persistence.sqlite.workers._context:worker_sidecars",
        worker_sidecars
    ),
    code!(
        "persistence.sqlite.workers._context:worker_tool_names",
        worker_tool_names
    ),
    code!(
        "persistence.sqlite.workers._context:worker_tail_role",
        worker_tail_role
    ),
    code!(
        "persistence.sqlite.workers._context:worker_row_role",
        worker_row_role
    ),
    code!(
        "persistence.sqlite.workers._context:stamp_cache_generation",
        stamp_cache_generation
    ),
];
