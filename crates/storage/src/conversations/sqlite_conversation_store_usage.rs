//! `persistence.sqlite.conversation._store.usage` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.usage:_token_update_sql`
fn token_update_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let delta = locals.shared("delta");
        let add = world.closure(
            "persistence.sqlite.conversation._store.usage:_token_update_sql.<locals>.add",
            &[],
            token_update_sql_add,
            vec![Param {
                name: "col",
                kind: "",
                default: None,
            }],
            &[("delta", &delta)],
        );
        let add0 = world.closure(
            "persistence.sqlite.conversation._store.usage:_token_update_sql.<locals>.add0",
            &[],
            token_update_sql_add0,
            vec![Param {
                name: "col",
                kind: "",
                default: None,
            }],
            &[("delta", &delta)],
        );
        let counters = world
            .call(
                &text(""),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &world
                            .look_up("persistence.sqlite.conversation._store.usage:_TOKEN_COUNTERS")
                            .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let c = thing_3;
                        all_1.push({
                            let mut shown_4 = String::new();
                            shown_4.push_str("                   ");
                            shown_4 += &shown(world, &c, ' ', "").await?;
                            shown_4.push_str(" = ");
                            shown_4 += &shown(
                                world,
                                &world.call(&add, "__call__", Args::new([c.clone()])).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_4.push_str(",\n");
                            Val::from(shown_4)
                        });
                    }
                    all_1
                })]),
            )
            .await?;
        let estimated = if world.is_true(&delta.get()).await? {
            text("COALESCE(estimated_cost_usd, 0) + COALESCE(?, 0)")
        } else {
            text("COALESCE(?, 0)")
        };
        op(world, Op::Add, &op(world, Op::Add, &text("UPDATE sessions SET\n"), &counters).await?, &{ let mut shown_5 = String::new();
shown_5.push_str("                   estimated_cost_usd = ");
shown_5 += &shown(world, &estimated, ' ', "").await?;
shown_5.push_str(",\n                   actual_cost_usd = CASE\n                       WHEN ? IS NULL THEN actual_cost_usd\n                       ELSE ");
shown_5 += &shown(world, &world.call(&add0, "__call__", Args::new([text("actual_cost_usd")])).await?, ' ', "").await?;
shown_5.push_str("\n                   END,\n                   cost_status = COALESCE(?, cost_status),\n                   cost_source = COALESCE(?, cost_source),\n                   pricing_version = COALESCE(?, pricing_version),\n                   billing_provider = COALESCE(billing_provider, ?),\n                   billing_base_url = COALESCE(billing_base_url, ?),\n                   billing_mode = COALESCE(billing_mode, ?),\n                   model = COALESCE(model, ?),\n                   api_call_count = ");
shown_5 += &shown(world, &world.call(&add0, "__call__", Args::new([text("api_call_count")])).await?, ' ', "").await?;
shown_5.push_str("\n                   WHERE id = ?");
Val::from(shown_5) }).await
    })
}

/// `persistence.sqlite.conversation._store.usage:_token_update_sql.<locals>.add`
fn token_update_sql_add(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let col = locals.take("col");
        let delta = locals.shared("delta");
        Ok(if world.is_true(&delta.get()).await? {
            {
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &col, ' ', "").await?;
                shown_1.push_str(" + ?");
                Val::from(shown_1)
            }
        } else {
            text("?")
        })
    })
}

/// `persistence.sqlite.conversation._store.usage:_token_update_sql.<locals>.add0`
fn token_update_sql_add0(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let col = locals.take("col");
        let delta = locals.shared("delta");
        Ok(if world.is_true(&delta.get()).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("COALESCE(");
                shown_1 += &shown(world, &col, ' ', "").await?;
                shown_1.push_str(", 0) + ?");
                Val::from(shown_1)
            }
        } else {
            text("?")
        })
    })
}

/// `persistence.sqlite.conversation._store.usage:update_session_billing_route`
fn update_session_billing_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.shared("session_id");
        let provider = locals.shared("provider");
        let base_url = locals.shared("base_url");
        let billing_mode = locals.shared("billing_mode");
        world
            .call(&holder, "flush_token_counts", Args::default())
            .await?;
        let do_ = world.closure("persistence.sqlite.conversation._store.usage:update_session_billing_route.<locals>._do", &[], update_session_billing_route_do, vec![Param { name: "conn", kind: "", default: None }], &[("base_url", &base_url), ("billing_mode", &billing_mode), ("provider", &provider), ("session_id", &session_id)]);
        world
            .call(&holder, "_execute_write", Args::new([do_.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.usage:update_session_billing_route.<locals>._do`
fn update_session_billing_route_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let base_url = locals.shared("base_url");
        let billing_mode = locals.shared("billing_mode");
        let provider = locals.shared("provider");
        let session_id = locals.shared("session_id");
        world.call(&conn, "execute", Args::new([text("UPDATE sessions SET\n                   billing_provider = ?,\n                   billing_base_url = ?,\n                   billing_mode = COALESCE(?, billing_mode)\n                   WHERE id = ?"), Val::tuple([provider.get(), base_url.get(), billing_mode.get(), session_id.get()])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.usage:update_token_counts`
fn update_token_counts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let input_tokens = locals.take("input_tokens");
        let output_tokens = locals.take("output_tokens");
        let model = locals.take("model");
        let cache_read_tokens = locals.take("cache_read_tokens");
        let cache_write_tokens = locals.take("cache_write_tokens");
        let reasoning_tokens = locals.take("reasoning_tokens");
        let estimated_cost_usd = locals.take("estimated_cost_usd");
        let actual_cost_usd = locals.take("actual_cost_usd");
        let cost_status = locals.take("cost_status");
        let cost_source = locals.take("cost_source");
        let pricing_version = locals.take("pricing_version");
        let billing_provider = locals.take("billing_provider");
        let billing_base_url = locals.take("billing_base_url");
        let billing_mode = locals.take("billing_mode");
        let api_call_count = locals.take("api_call_count");
        let absolute = locals.take("absolute");
        let source = locals.take("source");
        let task = locals.take("task");
        let prompt_cache_clock = locals.take("prompt_cache_clock");
        let values = Shared::of(
            call(
                world,
                "builtins:dict",
                Args::new([{
                    let new_1 = NewDict::default();
                    new_1.put(text("holder"), holder.get());
                    new_1.put(text("session_id"), session_id.get());
                    new_1.put(text("input_tokens"), input_tokens.clone());
                    new_1.put(text("output_tokens"), output_tokens.clone());
                    new_1.put(text("model"), model.clone());
                    new_1.put(text("cache_read_tokens"), cache_read_tokens.clone());
                    new_1.put(text("cache_write_tokens"), cache_write_tokens.clone());
                    new_1.put(text("reasoning_tokens"), reasoning_tokens.clone());
                    new_1.put(text("estimated_cost_usd"), estimated_cost_usd.clone());
                    new_1.put(text("actual_cost_usd"), actual_cost_usd.clone());
                    new_1.put(text("cost_status"), cost_status.clone());
                    new_1.put(text("cost_source"), cost_source.clone());
                    new_1.put(text("pricing_version"), pricing_version.clone());
                    new_1.put(text("billing_provider"), billing_provider.clone());
                    new_1.put(text("billing_base_url"), billing_base_url.clone());
                    new_1.put(text("billing_mode"), billing_mode.clone());
                    new_1.put(text("api_call_count"), api_call_count.clone());
                    new_1.put(text("absolute"), absolute.clone());
                    new_1.put(text("source"), source.clone());
                    new_1.put(text("task"), task.clone());
                    new_1.put(text("prompt_cache_clock"), prompt_cache_clock.clone());
                    new_1.done()
                }]),
            )
            .await?,
        );
        world
            .call(&values.get(), "pop", Args::new([text("holder")]))
            .await?;
        world
            .call(&values.get(), "pop", Args::new([text("session_id")]))
            .await?;
        world
            .call(&values.get(), "pop", Args::new([text("source")]))
            .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.usage:_insert_session_row",
            Args::new([holder.get(), session_id.get(), {
                let first_2 = source.clone();
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("unknown")
                }
            }])
            .with("model", model.clone()),
        )
        .await?;
        world.call(&holder.get(), "_execute_write", Args::new([world.closure("persistence.sqlite.conversation._store.usage:update_token_counts.<locals>.<lambda>", &[], update_token_counts_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("holder", &holder), ("session_id", &session_id), ("values", &values)])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.usage:update_token_counts.<locals>.<lambda>`
fn update_token_counts_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let values = locals.shared("values");
        Ok(call(
            world,
            "persistence.sqlite.conversation._store.usage:_update_token_counts_in_transaction",
            Args::new([holder.get(), conn.clone(), session_id.get()])
                .all_named(&values.get(), world)
                .await?,
        )
        .await?)
    })
}

/// `persistence.sqlite.conversation._store.usage:_update_token_counts_in_transaction`
fn update_token_counts_in_transaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let input_tokens = locals.take("input_tokens");
        let output_tokens = locals.take("output_tokens");
        let model = locals.take("model");
        let cache_read_tokens = locals.take("cache_read_tokens");
        let cache_write_tokens = locals.take("cache_write_tokens");
        let reasoning_tokens = locals.take("reasoning_tokens");
        let estimated_cost_usd = locals.take("estimated_cost_usd");
        let actual_cost_usd = locals.take("actual_cost_usd");
        let cost_status = locals.take("cost_status");
        let cost_source = locals.take("cost_source");
        let pricing_version = locals.take("pricing_version");
        let billing_provider = locals.take("billing_provider");
        let billing_base_url = locals.take("billing_base_url");
        let billing_mode = locals.take("billing_mode");
        let api_call_count = locals.take("api_call_count");
        let absolute = locals.take("absolute");
        let task = locals.take("task");
        let prompt_cache_clock = locals.take("prompt_cache_clock");
        let usage = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &{
                            let new_4 = NewDict::default();
                            new_4.put(text("holder"), holder.clone());
                            new_4.put(text("conn"), conn.clone());
                            new_4.put(text("session_id"), session_id.clone());
                            new_4.put(text("input_tokens"), input_tokens.clone());
                            new_4.put(text("output_tokens"), output_tokens.clone());
                            new_4.put(text("model"), model.clone());
                            new_4.put(text("cache_read_tokens"), cache_read_tokens.clone());
                            new_4.put(text("cache_write_tokens"), cache_write_tokens.clone());
                            new_4.put(text("reasoning_tokens"), reasoning_tokens.clone());
                            new_4.put(text("estimated_cost_usd"), estimated_cost_usd.clone());
                            new_4.put(text("actual_cost_usd"), actual_cost_usd.clone());
                            new_4.put(text("cost_status"), cost_status.clone());
                            new_4.put(text("cost_source"), cost_source.clone());
                            new_4.put(text("pricing_version"), pricing_version.clone());
                            new_4.put(text("billing_provider"), billing_provider.clone());
                            new_4.put(text("billing_base_url"), billing_base_url.clone());
                            new_4.put(text("billing_mode"), billing_mode.clone());
                            new_4.put(text("api_call_count"), api_call_count.clone());
                            new_4.put(text("absolute"), absolute.clone());
                            new_4.put(text("task"), task.clone());
                            new_4.put(text("prompt_cache_clock"), prompt_cache_clock.clone());
                            new_4.done()
                        },
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_3).await?;
                let k = part_5;
                let v = part_6;
                if !(contains(
                    world,
                    &world
                        .look_up("persistence.sqlite.conversation._store.usage:_MODEL_USAGE_FIELDS")
                        .await?,
                    &k,
                )
                .await?)
                {
                    continue;
                }
                new_1.put(k.clone(), v.clone());
            }
            new_1.done()
        };
        let sql = if world.is_true(&absolute).await? {
            world
                .look_up("persistence.sqlite.conversation._store.usage:_TOKEN_UPDATE_ABSOLUTE_SQL")
                .await?
        } else {
            world
                .look_up("persistence.sqlite.conversation._store.usage:_TOKEN_UPDATE_DELTA_SQL")
                .await?
        };
        let has_usage = call(
            world,
            "builtins:bool",
            Args::new([{
                let first_12 = input_tokens.clone();
                if world.is_true(&first_12).await? {
                    first_12
                } else {
                    {
                        let first_11 = output_tokens.clone();
                        if world.is_true(&first_11).await? {
                            first_11
                        } else {
                            {
                                let first_10 = cache_read_tokens.clone();
                                if world.is_true(&first_10).await? {
                                    first_10
                                } else {
                                    {
                                        let first_9 = cache_write_tokens.clone();
                                        if world.is_true(&first_9).await? {
                                            first_9
                                        } else {
                                            {
                                                let first_8 = reasoning_tokens.clone();
                                                if world.is_true(&first_8).await? {
                                                    first_8
                                                } else {
                                                    {
                                                        let first_7 = api_call_count.clone();
                                                        if world.is_true(&first_7).await? {
                                                            first_7
                                                        } else {
                                                            estimated_cost_usd.clone()
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }]),
        )
        .await?;
        let has_accounted_usage = call(
            world,
            "builtins:bool",
            Args::new([{
                let first_13 = has_usage.clone();
                if world.is_true(&first_13).await? {
                    first_13
                } else {
                    actual_cost_usd.clone()
                }
            }]),
        )
        .await?;
        let params = Val::tuple([
            input_tokens.clone(),
            output_tokens.clone(),
            cache_read_tokens.clone(),
            cache_write_tokens.clone(),
            reasoning_tokens.clone(),
            estimated_cost_usd.clone(),
            actual_cost_usd.clone(),
            actual_cost_usd.clone(),
            cost_status.clone(),
            cost_source.clone(),
            pricing_version.clone(),
            if world.is_true(&has_accounted_usage).await? {
                billing_provider.clone()
            } else {
                Val::None
            },
            if world.is_true(&has_accounted_usage).await? {
                billing_base_url.clone()
            } else {
                Val::None
            },
            if world.is_true(&has_accounted_usage).await? {
                billing_mode.clone()
            } else {
                Val::None
            },
            if world.is_true(&has_accounted_usage).await? {
                model.clone()
            } else {
                Val::None
            },
            api_call_count.clone(),
            session_id.clone(),
        ]);
        let record_model_usage = {
            let first_14 = Val::Bool(!world.is_true(&absolute).await?);
            if world.is_true(&first_14).await? {
                has_usage.clone()
            } else {
                first_14
            }
        };
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT model, billing_provider, api_call_count FROM sessions WHERE id = ?"), Val::tuple([session_id.clone()])])).await?, "fetchone", Args::default()).await?;
        let existing = if !row.is_none() {
            call(world, "builtins:dict", Args::new([row.clone()])).await?
        } else {
            NewDict::default().done()
        };
        let first_accounted_route = {
            let first_20 = Val::Bool(!world.is_true(&task).await?);
            if world.is_true(&first_20).await? {
                {
                    let first_18 = Val::Bool(
                        equal(
                            world,
                            &call(
                                world,
                                "builtins:int",
                                Args::new([{
                                    let first_19 = world
                                        .call(&existing, "get", Args::new([text("api_call_count")]))
                                        .await?;
                                    if world.is_true(&first_19).await? {
                                        first_19
                                    } else {
                                        Val::Int(0)
                                    }
                                }]),
                            )
                            .await?,
                            &Val::Int(0),
                        )
                        .await?,
                    );
                    if world.is_true(&first_18).await? {
                        {
                            let first_17 = has_accounted_usage.clone();
                            if world.is_true(&first_17).await? {
                                {
                                    let first_16 =
                                        call(world, "builtins:bool", Args::new([model.clone()]))
                                            .await?;
                                    if world.is_true(&first_16).await? {
                                        {
                                            let first_15 = call(
                                                world,
                                                "builtins:bool",
                                                Args::new([billing_provider.clone()]),
                                            )
                                            .await?;
                                            if world.is_true(&first_15).await? {
                                                Val::Bool(
                                                    (!equal(
                                                        world,
                                                        &world
                                                            .call(
                                                                &existing,
                                                                "get",
                                                                Args::new([text("model")]),
                                                            )
                                                            .await?,
                                                        &model,
                                                    )
                                                    .await?)
                                                        || (!equal(
                                                            world,
                                                            &world
                                                                .call(
                                                                    &existing,
                                                                    "get",
                                                                    Args::new([text(
                                                                        "billing_provider",
                                                                    )]),
                                                                )
                                                                .await?,
                                                            &billing_provider,
                                                        )
                                                        .await?),
                                                )
                                            } else {
                                                first_15
                                            }
                                        }
                                    } else {
                                        first_16
                                    }
                                }
                            } else {
                                first_17
                            }
                        }
                    } else {
                        first_18
                    }
                }
            } else {
                first_20
            }
        };
        if world.is_true(&first_accounted_route).await? {
            world.call(&conn, "execute", Args::new([text("UPDATE sessions\n                   SET model = ?, billing_provider = ?,\n                   billing_base_url = ?, billing_mode = ?\n                   WHERE id = ?"), Val::tuple([model.clone(), billing_provider.clone(), billing_base_url.clone(), billing_mode.clone(), session_id.clone()])])).await?;
        }
        world
            .call(&conn, "execute", Args::new([sql.clone(), params.clone()]))
            .await?;
        if !prompt_cache_clock.is_none() {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("UPDATE sessions SET prompt_cache_clock = ? WHERE id = ?"),
                        Val::tuple([prompt_cache_clock.clone(), session_id.clone()]),
                    ]),
                )
                .await?;
        }
        if world.is_true(&record_model_usage).await? {
            call(
                world,
                "persistence.sqlite.conversation._store.usage:_record_model_usage",
                Args::new([holder.clone(), conn.clone(), session_id.clone()])
                    .with("task", task.clone())
                    .all_named(&usage, world)
                    .await?,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.usage:get_prompt_cache_clock`
fn get_prompt_cache_clock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        world
            .call(&holder, "flush_for_read", Args::default())
            .await?;
        let row = world.call(&holder, "_read_one", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT s.prompt_cache_clock, CASE WHEN COALESCE(s.cache_read_tokens, 0) + COALESCE(s.cache_write_tokens, 0) > 0 THEN (SELECT MAX(m.timestamp) FROM messages m WHERE m.session_id = s.id AND m.role = 'assistant' AND m.active = 1) END, (");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.usage:_ARCHIVED_ROWS_SQL").await?, ' ', "").await?;
shown_1.push_str(") FROM sessions s WHERE s.id = ?");
Val::from(shown_1) }, Val::tuple([session_id.clone(), session_id.clone()])])).await?;
        Ok(if world.is_true(&row).await? {
            {
                let new_2 = NewDict::default();
                new_2.put(text("clock"), item(world, &row, &Val::Int(0)).await?);
                new_2.put(
                    text("last_assistant_at"),
                    item(world, &row, &Val::Int(1)).await?,
                );
                new_2.put(
                    text("generation"),
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &row, &Val::Int(2)).await?]),
                    )
                    .await?,
                );
                new_2.done()
            }
        } else {
            NewDict::default().done()
        })
    })
}

/// `persistence.sqlite.conversation._store.usage:prompt_cache_generation`
fn prompt_cache_generation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let row = world
            .call(
                &holder,
                "_read_one",
                Args::new([
                    world
                        .look_up("persistence.sqlite.conversation._store.usage:_ARCHIVED_ROWS_SQL")
                        .await?,
                    Val::tuple([session_id.clone()]),
                ]),
            )
            .await?;
        Ok(if world.is_true(&row).await? {
            call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::Int(0)
        })
    })
}

/// `persistence.sqlite.conversation._store.usage:_record_model_usage`
fn record_model_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let model = locals.take("model");
        let billing_provider = locals.take("billing_provider");
        let billing_base_url = locals.take("billing_base_url");
        let billing_mode = locals.take("billing_mode");
        let input_tokens = locals.take("input_tokens");
        let output_tokens = locals.take("output_tokens");
        let cache_read_tokens = locals.take("cache_read_tokens");
        let cache_write_tokens = locals.take("cache_write_tokens");
        let reasoning_tokens = locals.take("reasoning_tokens");
        let estimated_cost_usd = locals.take("estimated_cost_usd");
        let actual_cost_usd = locals.take("actual_cost_usd");
        let cost_status = locals.take("cost_status");
        let cost_source = locals.take("cost_source");
        let api_call_count = locals.take("api_call_count");
        let task = locals.take("task");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT model, billing_provider, billing_base_url, billing_mode FROM sessions WHERE id = ?"), Val::tuple([session_id.clone()])])).await?, "fetchone", Args::default()).await?;
        let sess = if !row.is_none() && !world.is_true(&task).await? {
            call(world, "builtins:dict", Args::new([row.clone()])).await?
        } else {
            NewDict::default().done()
        };
        let counts = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &Val::tuple([
                    input_tokens.clone(),
                    output_tokens.clone(),
                    cache_read_tokens.clone(),
                    cache_write_tokens.clone(),
                    reasoning_tokens.clone(),
                ]),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let v = thing_3;
                all_1.push({
                    let first_4 = v.clone();
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        Val::Int(0)
                    }
                });
            }
            all_1
        });
        let now = call(world, "time:time", Args::default()).await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    world
                        .look_up(
                            "persistence.sqlite.conversation._store.usage:_MODEL_USAGE_UPSERT_SQL",
                        )
                        .await?,
                    Val::tuple({
                        let mut all_5 = Vec::new();
                        all_5.push(session_id.clone());
                        all_5.push({
                            let first_7 = model.clone();
                            if world.is_true(&first_7).await? {
                                first_7
                            } else {
                                {
                                    let first_6 = world
                                        .call(&sess, "get", Args::new([text("model")]))
                                        .await?;
                                    if world.is_true(&first_6).await? {
                                        first_6
                                    } else {
                                        text("unknown")
                                    }
                                }
                            }
                        });
                        all_5.push({
                            let first_9 = billing_provider.clone();
                            if world.is_true(&first_9).await? {
                                first_9
                            } else {
                                {
                                    let first_8 = world
                                        .call(&sess, "get", Args::new([text("billing_provider")]))
                                        .await?;
                                    if world.is_true(&first_8).await? {
                                        first_8
                                    } else {
                                        text("")
                                    }
                                }
                            }
                        });
                        all_5.push({
                            let first_11 = billing_base_url.clone();
                            if world.is_true(&first_11).await? {
                                first_11
                            } else {
                                {
                                    let first_10 = world
                                        .call(&sess, "get", Args::new([text("billing_base_url")]))
                                        .await?;
                                    if world.is_true(&first_10).await? {
                                        first_10
                                    } else {
                                        text("")
                                    }
                                }
                            }
                        });
                        all_5.push({
                            let first_13 = billing_mode.clone();
                            if world.is_true(&first_13).await? {
                                first_13
                            } else {
                                {
                                    let first_12 = world
                                        .call(&sess, "get", Args::new([text("billing_mode")]))
                                        .await?;
                                    if world.is_true(&first_12).await? {
                                        first_12
                                    } else {
                                        text("")
                                    }
                                }
                            }
                        });
                        all_5.push({
                            let first_14 = task.clone();
                            if world.is_true(&first_14).await? {
                                first_14
                            } else {
                                text("")
                            }
                        });
                        all_5.push({
                            let first_15 = api_call_count.clone();
                            if world.is_true(&first_15).await? {
                                first_15
                            } else {
                                Val::Int(0)
                            }
                        });
                        all_5.extend(world.items(&counts).await?);
                        all_5.push(
                            call(
                                world,
                                "builtins:float",
                                Args::new([{
                                    let first_16 = estimated_cost_usd.clone();
                                    if world.is_true(&first_16).await? {
                                        first_16
                                    } else {
                                        Val::Float(0.0)
                                    }
                                }]),
                            )
                            .await?,
                        );
                        all_5.push(
                            call(
                                world,
                                "builtins:float",
                                Args::new([{
                                    let first_17 = actual_cost_usd.clone();
                                    if world.is_true(&first_17).await? {
                                        first_17
                                    } else {
                                        Val::Float(0.0)
                                    }
                                }]),
                            )
                            .await?,
                        );
                        all_5.push(cost_status.clone());
                        all_5.push(cost_source.clone());
                        all_5.push(now.clone());
                        all_5.push(now.clone());
                        all_5
                    }),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.usage:record_auxiliary_usage`
fn record_auxiliary_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let task = locals.shared("task");
        let model = locals.take("model");
        let billing_provider = locals.take("billing_provider");
        let billing_base_url = locals.take("billing_base_url");
        let input_tokens = locals.take("input_tokens");
        let output_tokens = locals.take("output_tokens");
        let cache_read_tokens = locals.take("cache_read_tokens");
        let cache_write_tokens = locals.take("cache_write_tokens");
        let reasoning_tokens = locals.take("reasoning_tokens");
        let estimated_cost_usd = locals.take("estimated_cost_usd");
        let api_call_count = locals.take("api_call_count");
        let usage = Shared::of({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &{
                            let new_4 = NewDict::default();
                            new_4.put(text("holder"), holder.get());
                            new_4.put(text("session_id"), session_id.get());
                            new_4.put(text("task"), task.get());
                            new_4.put(text("model"), model.clone());
                            new_4.put(text("billing_provider"), billing_provider.clone());
                            new_4.put(text("billing_base_url"), billing_base_url.clone());
                            new_4.put(text("input_tokens"), input_tokens.clone());
                            new_4.put(text("output_tokens"), output_tokens.clone());
                            new_4.put(text("cache_read_tokens"), cache_read_tokens.clone());
                            new_4.put(text("cache_write_tokens"), cache_write_tokens.clone());
                            new_4.put(text("reasoning_tokens"), reasoning_tokens.clone());
                            new_4.put(text("estimated_cost_usd"), estimated_cost_usd.clone());
                            new_4.put(text("api_call_count"), api_call_count.clone());
                            new_4.done()
                        },
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_3).await?;
                let k = part_5;
                let v = part_6;
                if !(contains(
                    world,
                    &world
                        .look_up("persistence.sqlite.conversation._store.usage:_MODEL_USAGE_FIELDS")
                        .await?,
                    &k,
                )
                .await?)
                {
                    continue;
                }
                new_1.put(k.clone(), v.clone());
            }
            new_1.done()
        });
        if !world.is_true(&session_id.get()).await? || !world.is_true(&task.get()).await? {
            return Ok(Val::None);
        }
        let new_7 = if api_call_count.is_none() {
            Val::Int(1)
        } else {
            call(world, "builtins:int", Args::new([api_call_count.clone()])).await?
        };
        put_item(world, &usage.get(), &text("api_call_count"), new_7).await?;
        let insert_session_row_in_transaction = Shared::of(world.look_up("persistence.sqlite.conversation._store.worker_lifecycle:insert_session_row_in_transaction").await?);
        let write = world.closure(
            "persistence.sqlite.conversation._store.usage:record_auxiliary_usage.<locals>._write",
            &[],
            record_auxiliary_usage_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("holder", &holder),
                (
                    "insert_session_row_in_transaction",
                    &insert_session_row_in_transaction,
                ),
                ("session_id", &session_id),
                ("task", &task),
                ("usage", &usage),
            ],
        );
        world
            .call(
                &holder.get(),
                "_execute_write",
                Args::new([write.clone()]).with(
                    "patience_s",
                    world
                        .get(&holder.get(), "_TRANSCRIPT_WRITE_PATIENCE_S")
                        .await?,
                ),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.usage:record_auxiliary_usage.<locals>._write`
fn record_auxiliary_usage_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let holder = locals.shared("holder");
        let insert_session_row_in_transaction = locals.shared("insert_session_row_in_transaction");
        let session_id = locals.shared("session_id");
        let task = locals.shared("task");
        let usage = locals.shared("usage");
        if world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT 1 FROM sessions WHERE id=?"),
                            Val::tuple([session_id.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?
            .is_none()
        {
            world
                .call(
                    &insert_session_row_in_transaction.get(),
                    "__call__",
                    Args::new([
                        holder.get(),
                        conn.clone(),
                        session_id.get(),
                        text("unknown"),
                    ]),
                )
                .await?;
        } else {
            let mut own_profile = Val::None;
            if world
                .is_true(&{
                    own_profile = call(
                        world,
                        "persistence.sqlite.conversation._store.usage:_own_profile_name",
                        Args::new([holder.get()]),
                    )
                    .await?;
                    own_profile.clone()
                })
                .await?
            {
                world.call(&conn, "execute", Args::new([text("UPDATE sessions SET profile_name=? WHERE id=? AND profile_name IS NULL"), Val::tuple([own_profile.clone(), session_id.get()])])).await?;
            }
        }
        call(
            world,
            "persistence.sqlite.conversation._store.usage:_record_model_usage",
            Args::new([holder.get(), conn.clone(), session_id.get()])
                .with("task", task.get())
                .all_named(&usage.get(), world)
                .await?,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.usage:auxiliary_usage_by_task`
fn auxiliary_usage_by_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        if !world.is_true(&session_id).await? {
            return Ok(NewDict::default().done());
        }
        let mut chain = call(
            world,
            "persistence.sqlite.conversation._store.usage:_session_lineage_root_to_tip",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:len", Args::new([chain.clone()])).await?,
                        &Val::Int(1),
                    )
                    .await?,
                    Val::Int(-1),
                    Val::Int(-1),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let i = thing_2;
            if world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.usage:_is_explicit_branch_session",
                        Args::new([holder.clone(), item(world, &chain, &i).await?]),
                    )
                    .await?,
                )
                .await?
            {
                chain = item(
                    world,
                    &chain,
                    &slice(world, i.clone(), Val::None, Val::None).await?,
                )
                .await?;
                break;
            }
        }
        let rows = world.call(&holder, "_read_all", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("SELECT task,\n                       COALESCE(SUM(api_call_count), 0) AS api_calls,\n                       COALESCE(SUM(input_tokens), 0) AS input_tokens,\n                       COALESCE(SUM(output_tokens), 0) AS output_tokens,\n                       COALESCE(SUM(cache_read_tokens), 0) AS cache_read_tokens,\n                       COALESCE(SUM(cache_write_tokens), 0) AS cache_write_tokens,\n                       COALESCE(SUM(reasoning_tokens), 0) AS reasoning_tokens,\n                       COALESCE(SUM(estimated_cost_usd), 0) AS estimated_cost_usd\n                  FROM session_model_usage\n                 WHERE session_id IN (");
shown_3 += &shown(world, &world.call(&text(","), "join", Args::new([op(world, Op::Mul, &text("?"), &call(world, "builtins:len", Args::new([chain.clone()])).await?).await?])).await?, ' ', "").await?;
shown_3.push_str(") AND task != ''\n                 GROUP BY task");
Val::from(shown_3) }, chain.clone()])).await?;
        Ok({
            let new_4 = NewDict::default();
            let mut each_5 = Each::of(world, &rows).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let row = thing_6;
                new_4.put(item(world, &row, &text("task")).await?, {
                    let new_7 = NewDict::default();
                    let mut each_8 =
                        Each::of(world, &world.call(&row, "keys", Args::default()).await?).await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        let k = thing_9;
                        if !(!equal(world, &k, &text("task")).await?) {
                            continue;
                        }
                        new_7.put(k.clone(), item(world, &row, &k).await?);
                    }
                    new_7.done()
                });
            }
            new_4.done()
        })
    })
}

/// `persistence.sqlite.conversation._store.usage:usage_totals`
fn usage_totals(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let min_message_count = locals.take("min_message_count");
        let include_archived = locals.take("include_archived");
        let where_ = list(vec![
            text("parent_session_id IS NULL"),
            text("message_count >= ?"),
        ]);
        let params = list(vec![min_message_count.clone()]);
        if !world.is_true(&include_archived).await? {
            world
                .call(
                    &where_,
                    "append",
                    Args::new([text("COALESCE(archived, 0) = 0")]),
                )
                .await?;
        }
        let row = world.call(&holder, "_read_one", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("\n            SELECT COALESCE(SUM(COALESCE(input_tokens, 0) + COALESCE(output_tokens, 0)), 0),\n                   COALESCE(SUM(COALESCE(actual_cost_usd, estimated_cost_usd, 0)), 0)\n              FROM sessions\n             WHERE ");
shown_1 += &shown(world, &world.call(&text(" AND "), "join", Args::new([where_.clone()])).await?, ' ', "").await?;
shown_1.push_str("\n            ");
Val::from(shown_1) }, params.clone()])).await?;
        if row.is_none() {
            return Ok({
                let new_2 = NewDict::default();
                new_2.put(text("tokens"), Val::Int(0));
                new_2.put(text("cost_usd"), Val::Float(0.0));
                new_2.done()
            });
        }
        Ok({
            let new_3 = NewDict::default();
            new_3.put(
                text("tokens"),
                call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_4 = item(world, &row, &Val::Int(0)).await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            Val::Int(0)
                        }
                    }]),
                )
                .await?,
            );
            new_3.put(
                text("cost_usd"),
                call(
                    world,
                    "builtins:float",
                    Args::new([{
                        let first_5 = item(world, &row, &Val::Int(1)).await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            Val::Float(0.0)
                        }
                    }]),
                )
                .await?,
            );
            new_3.done()
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.usage:_token_update_sql",
        token_update_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.usage:_token_update_sql.<locals>.add",
        token_update_sql_add
    ),
    code!(
        "persistence.sqlite.conversation._store.usage:_token_update_sql.<locals>.add0",
        token_update_sql_add0
    ),
    code!(
        "persistence.sqlite.conversation._store.usage:update_session_billing_route",
        update_session_billing_route
    ),
    code!(
        "persistence.sqlite.conversation._store.usage:update_session_billing_route.<locals>._do",
        update_session_billing_route_do
    ),
    code!(
        "persistence.sqlite.conversation._store.usage:update_token_counts",
        update_token_counts
    ),
    code!(
        "persistence.sqlite.conversation._store.usage:update_token_counts.<locals>.<lambda>",
        update_token_counts_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.usage:_update_token_counts_in_transaction",
        update_token_counts_in_transaction
    ),
    code!(
        "persistence.sqlite.conversation._store.usage:get_prompt_cache_clock",
        get_prompt_cache_clock
    ),
    code!(
        "persistence.sqlite.conversation._store.usage:prompt_cache_generation",
        prompt_cache_generation
    ),
    code!(
        "persistence.sqlite.conversation._store.usage:_record_model_usage",
        record_model_usage
    ),
    code!(
        "persistence.sqlite.conversation._store.usage:record_auxiliary_usage",
        record_auxiliary_usage
    ),
    code!(
        "persistence.sqlite.conversation._store.usage:record_auxiliary_usage.<locals>._write",
        record_auxiliary_usage_write
    ),
    code!(
        "persistence.sqlite.conversation._store.usage:auxiliary_usage_by_task",
        auxiliary_usage_by_task
    ),
    code!(
        "persistence.sqlite.conversation._store.usage:usage_totals",
        usage_totals
    ),
];
