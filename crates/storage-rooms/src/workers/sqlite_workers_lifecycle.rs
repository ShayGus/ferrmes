//! `persistence.sqlite.workers._lifecycle` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.workers._lifecycle:escape_like`
fn escape_like(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        world
            .call(
                &world
                    .call(
                        &world
                            .call(&text_, "replace", Args::new([text("\\"), text("\\\\")]))
                            .await?,
                        "replace",
                        Args::new([text("%"), text("\\%")]),
                    )
                    .await?,
                "replace",
                Args::new([text("_"), text("\\_")]),
            )
            .await
    })
}

/// `persistence.sqlite.workers._lifecycle:worker_create`
fn worker_create(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        if world
            .is_true(
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([payload.clone()])).await?,
                    &world
                        .look_up("persistence.sqlite.workers._lifecycle:_CREATE_FIELDS")
                        .await?,
                )
                .await?,
            )
            .await?
            || (!contains(world, &payload, &text("source")).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._lifecycle:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM sessions WHERE id=?"),
                            Val::tuple([session_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none()
            || (!equal(
                world,
                &item(world, &payload, &text("source")).await?,
                &item(world, &row, &text("source")).await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._lifecycle:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        let mut key = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("persistence.sqlite.workers._lifecycle:_IDENTITY_FIELDS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            key = thing_2;
            let value = world
                .call(&payload, "get", Args::new([key.clone()]))
                .await?;
            if !value.is_none() && (!equal(world, &value, &item(world, &row, &key).await?).await?) {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._lifecycle:AuthorityRefusal",
                        Args::new([text("permission_denied")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let mut each_3 = Each::of(
            world,
            &op(
                world,
                Op::Sub,
                &world
                    .look_up("persistence.sqlite.workers._lifecycle:_CREATE_FIELDS")
                    .await?,
                &set(world, vec![text("model_config")]).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            key = thing_4;
            if (!world
                .call(&payload, "get", Args::new([key.clone()]))
                .await?
                .is_none())
                && !(world
                    .is_instance(
                        &item(world, &payload, &key).await?,
                        &world.name("builtins:str")?,
                    )
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._lifecycle:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let config = world
            .call(&payload, "get", Args::new([text("model_config")]))
            .await?;
        if !config.is_none()
            && (!(world
                .is_instance(&config, &world.name("builtins:dict")?)
                .await?)
                || world
                    .is_true(
                        &op(
                            world,
                            Op::Sub,
                            &call(world, "builtins:set", Args::new([config.clone()])).await?,
                            &world
                                .look_up(
                                    "persistence.sqlite.workers._lifecycle:_CONSTRUCTOR_CONFIG",
                                )
                                .await?,
                        )
                        .await?,
                    )
                    .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._lifecycle:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let insert_session_row_in_transaction = world.look_up("persistence.sqlite.conversation._store.worker_lifecycle:insert_session_row_in_transaction").await?;
        world
            .call(
                &insert_session_row_in_transaction,
                "__call__",
                Args::new([holder.clone(), conn.clone(), session_id.clone()])
                    .all_named(&payload, world)
                    .await?,
            )
            .await?;
        if world.is_true(&config).await? {
            world.call(&conn, "execute", Args::new([text("UPDATE sessions SET model_config=json_patch(model_config,?) WHERE id=? AND json_type(model_config,'$._delegate_from') IS NOT NULL"), Val::tuple([call(world, "json:dumps", Args::new([config.clone()])).await?, session_id.clone()])])).await?;
        }
        Ok({
            let new_5 = NewDict::default();
            new_5.put(text("value"), session_id.clone());
            new_5.done()
        })
    })
}

/// `persistence.sqlite.workers._lifecycle:worker_end`
fn worker_end(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        if (!equal(
            world,
            &call(world, "builtins:set", Args::new([payload.clone()])).await?,
            &set(world, vec![text("end_reason")]).await?,
        )
        .await?)
            || !(world
                .is_instance(
                    &item(world, &payload, &text("end_reason")).await?,
                    &world.name("builtins:str")?,
                )
                .await?)
            || !(world
                .is_true(&item(world, &payload, &text("end_reason")).await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._lifecycle:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let end_and_bump = world
            .look_up("persistence.sqlite.conversation._store.sessions:_end_and_bump")
            .await?;
        world.call(&end_and_bump, "__call__", Args::new([holder.clone(), conn.clone(), text("UPDATE sessions SET ended_at=?,end_reason=? WHERE id=? AND ended_at IS NULL"), Val::tuple([call(world, "time:time", Args::default()).await?, item(world, &payload, &text("end_reason")).await?, session_id.clone()]), session_id.clone(), item(world, &payload, &text("end_reason")).await?])).await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("value"), Val::None);
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._lifecycle:worker_lifecycle`
fn worker_lifecycle(mut locals: Locals) -> BoxFuture<'static, Result> {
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
                    "persistence.sqlite.workers._lifecycle:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT role,tool_calls IS NOT NULL AS has_tool_calls,finish_reason FROM messages WHERE session_id=? ORDER BY id DESC LIMIT 1"), Val::tuple([session_id.clone()])])).await?, "fetchone", Args::default()).await?;
        let classify_session_status = world
            .look_up("persistence.sqlite.conversation._store.sessions:classify_session_status")
            .await?;
        let value = if world.is_true(&row).await? {
            world
                .call(
                    &classify_session_status,
                    "__call__",
                    Args::default()
                        .with("role", item(world, &row, &text("role")).await?)
                        .with(
                            "has_tool_calls",
                            call(
                                world,
                                "builtins:bool",
                                Args::new([item(world, &row, &text("has_tool_calls")).await?]),
                            )
                            .await?,
                        )
                        .with(
                            "finish_reason",
                            item(world, &row, &text("finish_reason")).await?,
                        ),
                )
                .await?
        } else {
            text("empty")
        };
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("value"), value.clone());
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._lifecycle:worker_title`
fn worker_title(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        if (!equal(
            world,
            &call(world, "builtins:set", Args::new([payload.clone()])).await?,
            &set(world, vec![text("title"), text("source")]).await?,
        )
        .await?)
            || (!contains(
                world,
                &Val::tuple([text("user"), text("derived"), text("llm")]),
                &item(world, &payload, &text("source")).await?,
            )
            .await?)
            || !((item(world, &payload, &text("title")).await?.is_none())
                || world
                    .is_instance(
                        &item(world, &payload, &text("title")).await?,
                        &world.name("builtins:str")?,
                    )
                    .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._lifecycle:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let set_session_title_in_transaction = world
            .look_up(
                "persistence.sqlite.conversation._store.titles:_set_session_title_in_transaction",
            )
            .await?;
        let mut value = Val::None;
        let mut done_1 = block(async {
            value = call(
                world,
                "builtins:bool",
                Args::new([world
                    .call(
                        &set_session_title_in_transaction,
                        "__call__",
                        Args::new([
                            holder.clone(),
                            conn.clone(),
                            session_id.clone(),
                            item(world, &payload, &text("title")).await?,
                        ])
                        .with("source", item(world, &payload, &text("source")).await?),
                    )
                    .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return({
                        let new_3 = NewDict::default();
                        new_3.put(text("value"), Val::Bool(false));
                        new_3.put(text("error"), text("Title unavailable or invalid"));
                        new_3.put(
                            text("title_candidate"),
                            item(world, &payload, &text("title")).await?,
                        );
                        new_3.done()
                    }));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok({
            let new_4 = NewDict::default();
            new_4.put(text("value"), value.clone());
            new_4.done()
        })
    })
}

/// `persistence.sqlite.workers._lifecycle:worker_title_source`
fn worker_title_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        if (!equal(
            world,
            &call(world, "builtins:set", Args::new([payload.clone()])).await?,
            &set(world, vec![text("source")]).await?,
        )
        .await?)
            || (!contains(
                world,
                &Val::tuple([text("user"), text("derived"), text("llm")]),
                &item(world, &payload, &text("source")).await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._lifecycle:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("value"), Val::Bool(ordered(world, &world.get(&world.call(&conn, "execute", Args::new([text("UPDATE sessions SET title_source=? WHERE id=? AND title IS NOT NULL"), Val::tuple([item(world, &payload, &text("source")).await?, session_id.clone()])])).await?, "rowcount").await?, &Val::Int(0), std::cmp::Ordering::is_gt).await?));
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._lifecycle:worker_next_title`
fn worker_next_title(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        let numbered_title_re = world
            .look_up("persistence.sqlite._schema:_NUMBERED_TITLE_RE")
            .await?;
        if (!equal(
            world,
            &call(world, "builtins:set", Args::new([payload.clone()])).await?,
            &set(world, vec![text("base_title")]).await?,
        )
        .await?)
            || !(world
                .is_instance(
                    &item(world, &payload, &text("base_title")).await?,
                    &world.name("builtins:str")?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._lifecycle:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let title = item(
            world,
            &world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT title FROM sessions WHERE id=?"),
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
        .await?;
        let candidate = item(world, &payload, &text("base_title")).await?;
        let attempted = world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM worker_receipts r JOIN worker_executions w ON w.execution_id=r.execution_id WHERE w.session_id=? AND w.status='running' AND json_extract(r.result_json,'$.title_candidate')=? LIMIT 1"), Val::tuple([session_id.clone(), candidate.clone()])])).await?, "fetchone", Args::default()).await?;
        if (!equal(world, &candidate, &title).await?) && attempted.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._lifecycle:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        let match_ = world
            .call(&numbered_title_re, "match", Args::new([candidate.clone()]))
            .await?;
        let base = if world.is_true(&match_).await? {
            world
                .call(&match_, "group", Args::new([Val::Int(1)]))
                .await?
        } else {
            candidate.clone()
        };
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT title FROM sessions WHERE title=? OR title LIKE ? ESCAPE '\\'"), Val::tuple([base.clone(), { let mut shown_1 = String::new();
shown_1 += &shown(world, &call(world, "persistence.sqlite.workers._lifecycle:escape_like", Args::new([base.clone()])).await?, ' ', "").await?;
shown_1.push_str(" #%");
Val::from(shown_1) }])])).await?, "fetchall", Args::default()).await?;
        if !world.is_true(&rows).await? {
            return Ok({
                let new_2 = NewDict::default();
                new_2.put(text("value"), base.clone());
                new_2.done()
            });
        }
        let numbers = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &world
                    .iterator(&list({
                        let mut all_6 = Vec::new();
                        let mut each_7 = Each::of(world, &rows).await?;
                        while let Some(thing_8) = each_7.next(world).await? {
                            let row = thing_8;
                            all_6.push(
                                world
                                    .call(
                                        &numbered_title_re,
                                        "match",
                                        Args::new([item(world, &row, &text("title")).await?]),
                                    )
                                    .await?,
                            );
                        }
                        all_6
                    }))
                    .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let m = thing_5;
                if !world.is_true(&m).await? {
                    continue;
                }
                all_3.push(
                    call(
                        world,
                        "builtins:int",
                        Args::new([world.call(&m, "group", Args::new([Val::Int(2)])).await?]),
                    )
                    .await?,
                );
            }
            all_3
        });
        Ok({
            let new_9 = NewDict::default();
            new_9.put(text("value"), {
                let mut shown_10 = String::new();
                shown_10 += &shown(world, &base, ' ', "").await?;
                shown_10.push_str(" #");
                shown_10 += &shown(
                    world,
                    &op(
                        world,
                        Op::Add,
                        &call(
                            world,
                            "builtins:max",
                            Args::new([list({
                                let mut all_11 = Vec::new();
                                all_11.push(Val::Int(1));
                                all_11.extend(world.items(&numbers).await?);
                                all_11
                            })]),
                        )
                        .await?,
                        &Val::Int(1),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_10)
            });
            new_9.done()
        })
    })
}

/// `persistence.sqlite.workers._lifecycle:worker_activity`
fn worker_activity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        let math = world.look_up("math").await?;
        let bound_activity_description = world
            .look_up("session_rules.activity:bound_activity_description")
            .await?;
        let normalize_activity_provenance = world
            .look_up("session_rules.activity:normalize_activity_provenance")
            .await?;
        if (!equal(
            world,
            &call(world, "builtins:set", Args::new([payload.clone()])).await?,
            &set(
                world,
                vec![text("ts"), text("description"), text("provenance")],
            )
            .await?,
        )
        .await?)
            || {
                let mut found_1 = false;
                let mut each_3 = Each::of(
                    world,
                    &Val::tuple([text("description"), text("provenance")]),
                )
                .await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let k = thing_4;
                    if (!item(world, &payload, &k).await?.is_none())
                        && !(world
                            .is_instance(
                                &item(world, &payload, &k).await?,
                                &world.name("builtins:str")?,
                            )
                            .await?)
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            }
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._lifecycle:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let mut when = item(world, &payload, &text("ts")).await?;
        if !when.is_none()
            && ((!contains(
                world,
                &Val::tuple([world.name("builtins:float")?, world.name("builtins:int")?]),
                &call(world, "builtins:type", Args::new([when.clone()])).await?,
            )
            .await?)
                || !(world
                    .is_true(
                        &world
                            .call(&math, "isfinite", Args::new([when.clone()]))
                            .await?,
                    )
                    .await?))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._lifecycle:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        when = if when.is_none() {
            call(world, "time:time", Args::default()).await?
        } else {
            call(world, "builtins:float", Args::new([when.clone()])).await?
        };
        world.call(&conn, "execute", Args::new([text("UPDATE sessions SET last_activity_at=?,last_activity_description=?,last_activity_provenance=? WHERE id=? AND (last_activity_at IS NULL OR last_activity_at<?)"), Val::tuple([when.clone(), world.call(&bound_activity_description, "__call__", Args::new([item(world, &payload, &text("description")).await?])).await?, world.get(&world.call(&normalize_activity_provenance, "__call__", Args::new([item(world, &payload, &text("provenance")).await?])).await?, "value").await?, session_id.clone(), when.clone()])])).await?;
        Ok({
            let new_5 = NewDict::default();
            new_5.put(text("value"), Val::None);
            new_5.done()
        })
    })
}

/// `persistence.sqlite.workers._lifecycle:worker_activity_clear`
fn worker_activity_clear(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        let activityprovenance = world
            .look_up("session_rules.activity:ActivityProvenance")
            .await?;
        if world.is_true(&payload).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._lifecycle:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        world.call(&conn, "execute", Args::new([text("UPDATE sessions SET last_activity_description=?,last_activity_provenance=? WHERE id=?"), Val::tuple([text(""), world.get(&activityprovenance, "UNKNOWN.value").await?, session_id.clone()])])).await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("value"), Val::None);
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._lifecycle:worker_billing_route`
fn worker_billing_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        if (!equal(
            world,
            &call(world, "builtins:set", Args::new([payload.clone()])).await?,
            &set(
                world,
                vec![text("provider"), text("base_url"), text("billing_mode")],
            )
            .await?,
        )
        .await?)
            || {
                let mut found_1 = false;
                let mut each_3 = Each::of(world, &payload).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let k = thing_4;
                    if (!item(world, &payload, &k).await?.is_none())
                        && !(world
                            .is_instance(
                                &item(world, &payload, &k).await?,
                                &world.name("builtins:str")?,
                            )
                            .await?)
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            }
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._lifecycle:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        world.call(&conn, "execute", Args::new([text("UPDATE sessions SET billing_provider=?,billing_base_url=?,billing_mode=COALESCE(?,billing_mode) WHERE id=?"), Val::tuple([item(world, &payload, &text("provider")).await?, item(world, &payload, &text("base_url")).await?, item(world, &payload, &text("billing_mode")).await?, session_id.clone()])])).await?;
        Ok({
            let new_5 = NewDict::default();
            new_5.put(text("value"), Val::None);
            new_5.done()
        })
    })
}

/// `persistence.sqlite.workers._lifecycle:worker_api_content`
fn worker_api_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        if (!equal(
            world,
            &call(world, "builtins:set", Args::new([payload.clone()])).await?,
            &set(world, vec![text("content"), text("api_content")]).await?,
        )
        .await?)
            || !(world
                .is_instance(
                    &item(world, &payload, &text("api_content")).await?,
                    &world.name("builtins:str")?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._lifecycle:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let encode_content = world
            .look_up("persistence.sqlite.conversation._store.messages:_encode_content")
            .await?;
        let scrub_surrogates = world
            .look_up("persistence.sqlite.conversation._store.messages_sql:_scrub_surrogates")
            .await?;
        let value = world.get(&world.call(&conn, "execute", Args::new([text("UPDATE messages SET api_content=? WHERE id=(SELECT id FROM messages WHERE session_id=? AND role='user' AND active=1 ORDER BY id DESC LIMIT 1) AND content IS ?"), Val::tuple([world.call(&scrub_surrogates, "__call__", Args::new([item(world, &payload, &text("api_content")).await?])).await?, session_id.clone(), world.call(&encode_content, "__call__", Args::new([item(world, &payload, &text("content")).await?])).await?])])).await?, "rowcount").await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("value"), value.clone());
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._lifecycle:_row_id`
fn row_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let row_id = world
            .call(&payload, "get", Args::new([text("row_id")]))
            .await?;
        if (!is_same(
            &call(world, "builtins:type", Args::new([row_id.clone()])).await?,
            &world.name("builtins:int")?,
        )) || (ordered(world, &row_id, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._lifecycle:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        Ok(row_id.clone())
    })
}

/// `persistence.sqlite.workers._lifecycle:worker_message_api_content`
fn worker_message_api_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        if (!equal(
            world,
            &call(world, "builtins:set", Args::new([payload.clone()])).await?,
            &set(
                world,
                vec![text("row_id"), text("content"), text("api_content")],
            )
            .await?,
        )
        .await?)
            || !(world
                .is_instance(
                    &item(world, &payload, &text("api_content")).await?,
                    &world.name("builtins:str")?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._lifecycle:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let encode_content = world
            .look_up("persistence.sqlite.conversation._store.messages:_encode_content")
            .await?;
        let scrub_surrogates = world
            .look_up("persistence.sqlite.conversation._store.messages_sql:_scrub_surrogates")
            .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("value"), world.get(&world.call(&conn, "execute", Args::new([text("UPDATE messages SET api_content=? WHERE id=? AND session_id=? AND role='user' AND active=1 AND content IS ?"), Val::tuple([world.call(&scrub_surrogates, "__call__", Args::new([item(world, &payload, &text("api_content")).await?])).await?, call(world, "persistence.sqlite.workers._lifecycle:_row_id", Args::new([payload.clone()])).await?, session_id.clone(), world.call(&encode_content, "__call__", Args::new([item(world, &payload, &text("content")).await?])).await?])])).await?, "rowcount").await?);
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._lifecycle:worker_user_content`
fn worker_user_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        if !equal(
            world,
            &op(
                world,
                Op::Sub,
                &call(world, "builtins:set", Args::new([payload.clone()])).await?,
                &set(world, vec![text("display_metadata")]).await?,
            )
            .await?,
            &set(world, vec![text("row_id"), text("content")]).await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._lifecycle:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let encode_content = world
            .look_up("persistence.sqlite.conversation._store.messages:_encode_content")
            .await?;
        let encode_display_metadata = world
            .look_up("persistence.sqlite.conversation._store.messages:_encode_display_metadata")
            .await?;
        if !contains(world, &payload, &text("display_metadata")).await? {
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(text("value"), world.get(&world.call(&conn, "execute", Args::new([text("UPDATE messages SET content=? WHERE id=? AND session_id=? AND role='user' AND active=1"), Val::tuple([world.call(&encode_content, "__call__", Args::new([item(world, &payload, &text("content")).await?])).await?, call(world, "persistence.sqlite.workers._lifecycle:_row_id", Args::new([payload.clone()])).await?, session_id.clone()])])).await?, "rowcount").await?);
                new_1.done()
            });
        }
        Ok({
            let new_2 = NewDict::default();
            new_2.put(text("value"), world.get(&world.call(&conn, "execute", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("UPDATE messages SET content=?, api_content=NULL, display_metadata=");
shown_3 += &shown(world, &world.look_up("persistence.sqlite.workers._lifecycle:_MERGE_DISPLAY_META").await?, ' ', "").await?;
shown_3.push_str(" WHERE id=? AND session_id=? AND role='user' AND active=1");
Val::from(shown_3) }, Val::tuple([world.call(&encode_content, "__call__", Args::new([item(world, &payload, &text("content")).await?])).await?, world.call(&encode_display_metadata, "__call__", Args::new([item(world, &payload, &text("display_metadata")).await?])).await?, call(world, "persistence.sqlite.workers._lifecycle:_row_id", Args::new([payload.clone()])).await?, session_id.clone()])])).await?, "rowcount").await?);
            new_2.done()
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.workers._lifecycle:escape_like",
        escape_like
    ),
    code!(
        "persistence.sqlite.workers._lifecycle:worker_create",
        worker_create
    ),
    code!(
        "persistence.sqlite.workers._lifecycle:worker_end",
        worker_end
    ),
    code!(
        "persistence.sqlite.workers._lifecycle:worker_lifecycle",
        worker_lifecycle
    ),
    code!(
        "persistence.sqlite.workers._lifecycle:worker_title",
        worker_title
    ),
    code!(
        "persistence.sqlite.workers._lifecycle:worker_title_source",
        worker_title_source
    ),
    code!(
        "persistence.sqlite.workers._lifecycle:worker_next_title",
        worker_next_title
    ),
    code!(
        "persistence.sqlite.workers._lifecycle:worker_activity",
        worker_activity
    ),
    code!(
        "persistence.sqlite.workers._lifecycle:worker_activity_clear",
        worker_activity_clear
    ),
    code!(
        "persistence.sqlite.workers._lifecycle:worker_billing_route",
        worker_billing_route
    ),
    code!(
        "persistence.sqlite.workers._lifecycle:worker_api_content",
        worker_api_content
    ),
    code!("persistence.sqlite.workers._lifecycle:_row_id", row_id),
    code!(
        "persistence.sqlite.workers._lifecycle:worker_message_api_content",
        worker_message_api_content
    ),
    code!(
        "persistence.sqlite.workers._lifecycle:worker_user_content",
        worker_user_content
    ),
];
