//! `persistence.sqlite.conversation.usage_analytics` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation.usage_analytics:_scoped`
fn scoped(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let before = locals.take("before");
        let after = locals.take("after");
        let alias = locals.take("alias");
        let src = {
            let mut shown_1 = String::new();
            shown_1.push_str(" AND (");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str("source = ?");
            shown_1 += &shown(
                world,
                &world
                    .call(
                        &world
                            .look_up(
                                "persistence.sqlite.conversation.usage_analytics:_LOCAL_SURFACE",
                            )
                            .await?,
                        "format",
                        Args::default().with("a", alias.clone()),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        };
        Ok(Val::tuple([
            op(world, Op::Add, &before, &after).await?,
            op(
                world,
                Op::Add,
                &op(world, Op::Add, &before, &src).await?,
                &after,
            )
            .await?,
        ]))
    })
}

/// `persistence.sqlite.conversation.usage_analytics:_InsightQueries.__init__`
fn insight_queries_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let conn = locals.take("conn");
        let mut done_1 = block(async {
world.set(&this, "_has_assistant_calls_index", call(world, "builtins:bool", Args::new([world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM sqlite_master WHERE type='index' AND name=?"), Val::tuple([world.get(&this, "_MESSAGES_ASSISTANT_CALLS_INDEX").await?])])).await?, "fetchone", Args::default()).await?])).await?).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.look_up("sqlite3:Error").await?).await? {
                done_1 = block(async {
                    world
                        .set(&this, "_has_assistant_calls_index", Val::Bool(false))
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let mut base = Val::None;
        if !(world
            .is_true(&world.get(&this, "_has_assistant_calls_index").await?)
            .await?)
        {
            let strip = {
                let mut shown_3 = String::new();
                shown_3.push_str(" INDEXED BY ");
                shown_3 += &shown(
                    world,
                    &world.get(&this, "_MESSAGES_ASSISTANT_CALLS_INDEX").await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_3)
            };
            let mut suffix = Val::None;
            let mut each_4 = Each::of(world, &world.get(&this, "_PINNED").await?).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                base = thing_5;
                let mut each_6 =
                    Each::of(world, &Val::tuple([text("_ALL"), text("_WITH_SOURCE")])).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    suffix = thing_7;
                    call(
                        world,
                        "builtins:setattr",
                        Args::new([
                            this.clone(),
                            op(world, Op::Add, &base, &suffix).await?,
                            world
                                .call(
                                    &call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([
                                            this.clone(),
                                            op(world, Op::Add, &base, &suffix).await?,
                                        ]),
                                    )
                                    .await?,
                                    "replace",
                                    Args::new([strip.clone(), text("")]),
                                )
                                .await?,
                        ]),
                    )
                    .await?;
                }
            }
        }
        let mut done_8 = block(async {
            world
                .set(
                    &this,
                    "_local_surfaces",
                    Val::Bool({
                        let mut found_9 = false;
                        let mut each_11 = Each::of(
                            world,
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([text("PRAGMA table_info(sessions)")]),
                                )
                                .await?,
                        )
                        .await?;
                        'search_10: while let Some(thing_12) = each_11.next(world).await? {
                            let row = thing_12;
                            if equal(
                                world,
                                &item(world, &row, &Val::Int(1)).await?,
                                &text("created_source"),
                            )
                            .await?
                            {
                                found_9 = true;
                                break 'search_10;
                            }
                        }
                        found_9
                    }),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_13) = &done_8 {
            let error_13 = error_13.clone();
            if takes(world, &error_13, &world.look_up("sqlite3:Error").await?).await? {
                done_8 = block(async {
                    world
                        .set(&this, "_local_surfaces", Val::Bool(false))
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_8?;
        if !(world
            .is_true(&world.get(&this, "_local_surfaces").await?)
            .await?)
        {
            let mut alias = Val::None;
            let mut each_14 = Each::of(world, &world.get(&this, "_SOURCE_SCOPED").await?).await?;
            while let Some(thing_15) = each_14.next(world).await? {
                base = thing_15;
                let mut sql = call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        this.clone(),
                        op(world, Op::Add, &base, &text("_WITH_SOURCE")).await?,
                    ]),
                )
                .await?;
                let mut each_16 = Each::of(world, &Val::tuple([text(""), text("s.")])).await?;
                while let Some(thing_17) = each_16.next(world).await? {
                    alias = thing_17;
                    sql = world.call(&sql, "replace", Args::new([world.call(&world.look_up("persistence.sqlite.conversation.usage_analytics:_LOCAL_SURFACE").await?, "format", Args::default().with("a", alias.clone())).await?, text("")])).await?;
                }
                call(
                    world,
                    "builtins:setattr",
                    Args::new([
                        this.clone(),
                        op(world, Op::Add, &base, &text("_WITH_SOURCE")).await?,
                        sql.clone(),
                    ]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.usage_analytics:_InsightQueries._query`
fn insight_queries_query(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let conn = locals.take("conn");
        let base = locals.take("base");
        let cutoff = locals.take("cutoff");
        let source = locals.take("source");
        if !world.is_true(&source).await? {
            return world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([
                                        this.clone(),
                                        op(world, Op::Add, &base, &text("_ALL")).await?,
                                    ]),
                                )
                                .await?,
                                Val::tuple([cutoff.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchall",
                    Args::default(),
                )
                .await;
        }
        let params = if world
            .is_true(&world.get(&this, "_local_surfaces").await?)
            .await?
        {
            Val::tuple([cutoff.clone(), source.clone(), source.clone()])
        } else {
            Val::tuple([cutoff.clone(), source.clone()])
        };
        world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([
                                    this.clone(),
                                    op(world, Op::Add, &base, &text("_WITH_SOURCE")).await?,
                                ]),
                            )
                            .await?,
                            params.clone(),
                        ]),
                    )
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await
    })
}

/// `persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.__init__`
fn sqlite_usage_analytics_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = locals.take("store");
        world.set(&this, "_store", store.clone()).await?;
        world.set(&this, "_queries", Val::None).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics._insights`
fn sqlite_usage_analytics_insights(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let conn = locals.take("conn");
        let mut queries = world.get(&this, "_queries").await?;
        if queries.is_none()
            || !(world
                .is_true(&world.get(&queries, "_has_assistant_calls_index").await?)
                .await?
                && world
                    .is_true(&world.get(&queries, "_local_surfaces").await?)
                    .await?)
        {
            let value_1 = call(
                world,
                "persistence.sqlite.conversation.usage_analytics:_InsightQueries",
                Args::new([conn.clone()]),
            )
            .await?;
            queries = value_1.clone();
            world.set(&this, "_queries", value_1.clone()).await?;
        }
        Ok(queries.clone())
    })
}

/// `persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics._insight_wait`
fn sqlite_usage_analytics_insight_wait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        Ok(
            if world
                .is_true(&world.get(&holder, "read_only").await?)
                .await?
            {
                world.get(&holder, "_read_busy_timeout_s").await?
            } else {
                Val::Float(1.0)
            },
        )
    })
}

/// `persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics._insight_rows`
fn sqlite_usage_analytics_insight_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let base = locals.take("base");
        let started_since = locals.take("started_since");
        let source = locals.take("source");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.usage_analytics:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world
                .call(
                    &holder,
                    "_read_ctx_with_timeout",
                    Args::new([world
                        .call(&this, "_insight_wait", Args::new([holder.clone()]))
                        .await?]),
                )
                .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let conn = entered_5;
                return Ok(Flow::Return(list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(
                        world,
                        &world
                            .call(
                                &world
                                    .call(&this, "_insights", Args::new([conn.clone()]))
                                    .await?,
                                "_query",
                                Args::new([
                                    conn.clone(),
                                    base.clone(),
                                    started_since.clone(),
                                    source.clone(),
                                ]),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let row = thing_8;
                        all_6.push(call(world, "builtins:dict", Args::new([row.clone()])).await?);
                    }
                    all_6
                })));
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

/// `persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.daily_usage`
fn sqlite_usage_analytics_daily_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let started_after = locals.take("started_after");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.usage_analytics:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
return Ok(Flow::Return(list({ let mut all_6 = Vec::new();
let mut each_7 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("\n            SELECT date(started_at, 'unixepoch', 'localtime') as day,\n                   SUM(input_tokens) as input_tokens,\n                   SUM(output_tokens) as output_tokens,\n                   SUM(cache_read_tokens) as cache_read_tokens,\n                   SUM(reasoning_tokens) as reasoning_tokens,\n                   COALESCE(SUM(estimated_cost_usd), 0) as estimated_cost,\n                   COALESCE(SUM(actual_cost_usd), 0) as actual_cost,\n                   COUNT(*) as sessions,\n                   SUM(COALESCE(api_call_count, 0)) as api_calls\n            FROM sessions WHERE started_at > ?\n            GROUP BY day ORDER BY day\n        "), Val::tuple([started_after.clone()])])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_8) = each_7.next(world).await? {
let r = thing_8;
all_6.push(call(world, "builtins:dict", Args::new([r.clone()])).await?);
}
all_6 })));
}).await;
match leave(world, &scope_3, done_4).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.session_usage_by_model`
fn sqlite_usage_analytics_session_usage_by_model(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let started_after = locals.take("started_after");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.usage_analytics:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
return Ok(Flow::Return(list({ let mut all_6 = Vec::new();
let mut each_7 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("\n            SELECT model,\n                   SUM(input_tokens) as input_tokens,\n                   SUM(output_tokens) as output_tokens,\n                   COALESCE(SUM(estimated_cost_usd), 0) as estimated_cost,\n                   COUNT(*) as sessions,\n                   SUM(COALESCE(api_call_count, 0)) as api_calls\n            FROM sessions WHERE started_at > ? AND model IS NOT NULL\n            GROUP BY model ORDER BY SUM(input_tokens) + SUM(output_tokens) DESC\n        "), Val::tuple([started_after.clone()])])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_8) = each_7.next(world).await? {
let r = thing_8;
all_6.push(call(world, "builtins:dict", Args::new([r.clone()])).await?);
}
all_6 })));
}).await;
match leave(world, &scope_3, done_4).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.session_usage_totals`
fn sqlite_usage_analytics_session_usage_totals(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let started_after = locals.take("started_after");
        let model_rows_only = locals.take("model_rows_only");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.usage_analytics:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
if !world.is_true(&model_rows_only).await? {
return Ok(Flow::Return(call(world, "builtins:dict", Args::new([world.call(&world.call(&conn, "execute", Args::new([text("\n            SELECT SUM(input_tokens) as total_input,\n                   SUM(output_tokens) as total_output,\n                   SUM(cache_read_tokens) as total_cache_read,\n                   SUM(reasoning_tokens) as total_reasoning,\n                   COALESCE(SUM(estimated_cost_usd), 0) as total_estimated_cost,\n                   COALESCE(SUM(actual_cost_usd), 0) as total_actual_cost,\n                   COUNT(*) as total_sessions,\n                   SUM(COALESCE(api_call_count, 0)) as total_api_calls\n            FROM sessions WHERE started_at > ?\n        "), Val::tuple([started_after.clone()])])).await?, "fetchone", Args::default()).await?])).await?));
}
return Ok(Flow::Return(call(world, "builtins:dict", Args::new([world.call(&world.call(&conn, "execute", Args::new([text("\n            SELECT SUM(input_tokens) as total_input,\n                   SUM(output_tokens) as total_output,\n                   SUM(cache_read_tokens) as total_cache_read,\n                   SUM(reasoning_tokens) as total_reasoning,\n                   COALESCE(SUM(estimated_cost_usd), 0) as total_estimated_cost,\n                   COALESCE(SUM(actual_cost_usd), 0) as total_actual_cost,\n                   COUNT(*) as total_sessions,\n                   SUM(COALESCE(api_call_count, 0)) as total_api_calls\n            FROM sessions WHERE started_at > ? AND model IS NOT NULL AND model != ''\n        "), Val::tuple([started_after.clone()])])).await?, "fetchone", Args::default()).await?])).await?));
}).await;
match leave(world, &scope_3, done_4).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.session_usage_by_route`
fn sqlite_usage_analytics_session_usage_by_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let started_after = locals.take("started_after");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.usage_analytics:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
return Ok(Flow::Return(list({ let mut all_6 = Vec::new();
let mut each_7 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("\n                SELECT model,\n                       billing_provider,\n                       SUM(input_tokens) as input_tokens,\n                       SUM(output_tokens) as output_tokens,\n                       SUM(cache_read_tokens) as cache_read_tokens,\n                       SUM(reasoning_tokens) as reasoning_tokens,\n                       COALESCE(SUM(estimated_cost_usd), 0) as estimated_cost,\n                       COALESCE(SUM(actual_cost_usd), 0) as actual_cost,\n                       COUNT(*) as sessions,\n                       SUM(COALESCE(api_call_count, 0)) as api_calls,\n                       SUM(tool_call_count) as tool_calls,\n                       MAX(started_at) as last_used_at,\n                       AVG(input_tokens + output_tokens) as avg_tokens_per_session\n                FROM sessions WHERE started_at > ? AND model IS NOT NULL AND model != ''\n                GROUP BY model, billing_provider\n                ORDER BY SUM(input_tokens) + SUM(output_tokens) DESC\n            "), Val::tuple([started_after.clone()])])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_8) = each_7.next(world).await? {
let r = thing_8;
all_6.push(call(world, "builtins:dict", Args::new([r.clone()])).await?);
}
all_6 })));
}).await;
match leave(world, &scope_3, done_4).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.session_tool_calls_by_route`
fn sqlite_usage_analytics_session_tool_calls_by_route(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let started_after = locals.take("started_after");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.usage_analytics:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
return Ok(Flow::Return(list({ let mut all_6 = Vec::new();
let mut each_7 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("\n        SELECT model, billing_provider, SUM(COALESCE(tool_call_count, 0)) as tool_calls\n        FROM sessions WHERE started_at > ? AND model IS NOT NULL AND model != ''\n        GROUP BY model, billing_provider\n    "), Val::tuple([started_after.clone()])])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_8) = each_7.next(world).await? {
let r = thing_8;
all_6.push(call(world, "builtins:dict", Args::new([r.clone()])).await?);
}
all_6 })));
}).await;
match leave(world, &scope_3, done_4).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.call_usage_by_route`
fn sqlite_usage_analytics_call_usage_by_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let started_after = locals.take("started_after");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.usage_analytics:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
let mut done_6 = block(async {
let cur = world.call(&conn, "execute", Args::new([text("\n                SELECT u.model,\n                       u.billing_provider,\n                       SUM(u.input_tokens) as input_tokens,\n                       SUM(u.output_tokens) as output_tokens,\n                       SUM(u.cache_read_tokens) as cache_read_tokens,\n                       SUM(u.reasoning_tokens) as reasoning_tokens,\n                       COALESCE(SUM(u.estimated_cost_usd), 0) as estimated_cost,\n                       COALESCE(SUM(u.actual_cost_usd), 0) as actual_cost,\n                       COUNT(DISTINCT u.session_id) as sessions,\n                       SUM(COALESCE(u.api_call_count, 0)) as api_calls,\n                       MAX(u.last_seen) as last_used_at,\n                       AVG(u.input_tokens + u.output_tokens) as avg_tokens_per_session\n                FROM session_model_usage u\n                JOIN sessions s ON s.id = u.session_id\n                WHERE s.started_at > ? AND u.model IS NOT NULL AND u.model != ''\n                      AND u.task = ''\n                GROUP BY u.model, u.billing_provider\n                ORDER BY SUM(u.input_tokens) + SUM(u.output_tokens) DESC\n            "), Val::tuple([started_after.clone()])])).await?;
return Ok(Flow::Return(list({ let mut all_7 = Vec::new();
let mut each_8 = Each::of(world, &world.call(&cur, "fetchall", Args::default()).await?).await?;
while let Some(thing_9) = each_8.next(world).await? {
let r = thing_9;
all_7.push(call(world, "builtins:dict", Args::new([r.clone()])).await?);
}
all_7 })));
}).await;
if let Err(error_10) = &done_6 {
let error_10 = error_10.clone();
if takes(world, &error_10, &world.look_up("sqlite3:OperationalError").await?).await? {
let exc = Val::from(error_10.clone());
done_6 = block(async {
if !(world.is_true(&call(world, "persistence.sqlite.conversation.usage_analytics:schema_not_built", Args::new([exc.clone()])).await?).await?) {
return Err(error_10.clone());
}
return Ok(Flow::Return(list(vec![])));
}).await;
}
}
match done_6? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
match leave(world, &scope_3, done_4).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.auxiliary_usage_by_model_task`
fn sqlite_usage_analytics_auxiliary_usage_by_model_task(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let started_after = locals.take("started_after");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.usage_analytics:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
let mut done_6 = block(async {
let cur = world.call(&conn, "execute", Args::new([text("\n            SELECT u.model,\n                   u.task,\n                   u.billing_provider,\n                   SUM(u.input_tokens) as input_tokens,\n                   SUM(u.output_tokens) as output_tokens,\n                   SUM(u.cache_read_tokens) as cache_read_tokens,\n                   SUM(u.reasoning_tokens) as reasoning_tokens,\n                   COALESCE(SUM(u.estimated_cost_usd), 0) as estimated_cost,\n                   COUNT(DISTINCT u.session_id) as sessions,\n                   SUM(COALESCE(u.api_call_count, 0)) as api_calls,\n                   MAX(u.last_seen) as last_used_at\n            FROM session_model_usage u\n            JOIN sessions s ON s.id = u.session_id\n            WHERE s.started_at > ? AND u.task != ''\n            GROUP BY u.model, u.task, u.billing_provider\n            ORDER BY SUM(u.input_tokens) + SUM(u.output_tokens) DESC\n        "), Val::tuple([started_after.clone()])])).await?;
return Ok(Flow::Return(list({ let mut all_7 = Vec::new();
let mut each_8 = Each::of(world, &world.call(&cur, "fetchall", Args::default()).await?).await?;
while let Some(thing_9) = each_8.next(world).await? {
let r = thing_9;
all_7.push(call(world, "builtins:dict", Args::new([r.clone()])).await?);
}
all_7 })));
}).await;
if let Err(error_10) = &done_6 {
let error_10 = error_10.clone();
if takes(world, &error_10, &world.look_up("sqlite3:OperationalError").await?).await? {
let exc = Val::from(error_10.clone());
done_6 = block(async {
if !(world.is_true(&call(world, "persistence.sqlite.conversation.usage_analytics:schema_not_built", Args::new([exc.clone()])).await?).await?) {
return Err(error_10.clone());
}
return Ok(Flow::Return(list(vec![])));
}).await;
}
}
match done_6? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
match leave(world, &scope_3, done_4).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.insight_sessions`
fn sqlite_usage_analytics_insight_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let started_since = locals.take("started_since");
        let source = locals.take("source");
        world
            .call(
                &this,
                "_insight_rows",
                Args::new([text("_GET_SESSIONS"), started_since.clone(), source.clone()]),
            )
            .await
    })
}

/// `persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.insight_tool_result_counts`
fn sqlite_usage_analytics_insight_tool_result_counts(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let started_since = locals.take("started_since");
        let source = locals.take("source");
        world
            .call(
                &this,
                "_insight_rows",
                Args::new([
                    text("_GET_TOOL_NAMES"),
                    started_since.clone(),
                    source.clone(),
                ]),
            )
            .await
    })
}

/// `persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.insight_tool_call_payloads`
fn sqlite_usage_analytics_insight_tool_call_payloads(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let started_since = locals.take("started_since");
        let source = locals.take("source");
        world
            .call(
                &this,
                "_insight_rows",
                Args::new([
                    text("_GET_TOOL_CALLS"),
                    started_since.clone(),
                    source.clone(),
                ]),
            )
            .await
    })
}

/// `persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.insight_skill_call_payloads`
fn sqlite_usage_analytics_insight_skill_call_payloads(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let started_since = locals.take("started_since");
        let source = locals.take("source");
        world
            .call(
                &this,
                "_insight_rows",
                Args::new([
                    text("_GET_SKILL_CALLS"),
                    started_since.clone(),
                    source.clone(),
                ]),
            )
            .await
    })
}

/// `persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.insight_message_stats`
fn sqlite_usage_analytics_insight_message_stats(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let started_since = locals.take("started_since");
        let source = locals.take("source");
        item(
            world,
            &world
                .call(
                    &this,
                    "_insight_rows",
                    Args::new([
                        text("_GET_MESSAGE_STATS"),
                        started_since.clone(),
                        source.clone(),
                    ]),
                )
                .await?,
            &Val::Int(0),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.insight_model_usage`
fn sqlite_usage_analytics_insight_model_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let started_since = locals.take("started_since");
        let source = locals.take("source");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.usage_analytics:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&holder, "_read_ctx_with_timeout", Args::new([world.call(&this, "_insight_wait", Args::new([holder.clone()])).await?])).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
let mut done_6 = block(async {
return Ok(Flow::Return(list({ let mut all_7 = Vec::new();
let mut each_8 = Each::of(world, &world.call(&world.call(&this, "_insights", Args::new([conn.clone()])).await?, "_query", Args::new([conn.clone(), text("_GET_MODEL_USAGE"), started_since.clone(), source.clone()])).await?).await?;
while let Some(thing_9) = each_8.next(world).await? {
let row = thing_9;
all_7.push(call(world, "builtins:dict", Args::new([row.clone()])).await?);
}
all_7 })));
}).await;
if let Err(error_10) = &done_6 {
let error_10 = error_10.clone();
if takes(world, &error_10, &world.look_up("sqlite3:OperationalError").await?).await? {
let exc = Val::from(error_10.clone());
done_6 = block(async {
if !(world.is_true(&call(world, "persistence.sqlite.conversation.usage_analytics:schema_not_built", Args::new([exc.clone()])).await?).await?) {
return Err(error_10.clone());
}
return Ok(Flow::Return(list(vec![])));
}).await;
}
}
match done_6? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
match leave(world, &scope_3, done_4).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation.usage_analytics:_scoped",
        scoped
    ),
    code!(
        "persistence.sqlite.conversation.usage_analytics:_InsightQueries.__init__",
        insight_queries_init
    ),
    code!(
        "persistence.sqlite.conversation.usage_analytics:_InsightQueries._query",
        insight_queries_query
    ),
    code!(
        "persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.__init__",
        sqlite_usage_analytics_init
    ),
    code!(
        "persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics._insights",
        sqlite_usage_analytics_insights
    ),
    code!(
        "persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics._insight_wait",
        sqlite_usage_analytics_insight_wait
    ),
    code!(
        "persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics._insight_rows",
        sqlite_usage_analytics_insight_rows
    ),
    code!(
        "persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.daily_usage",
        sqlite_usage_analytics_daily_usage
    ),
    code!(
        "persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.session_usage_by_model",
        sqlite_usage_analytics_session_usage_by_model
    ),
    code!(
        "persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.session_usage_totals",
        sqlite_usage_analytics_session_usage_totals
    ),
    code!(
        "persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.session_usage_by_route",
        sqlite_usage_analytics_session_usage_by_route
    ),
    code!(
        "persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.session_tool_calls_by_route",
        sqlite_usage_analytics_session_tool_calls_by_route
    ),
    code!(
        "persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.call_usage_by_route",
        sqlite_usage_analytics_call_usage_by_route
    ),
    code!(
        "persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.auxiliary_usage_by_model_task",
        sqlite_usage_analytics_auxiliary_usage_by_model_task
    ),
    code!(
        "persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.insight_sessions",
        sqlite_usage_analytics_insight_sessions
    ),
    code!(
        "persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.insight_tool_result_counts",
        sqlite_usage_analytics_insight_tool_result_counts
    ),
    code!(
        "persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.insight_tool_call_payloads",
        sqlite_usage_analytics_insight_tool_call_payloads
    ),
    code!(
        "persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.insight_skill_call_payloads",
        sqlite_usage_analytics_insight_skill_call_payloads
    ),
    code!(
        "persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.insight_message_stats",
        sqlite_usage_analytics_insight_message_stats
    ),
    code!(
        "persistence.sqlite.conversation.usage_analytics:SQLiteUsageAnalytics.insight_model_usage",
        sqlite_usage_analytics_insight_model_usage
    ),
];
