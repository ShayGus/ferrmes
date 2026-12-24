//! `agent.insights` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.insights:_fmt_est_cost`
fn fmt_est_cost(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let est_cost = locals.take("est_cost");
        call(
            world,
            "agent.insights:format_cost_label",
            Args::new([call(
                world,
                "agent.insights:Decimal",
                Args::new([call(world, "builtins:str", Args::new([est_cost.clone()])).await?]),
            )
            .await?]),
        )
        .await
    })
}

/// `agent.insights:_estimate_cost`
fn estimate_cost(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_or_model = locals.take("session_or_model");
        let input_tokens = locals.take("input_tokens");
        let output_tokens = locals.take("output_tokens");
        let cache_read_tokens = locals.take("cache_read_tokens");
        let cache_write_tokens = locals.take("cache_write_tokens");
        let mut provider = locals.take("provider");
        let mut base_url = locals.take("base_url");
        let mut model = Val::None;
        let mut usage = Val::None;
        if world
            .is_instance(&session_or_model, &world.name("builtins:dict")?)
            .await?
        {
            let s = session_or_model.clone();
            model = {
                let first_1 = world.call(&s, "get", Args::new([text("model")])).await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            };
            usage = call(
                world,
                "agent.insights:CanonicalUsage",
                Args::default()
                    .all_named(
                        &{
                            let new_2 = NewDict::default();
                            let mut each_3 = Each::of(
                                world,
                                &world.look_up("agent.insights:_TOKEN_KEYS").await?,
                            )
                            .await?;
                            while let Some(thing_4) = each_3.next(world).await? {
                                let k = thing_4;
                                new_2.put(k.clone(), {
                                    let first_5 =
                                        world.call(&s, "get", Args::new([k.clone()])).await?;
                                    if world.is_true(&first_5).await? {
                                        first_5
                                    } else {
                                        Val::Int(0)
                                    }
                                });
                            }
                            new_2.done()
                        },
                        world,
                    )
                    .await?,
            )
            .await?;
            let [part_6, part_7] = unpack(
                world,
                &Val::tuple([
                    world
                        .call(&s, "get", Args::new([text("billing_provider")]))
                        .await?,
                    world
                        .call(&s, "get", Args::new([text("billing_base_url")]))
                        .await?,
                ]),
            )
            .await?;
            provider = part_6;
            base_url = part_7;
        } else {
            model = {
                let first_8 = session_or_model.clone();
                if world.is_true(&first_8).await? {
                    first_8
                } else {
                    text("")
                }
            };
            usage = call(
                world,
                "agent.insights:CanonicalUsage",
                Args::new([
                    input_tokens.clone(),
                    output_tokens.clone(),
                    cache_read_tokens.clone(),
                    cache_write_tokens.clone(),
                ]),
            )
            .await?;
        }
        let result = call(
            world,
            "agent.insights:estimate_usage_cost",
            Args::new([model.clone(), usage.clone()])
                .with("provider", provider.clone())
                .with("base_url", base_url.clone()),
        )
        .await?;
        Ok(Val::tuple([
            call(
                world,
                "builtins:float",
                Args::new([{
                    let first_9 = world.get(&result, "amount_usd").await?;
                    if world.is_true(&first_9).await? {
                        first_9
                    } else {
                        Val::Float(0.0)
                    }
                }]),
            )
            .await?,
            world.get(&result, "status").await?,
        ]))
    })
}

/// `agent.insights:_bar_chart`
fn bar_chart(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let values = locals.take("values");
        let max_width = locals.take("max_width");
        let peak = if world.is_true(&values).await? {
            call(world, "builtins:max", Args::new([values.clone()])).await?
        } else {
            Val::Int(1)
        };
        Ok(if equal(world, &peak, &Val::Int(0)).await? {
            list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &values).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let _unused = thing_3;
                    all_1.push(text(""));
                }
                all_1
            })
        } else {
            list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &values).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let v = thing_6;
                    all_4.push(
                        if ordered(world, &v, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                            op(
                                world,
                                Op::Mul,
                                &text("█"),
                                &call(
                                    world,
                                    "builtins:max",
                                    Args::new([
                                        Val::Int(1),
                                        call(
                                            world,
                                            "builtins:int",
                                            Args::new([op(
                                                world,
                                                Op::Mul,
                                                &op(world, Op::Div, &v, &peak).await?,
                                                &max_width,
                                            )
                                            .await?]),
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?,
                            )
                            .await?
                        } else {
                            text("")
                        },
                    );
                }
                all_4
            })
        })
    })
}

/// `agent.insights:_short_model`
fn short_model(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model = locals.take("model");
        item(
            world,
            &world
                .call(
                    &{
                        let first_1 = model.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("unknown")
                        }
                    },
                    "split",
                    Args::new([text("/")]),
                )
                .await?,
            &Val::Int(-1),
        )
        .await
    })
}

/// `agent.insights:_parse_json`
fn parse_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut raw = locals.take("raw");
        let kind = locals.take("kind");
        let mut done_1 = block(async {
            if world
                .is_instance(&raw, &world.name("builtins:str")?)
                .await?
            {
                raw = call(world, "json:loads", Args::new([raw.clone()])).await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.look_up("json:JSONDecodeError").await?,
                    world.name("builtins:TypeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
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
        Ok(if world.is_instance(&raw, &kind).await? {
            raw.clone()
        } else {
            Val::None
        })
    })
}

/// `agent.insights:_iter_functions`
fn iter_functions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw_calls = locals.take("raw_calls");
        let mut each_1 = Each::of(world, &{
            let first_3 = call(
                world,
                "agent.insights:_parse_json",
                Args::new([raw_calls.clone(), world.name("builtins:list")?]),
            )
            .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                list(vec![])
            }
        })
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let call_ = thing_2;
            if world
                .is_instance(&call_, &world.name("builtins:dict")?)
                .await?
            {
                locals
                    .give(
                        world
                            .call(
                                &call_,
                                "get",
                                Args::new([text("function"), NewDict::default().done()]),
                            )
                            .await?,
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `agent.insights:_hour12`
fn hour12(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hr = locals.take("hr");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &{
                    let first_2 = op(world, Op::Mod, &hr, &Val::Int(12)).await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        Val::Int(12)
                    }
                },
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &if ordered(world, &hr, &Val::Int(12), std::cmp::Ordering::is_lt).await? {
                    text("AM")
                } else {
                    text("PM")
                },
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        })
    })
}

/// `agent.insights:_day`
fn day(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut ts = locals.take("ts");
        Ok(
            if world.is_true(&ts).await?
                && world
                    .is_true(&{
                        ts = call(
                            world,
                            "agent.insights:coerce_epoch",
                            Args::new([ts.clone()]),
                        )
                        .await?;
                        ts.clone()
                    })
                    .await?
            {
                call(
                    world,
                    "agent.insights:safe_strftime",
                    Args::new([
                        world
                            .call(
                                &world.look_up("agent.insights:datetime").await?,
                                "fromtimestamp",
                                Args::new([ts.clone()]),
                            )
                            .await?,
                        text("%b %d"),
                    ]),
                )
                .await?
            } else {
                text("?")
            },
        )
    })
}

/// `agent.insights:InsightsEngine.__init__`
fn insights_engine_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let db = locals.take("db");
        let persistence = locals.take("persistence");
        world.set(&this, "db", db.clone()).await?;
        world.set(&this, "persistence", persistence.clone()).await?;
        Ok(Val::None)
    })
}

/// `agent.insights:InsightsEngine._analytics`
fn insights_engine_analytics(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !world.get(&this, "persistence").await?.is_none() {
            locals
                .give(world.get(&this, "persistence.usage_analytics").await?)
                .await?;
            return Ok(Val::None);
        }
        let open_persistence_reader = world
            .look_up("persistence_assembly:open_persistence_reader")
            .await?;
        let scope_1 = world
            .call(
                &open_persistence_reader,
                "__call__",
                Args::new([call(
                    world,
                    "agent.insights:Path",
                    Args::new([world.get(&this, "db.db_path").await?]),
                )
                .await?]),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let reader = entered_3;
            locals
                .give(world.get(&reader, "usage_analytics").await?)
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

/// `agent.insights:InsightsEngine.generate`
fn insights_engine_generate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let days = locals.take("days");
        let source = locals.take("source");
        let cutoff = op(
            world,
            Op::Sub,
            &call(world, "time:time", Args::default()).await?,
            &op(world, Op::Mul, &days, &Val::Int(86_400)).await?,
        )
        .await?;
        let writer_interface = world
            .look_up("agent.agent_init_session:writer_interface")
            .await?;
        let store = world
            .call(
                &writer_interface,
                "__call__",
                Args::new([
                    world.get(&this, "persistence").await?,
                    world.get(&this, "db").await?,
                ]),
            )
            .await?;
        let flush = if !store.is_none() {
            world.get(&store, "usage.flush_usage").await?
        } else {
            call(
                world,
                "builtins:getattr",
                Args::new([
                    world.get(&this, "db").await?,
                    text("flush_token_counts"),
                    Val::None,
                ]),
            )
            .await?
        };
        if world
            .is_true(&call(world, "builtins:callable", Args::new([flush.clone()])).await?)
            .await?
        {
            world.call(&flush, "__call__", Args::default()).await?;
        }
        let sessions = world
            .call(
                &this,
                "_get_sessions",
                Args::new([cutoff.clone(), source.clone()]),
            )
            .await?;
        let tool_usage = world
            .call(
                &this,
                "_get_tool_usage",
                Args::new([cutoff.clone(), source.clone()]),
            )
            .await?;
        let skill_usage = world
            .call(
                &this,
                "_get_skill_usage",
                Args::new([cutoff.clone(), source.clone()]),
            )
            .await?;
        let message_stats = world
            .call(
                &this,
                "_get_message_stats",
                Args::new([cutoff.clone(), source.clone()]),
            )
            .await?;
        if !world.is_true(&sessions).await? {
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(text("days"), days.clone());
                new_1.put(text("source_filter"), source.clone());
                new_1.put(text("empty"), Val::Bool(true));
                new_1.put(text("overview"), NewDict::default().done());
                new_1.put(text("models"), list(vec![]));
                new_1.put(text("platforms"), list(vec![]));
                new_1.put(text("tools"), list(vec![]));
                new_1.put(
                    text("skills"),
                    world
                        .call(&this, "_compute_skill_breakdown", Args::new([list(vec![])]))
                        .await?,
                );
                new_1.put(text("activity"), NewDict::default().done());
                new_1.put(text("top_sessions"), list(vec![]));
                new_1.done()
            });
        }
        let models = world
            .call(
                &this,
                "_compute_model_breakdown",
                Args::new([sessions.clone(), cutoff.clone(), source.clone()]),
            )
            .await?;
        Ok({
            let new_2 = NewDict::default();
            new_2.put(text("days"), days.clone());
            new_2.put(text("source_filter"), source.clone());
            new_2.put(text("empty"), Val::Bool(false));
            new_2.put(
                text("generated_at"),
                call(world, "time:time", Args::default()).await?,
            );
            new_2.put(
                text("overview"),
                world
                    .call(
                        &this,
                        "_compute_overview",
                        Args::new([sessions.clone(), message_stats.clone(), models.clone()]),
                    )
                    .await?,
            );
            new_2.put(text("models"), models.clone());
            new_2.put(
                text("platforms"),
                world
                    .call(
                        &this,
                        "_compute_platform_breakdown",
                        Args::new([sessions.clone()]),
                    )
                    .await?,
            );
            new_2.put(
                text("tools"),
                world
                    .call(
                        &this,
                        "_compute_tool_breakdown",
                        Args::new([tool_usage.clone()]),
                    )
                    .await?,
            );
            new_2.put(
                text("skills"),
                world
                    .call(
                        &this,
                        "_compute_skill_breakdown",
                        Args::new([skill_usage.clone()]),
                    )
                    .await?,
            );
            new_2.put(
                text("activity"),
                world
                    .call(
                        &this,
                        "_compute_activity_patterns",
                        Args::new([sessions.clone()]),
                    )
                    .await?,
            );
            new_2.put(
                text("top_sessions"),
                world
                    .call(
                        &this,
                        "_compute_top_sessions",
                        Args::new([sessions.clone()]),
                    )
                    .await?,
            );
            new_2.done()
        })
    })
}

/// `agent.insights:InsightsEngine.get_usage_breakdown`
fn insights_engine_get_usage_breakdown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let days = locals.take("days");
        let source = locals.take("source");
        let cutoff = op(
            world,
            Op::Sub,
            &call(world, "time:time", Args::default()).await?,
            &op(world, Op::Mul, &days, &Val::Int(86_400)).await?,
        )
        .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("tools"),
                world
                    .call(
                        &this,
                        "_compute_tool_breakdown",
                        Args::new([world
                            .call(
                                &this,
                                "_get_tool_usage",
                                Args::new([cutoff.clone(), source.clone()]),
                            )
                            .await?]),
                    )
                    .await?,
            );
            new_1.put(
                text("skills"),
                world
                    .call(
                        &this,
                        "_compute_skill_breakdown",
                        Args::new([world
                            .call(
                                &this,
                                "_get_skill_usage",
                                Args::new([cutoff.clone(), source.clone()]),
                            )
                            .await?]),
                    )
                    .await?,
            );
            new_1.done()
        })
    })
}

/// `agent.insights:InsightsEngine._get_sessions`
fn insights_engine_get_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let cutoff = locals.take("cutoff");
        let source = locals.take("source");
        let mut rows = Val::None;
        let scope_1 = world.call(&this, "_analytics", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let analytics = entered_3;
            rows = world
                .call(
                    &analytics,
                    "insight_sessions",
                    Args::default()
                        .with("started_since", cutoff.clone())
                        .with("source", source.clone()),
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
        let mut col = Val::None;
        let mut each_4 = Each::of(world, &rows).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let row = thing_5;
            let mut each_6 =
                Each::of(world, &Val::tuple([text("started_at"), text("ended_at")])).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                col = thing_7;
                put_item(
                    world,
                    &row,
                    &col,
                    call(
                        world,
                        "agent.insights:coerce_epoch",
                        Args::new([world.call(&row, "get", Args::new([col.clone()])).await?])
                            .with(
                                "session_id",
                                world.call(&row, "get", Args::new([text("id")])).await?,
                            )
                            .with("field", col.clone()),
                    )
                    .await?,
                )
                .await?;
            }
        }
        Ok(rows.clone())
    })
}

/// `agent.insights:InsightsEngine._get_tool_usage`
fn insights_engine_get_tool_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let cutoff = locals.take("cutoff");
        let source = locals.take("source");
        let mut tool_names = Val::None;
        let mut tool_calls = Val::None;
        let scope_1 = world.call(&this, "_analytics", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let analytics = entered_3;
            tool_names = world
                .call(
                    &analytics,
                    "insight_tool_result_counts",
                    Args::default()
                        .with("started_since", cutoff.clone())
                        .with("source", source.clone()),
                )
                .await?;
            tool_calls = world
                .call(
                    &analytics,
                    "insight_tool_call_payloads",
                    Args::default()
                        .with("started_since", cutoff.clone())
                        .with("source", source.clone()),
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
        let by_session_tool = call(world, "agent.insights:Counter", Args::default()).await?;
        let mut row = Val::None;
        let mut each_4 = Each::of(world, &tool_names).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            row = thing_5;
            let own_6 = by_session_tool.clone();
            let index_7 = Val::tuple([
                item(world, &row, &text("session_id")).await?,
                item(world, &row, &text("tool_name")).await?,
            ]);
            let new = change(
                world,
                Op::Add,
                &item(world, &own_6, &index_7).await?,
                &item(world, &row, &text("count")).await?,
            )
            .await?;
            put_item(world, &own_6, &index_7, new).await?;
        }
        let calls_by_session_tool = call(world, "agent.insights:Counter", Args::default()).await?;
        let mut names = Val::None;
        let mut each_8 = Each::of(world, &tool_calls).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            row = thing_9;
            let mut done_10 = block(async {
                names = call(
                    world,
                    "builtins:filter",
                    Args::new([
                        Val::None,
                        list({
                            let mut all_11 = Vec::new();
                            let mut each_12 = Each::of(
                                world,
                                &call(
                                    world,
                                    "agent.insights:_iter_functions",
                                    Args::new([item(world, &row, &text("tool_calls")).await?]),
                                )
                                .await?,
                            )
                            .await?;
                            while let Some(thing_13) = each_12.next(world).await? {
                                let fn_ = thing_13;
                                all_11.push(
                                    world.call(&fn_, "get", Args::new([text("name")])).await?,
                                );
                            }
                            all_11
                        }),
                    ]),
                )
                .await?;
                world
                    .call(
                        &calls_by_session_tool,
                        "update",
                        Args::new([list({
                            let mut all_14 = Vec::new();
                            let mut each_15 = Each::of(world, &names).await?;
                            while let Some(thing_16) = each_15.next(world).await? {
                                let name = thing_16;
                                all_14.push(Val::tuple([
                                    item(world, &row, &text("session_id")).await?,
                                    name.clone(),
                                ]));
                            }
                            all_14
                        })]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_17) = &done_10 {
                let error_17 = error_17.clone();
                if takes(
                    world,
                    &error_17,
                    &Val::tuple([
                        world.name("builtins:TypeError")?,
                        world.name("builtins:AttributeError")?,
                    ]),
                )
                .await?
                {
                    done_10 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_10? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        let tool_counts = call(world, "agent.insights:Counter", Args::default()).await?;
        let mut each_18 = Each::of(
            world,
            &op(
                world,
                Op::Or,
                &call(world, "builtins:set", Args::new([by_session_tool.clone()])).await?,
                &call(
                    world,
                    "builtins:set",
                    Args::new([calls_by_session_tool.clone()]),
                )
                .await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_19) = each_18.next(world).await? {
            let key = thing_19;
            let own_20 = tool_counts.clone();
            let index_21 = item(world, &key, &Val::Int(1)).await?;
            let new = change(
                world,
                Op::Add,
                &item(world, &own_20, &index_21).await?,
                &call(
                    world,
                    "builtins:max",
                    Args::new([
                        world
                            .call(
                                &by_session_tool,
                                "get",
                                Args::new([key.clone(), Val::Int(0)]),
                            )
                            .await?,
                        world
                            .call(
                                &calls_by_session_tool,
                                "get",
                                Args::new([key.clone(), Val::Int(0)]),
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await?;
            put_item(world, &own_20, &index_21, new).await?;
        }
        Ok(list({
            let mut all_22 = Vec::new();
            let mut each_23 = Each::of(
                world,
                &world
                    .call(&tool_counts, "most_common", Args::default())
                    .await?,
            )
            .await?;
            while let Some(thing_24) = each_23.next(world).await? {
                let [part_25, part_26] = unpack(world, &thing_24).await?;
                let name = part_25;
                let count = part_26;
                all_22.push({
                    let new_27 = NewDict::default();
                    new_27.put(text("tool_name"), name.clone());
                    new_27.put(text("count"), count.clone());
                    new_27.done()
                });
            }
            all_22
        }))
    })
}

/// `agent.insights:InsightsEngine._get_skill_usage`
fn insights_engine_get_skill_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let cutoff = locals.take("cutoff");
        let source = locals.take("source");
        let skill_counts = NewDict::default().done();
        let mut rows = Val::None;
        let scope_1 = world.call(&this, "_analytics", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let analytics = entered_3;
            rows = world
                .call(
                    &analytics,
                    "insight_skill_call_payloads",
                    Args::default()
                        .with("started_since", cutoff.clone())
                        .with("source", source.clone()),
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
        let mut func = Val::None;
        let mut tool_name = Val::None;
        let mut skill_name = Val::None;
        let mut entry = Val::None;
        let mut each_4 = Each::of(world, &rows).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let row = thing_5;
            let timestamp = item(world, &row, &text("timestamp")).await?;
            let mut each_6 = Each::of(
                world,
                &call(
                    world,
                    "agent.insights:_iter_functions",
                    Args::new([item(world, &row, &text("tool_calls")).await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                func = thing_7;
                tool_name = world.call(&func, "get", Args::new([text("name")])).await?;
                if !contains(
                    world,
                    &world.look_up("agent.insights:_SKILL_TOOLS").await?,
                    &tool_name,
                )
                .await?
                {
                    continue;
                }
                skill_name = world
                    .call(
                        &{
                            let first_8 = call(
                                world,
                                "agent.insights:_parse_json",
                                Args::new([
                                    world
                                        .call(&func, "get", Args::new([text("arguments")]))
                                        .await?,
                                    world.name("builtins:dict")?,
                                ]),
                            )
                            .await?;
                            if world.is_true(&first_8).await? {
                                first_8
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("name")]),
                    )
                    .await?;
                if !(world
                    .is_instance(&skill_name, &world.name("builtins:str")?)
                    .await?)
                    || !(world
                        .is_true(&world.call(&skill_name, "strip", Args::default()).await?)
                        .await?)
                {
                    continue;
                }
                entry = world
                    .call(
                        &skill_counts,
                        "setdefault",
                        Args::new([skill_name.clone(), {
                            let new_9 = NewDict::default();
                            new_9.put(text("skill"), skill_name.clone());
                            new_9.put(text("view_count"), Val::Int(0));
                            new_9.put(text("manage_count"), Val::Int(0));
                            new_9.put(text("last_used_at"), Val::None);
                            new_9.done()
                        }]),
                    )
                    .await?;
                let own_10 = entry.clone();
                let index_11 = if equal(world, &tool_name, &text("skill_view")).await? {
                    text("view_count")
                } else {
                    text("manage_count")
                };
                let new = change(
                    world,
                    Op::Add,
                    &item(world, &own_10, &index_11).await?,
                    &Val::Int(1),
                )
                .await?;
                put_item(world, &own_10, &index_11, new).await?;
                if !timestamp.is_none()
                    && ((item(world, &entry, &text("last_used_at")).await?.is_none())
                        || (ordered(
                            world,
                            &timestamp,
                            &item(world, &entry, &text("last_used_at")).await?,
                            std::cmp::Ordering::is_gt,
                        )
                        .await?))
                {
                    put_item(world, &entry, &text("last_used_at"), timestamp.clone()).await?;
                }
            }
        }
        call(
            world,
            "builtins:list",
            Args::new([world.call(&skill_counts, "values", Args::default()).await?]),
        )
        .await
    })
}

/// `agent.insights:InsightsEngine._get_message_stats`
fn insights_engine_get_message_stats(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let cutoff = locals.take("cutoff");
        let source = locals.take("source");
        let scope_1 = world.call(&this, "_analytics", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let analytics = entered_3;
            return Ok(Flow::Return(
                world
                    .call(
                        &analytics,
                        "insight_message_stats",
                        Args::default()
                            .with("started_since", cutoff.clone())
                            .with("source", source.clone()),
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

/// `agent.insights:InsightsEngine._get_model_usage`
fn insights_engine_get_model_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let cutoff = locals.take("cutoff");
        let source = locals.take("source");
        let scope_1 = world.call(&this, "_analytics", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let analytics = entered_3;
            return Ok(Flow::Return(
                world
                    .call(
                        &analytics,
                        "insight_model_usage",
                        Args::default()
                            .with("started_since", cutoff.clone())
                            .with("source", source.clone()),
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

/// `agent.insights:InsightsEngine._compute_overview`
fn insights_engine_compute_overview(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sessions = locals.take("sessions");
        let message_stats = locals.take("message_stats");
        let models = locals.take("models");
        let rows = {
            let first_1 = models.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                sessions.clone()
            }
        };
        let [part_9, part_10, part_11, part_12] = unpack(
            world,
            &world
                .iterator(&list({
                    let mut all_2 = Vec::new();
                    let mut each_3 =
                        Each::of(world, &world.look_up("agent.insights:_TOKEN_KEYS").await?)
                            .await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let k = thing_4;
                        all_2.push(
                            call(
                                world,
                                "builtins:sum",
                                Args::new([list({
                                    let mut all_5 = Vec::new();
                                    let mut each_6 = Each::of(world, &rows).await?;
                                    while let Some(thing_7) = each_6.next(world).await? {
                                        let r = thing_7;
                                        all_5.push(
                                            call(
                                                world,
                                                "builtins:int",
                                                Args::new([{
                                                    let first_8 = world
                                                        .call(&r, "get", Args::new([k.clone()]))
                                                        .await?;
                                                    if world.is_true(&first_8).await? {
                                                        first_8
                                                    } else {
                                                        Val::Int(0)
                                                    }
                                                }]),
                                            )
                                            .await?,
                                        );
                                    }
                                    all_5
                                })]),
                            )
                            .await?,
                        );
                    }
                    all_2
                }))
                .await?,
        )
        .await?;
        let total_input = part_9;
        let total_output = part_10;
        let total_cache_read = part_11;
        let total_cache_write = part_12;
        let total_tokens = op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &op(world, Op::Add, &total_input, &total_output).await?,
                &total_cache_read,
            )
            .await?,
            &total_cache_write,
        )
        .await?;
        let total_tool_calls = call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_13 = Vec::new();
                let mut each_14 = Each::of(world, &sessions).await?;
                while let Some(thing_15) = each_14.next(world).await? {
                    let s_2 = thing_15;
                    all_13.push({
                        let first_16 = world
                            .call(&s_2, "get", Args::new([text("tool_call_count")]))
                            .await?;
                        if world.is_true(&first_16).await? {
                            first_16
                        } else {
                            Val::Int(0)
                        }
                    });
                }
                all_13
            })]),
        )
        .await?;
        let total_messages = call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_17 = Vec::new();
                let mut each_18 = Each::of(world, &sessions).await?;
                while let Some(thing_19) = each_18.next(world).await? {
                    let s_2 = thing_19;
                    all_17.push({
                        let first_20 = world
                            .call(&s_2, "get", Args::new([text("message_count")]))
                            .await?;
                        if world.is_true(&first_20).await? {
                            first_20
                        } else {
                            Val::Int(0)
                        }
                    });
                }
                all_17
            })]),
        )
        .await?;
        let value_21 = Val::Float(0.0);
        let mut total_cost = value_21.clone();
        let mut actual_cost = value_21.clone();
        let [part_22, part_23, part_24] = unpack(
            world,
            &Val::tuple([
                call(world, "builtins:set", Args::default()).await?,
                call(world, "builtins:set", Args::default()).await?,
                call(world, "agent.insights:Counter", Args::default()).await?,
            ]),
        )
        .await?;
        let models_with_pricing = part_22;
        let models_without_pricing = part_23;
        let status_counts = part_24;
        let mut each_25 = Each::of(world, &sessions).await?;
        while let Some(thing_26) = each_25.next(world).await? {
            let s = thing_26;
            let model = {
                let first_27 = world.call(&s, "get", Args::new([text("model")])).await?;
                if world.is_true(&first_27).await? {
                    first_27
                } else {
                    text("")
                }
            };
            let [part_28, part_29] = unpack(
                world,
                &call(
                    world,
                    "agent.insights:_estimate_cost",
                    Args::new([s.clone()]),
                )
                .await?,
            )
            .await?;
            let estimated = part_28;
            let status = part_29;
            total_cost = change(world, Op::Add, &total_cost, &estimated).await?;
            actual_cost = change(world, Op::Add, &actual_cost, &{
                let first_30 = world
                    .call(&s, "get", Args::new([text("actual_cost_usd")]))
                    .await?;
                if world.is_true(&first_30).await? {
                    first_30
                } else {
                    Val::Float(0.0)
                }
            })
            .await?;
            let own_31 = status_counts.clone();
            let index_32 = status.clone();
            let new = change(
                world,
                Op::Add,
                &item(world, &own_31, &index_32).await?,
                &Val::Int(1),
            )
            .await?;
            put_item(world, &own_31, &index_32, new).await?;
            let known = call(
                world,
                "agent.insights:has_known_pricing",
                Args::new([
                    model.clone(),
                    world
                        .call(&s, "get", Args::new([text("billing_provider")]))
                        .await?,
                    world
                        .call(&s, "get", Args::new([text("billing_base_url")]))
                        .await?,
                ]),
            )
            .await?;
            world
                .call(
                    &if world.is_true(&known).await? {
                        models_with_pricing.clone()
                    } else {
                        models_without_pricing.clone()
                    },
                    "add",
                    Args::new([call(
                        world,
                        "agent.insights:_short_model",
                        Args::new([model.clone()]),
                    )
                    .await?]),
                )
                .await?;
        }
        if world.is_true(&models).await? {
            total_cost = call(
                world,
                "builtins:sum",
                Args::new([list({
                    let mut all_33 = Vec::new();
                    let mut each_34 = Each::of(world, &models).await?;
                    while let Some(thing_35) = each_34.next(world).await? {
                        let m = thing_35;
                        all_33.push(
                            call(
                                world,
                                "builtins:float",
                                Args::new([{
                                    let first_36 =
                                        world.call(&m, "get", Args::new([text("cost")])).await?;
                                    if world.is_true(&first_36).await? {
                                        first_36
                                    } else {
                                        Val::Float(0.0)
                                    }
                                }]),
                            )
                            .await?,
                        );
                    }
                    all_33
                })]),
            )
            .await?;
        }
        let durations = list({
            let mut all_37 = Vec::new();
            let mut each_38 = Each::of(world, &sessions).await?;
            while let Some(thing_39) = each_38.next(world).await? {
                let s_2 = thing_39;
                if !(world
                    .is_true(
                        &world
                            .call(&s_2, "get", Args::new([text("started_at")]))
                            .await?,
                    )
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(&s_2, "get", Args::new([text("ended_at")]))
                                .await?,
                        )
                        .await?
                    && (ordered(
                        world,
                        &item(world, &s_2, &text("ended_at")).await?,
                        &item(world, &s_2, &text("started_at")).await?,
                        std::cmp::Ordering::is_gt,
                    )
                    .await?))
                {
                    continue;
                }
                all_37.push(
                    op(
                        world,
                        Op::Sub,
                        &item(world, &s_2, &text("ended_at")).await?,
                        &item(world, &s_2, &text("started_at")).await?,
                    )
                    .await?,
                );
            }
            all_37
        });
        let started = list({
            let mut all_40 = Vec::new();
            let mut each_41 = Each::of(world, &sessions).await?;
            while let Some(thing_42) = each_41.next(world).await? {
                let s_2 = thing_42;
                if !(world
                    .is_true(
                        &world
                            .call(&s_2, "get", Args::new([text("started_at")]))
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_40.push(item(world, &s_2, &text("started_at")).await?);
            }
            all_40
        });
        let n = call(world, "builtins:len", Args::new([sessions.clone()])).await?;
        Ok({
            let new_43 = NewDict::default();
            new_43.put(text("total_sessions"), n.clone());
            new_43.put(text("total_messages"), total_messages.clone());
            new_43.put(text("total_tool_calls"), total_tool_calls.clone());
            new_43.put(text("total_input_tokens"), total_input.clone());
            new_43.put(text("total_output_tokens"), total_output.clone());
            new_43.put(text("total_cache_read_tokens"), total_cache_read.clone());
            new_43.put(text("total_cache_write_tokens"), total_cache_write.clone());
            new_43.put(text("total_tokens"), total_tokens.clone());
            new_43.put(text("estimated_cost"), total_cost.clone());
            new_43.put(text("actual_cost"), actual_cost.clone());
            new_43.put(
                text("total_hours"),
                if world.is_true(&durations).await? {
                    op(
                        world,
                        Op::Div,
                        &call(world, "builtins:sum", Args::new([durations.clone()])).await?,
                        &Val::Int(3600),
                    )
                    .await?
                } else {
                    Val::Int(0)
                },
            );
            new_43.put(
                text("avg_session_duration"),
                if world.is_true(&durations).await? {
                    op(
                        world,
                        Op::Div,
                        &call(world, "builtins:sum", Args::new([durations.clone()])).await?,
                        &call(world, "builtins:len", Args::new([durations.clone()])).await?,
                    )
                    .await?
                } else {
                    Val::Int(0)
                },
            );
            new_43.put(
                text("avg_messages_per_session"),
                if world.is_true(&sessions).await? {
                    op(world, Op::Div, &total_messages, &n).await?
                } else {
                    Val::Int(0)
                },
            );
            new_43.put(
                text("avg_tokens_per_session"),
                if world.is_true(&sessions).await? {
                    op(world, Op::Div, &total_tokens, &n).await?
                } else {
                    Val::Int(0)
                },
            );
            new_43.put(text("user_messages"), {
                let first_44 = world
                    .call(&message_stats, "get", Args::new([text("user_messages")]))
                    .await?;
                if world.is_true(&first_44).await? {
                    first_44
                } else {
                    Val::Int(0)
                }
            });
            new_43.put(text("assistant_messages"), {
                let first_45 = world
                    .call(
                        &message_stats,
                        "get",
                        Args::new([text("assistant_messages")]),
                    )
                    .await?;
                if world.is_true(&first_45).await? {
                    first_45
                } else {
                    Val::Int(0)
                }
            });
            new_43.put(text("tool_messages"), {
                let first_46 = world
                    .call(&message_stats, "get", Args::new([text("tool_messages")]))
                    .await?;
                if world.is_true(&first_46).await? {
                    first_46
                } else {
                    Val::Int(0)
                }
            });
            new_43.put(
                text("date_range_start"),
                if world.is_true(&started).await? {
                    call(world, "builtins:min", Args::new([started.clone()])).await?
                } else {
                    Val::None
                },
            );
            new_43.put(
                text("date_range_end"),
                if world.is_true(&started).await? {
                    call(world, "builtins:max", Args::new([started.clone()])).await?
                } else {
                    Val::None
                },
            );
            new_43.put(
                text("models_with_pricing"),
                call(
                    world,
                    "builtins:sorted",
                    Args::new([models_with_pricing.clone()]),
                )
                .await?,
            );
            new_43.put(
                text("models_without_pricing"),
                call(
                    world,
                    "builtins:sorted",
                    Args::new([models_without_pricing.clone()]),
                )
                .await?,
            );
            new_43.put(
                text("unknown_cost_sessions"),
                item(world, &status_counts, &text("unknown")).await?,
            );
            new_43.put(
                text("included_cost_sessions"),
                item(world, &status_counts, &text("included")).await?,
            );
            new_43.done()
        })
    })
}

/// `agent.insights:InsightsEngine._compute_model_breakdown`
fn insights_engine_compute_model_breakdown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let sessions = locals.take("sessions");
        let cutoff = locals.take("cutoff");
        let source = locals.take("source");
        let count_keys = Shared::of(
            op(
                world,
                Op::Add,
                &world.look_up("agent.insights:_TOKEN_KEYS").await?,
                &Val::tuple([text("reasoning_tokens"), text("api_call_count")]),
            )
            .await?,
        );
        let model_data = Shared::of(
            call(
                world,
                "agent.insights:defaultdict",
                Args::new([world.closure(
                    "agent.insights:InsightsEngine._compute_model_breakdown.<locals>.<lambda>",
                    &[],
                    insights_engine_compute_model_breakdown_lambda,
                    vec![],
                    &[],
                )]),
            )
            .await?,
        );
        let accumulate = world.closure(
            "agent.insights:InsightsEngine._compute_model_breakdown.<locals>._accumulate",
            &[],
            insights_engine_compute_model_breakdown_accumulate,
            vec![
                Param {
                    name: "model",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "provider",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "base_url",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "session_id",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "counts",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "stored_cost",
                    kind: "=",
                    default: Some(Val::None),
                },
                Param {
                    name: "actual_cost",
                    kind: "=",
                    default: Some(Val::None),
                },
                Param {
                    name: "cost_status",
                    kind: "=",
                    default: Some(Val::None),
                },
            ],
            &[("model_data", &model_data)],
        );
        let usage_totals = call(
            world,
            "agent.insights:defaultdict",
            Args::new([world.closure(
                "agent.insights:InsightsEngine._compute_model_breakdown.<locals>.<lambda>",
                &[],
                insights_engine_compute_model_breakdown_lambda_2,
                vec![],
                &[("count_keys", &count_keys)],
            )]),
        )
        .await?;
        let mut totals = Val::None;
        let mut key = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &this,
                    "_get_model_usage",
                    Args::new([cutoff.clone(), source.clone()]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let r = thing_2;
            totals = item(
                world,
                &usage_totals,
                &item(world, &r, &text("session_id")).await?,
            )
            .await?;
            let counts = {
                let new_3 = NewDict::default();
                let mut each_4 = Each::of(world, &count_keys.get()).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let key_2 = thing_5;
                    new_3.put(key_2.clone(), {
                        let first_6 = item(world, &r, &key_2).await?;
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            Val::Int(0)
                        }
                    });
                }
                new_3.done()
            };
            let mut each_7 = Each::of(world, &count_keys.get()).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                key = thing_8;
                let own_9 = totals.clone();
                let index_10 = key.clone();
                let new = change(
                    world,
                    Op::Add,
                    &item(world, &own_9, &index_10).await?,
                    &item(world, &counts, &key).await?,
                )
                .await?;
                put_item(world, &own_9, &index_10, new).await?;
            }
            let own_11 = totals.clone();
            let index_12 = text("estimated_cost_usd");
            let new = change(world, Op::Add, &item(world, &own_11, &index_12).await?, &{
                let first_13 = item(world, &r, &text("estimated_cost_usd")).await?;
                if world.is_true(&first_13).await? {
                    first_13
                } else {
                    Val::Float(0.0)
                }
            })
            .await?;
            put_item(world, &own_11, &index_12, new).await?;
            let own_14 = totals.clone();
            let index_15 = text("actual_cost_usd");
            let new = change(world, Op::Add, &item(world, &own_14, &index_15).await?, &{
                let first_16 = item(world, &r, &text("actual_cost_usd")).await?;
                if world.is_true(&first_16).await? {
                    first_16
                } else {
                    Val::Float(0.0)
                }
            })
            .await?;
            put_item(world, &own_14, &index_15, new).await?;
            world
                .call(
                    &accumulate,
                    "__call__",
                    Args::new([
                        item(world, &r, &text("model")).await?,
                        item(world, &r, &text("billing_provider")).await?,
                        world
                            .call(&r, "get", Args::new([text("billing_base_url")]))
                            .await?,
                        item(world, &r, &text("session_id")).await?,
                        counts.clone(),
                    ])
                    .with(
                        "stored_cost",
                        if world
                            .is_true(
                                &world
                                    .call(&r, "get", Args::new([text("cost_status")]))
                                    .await?,
                            )
                            .await?
                            || world
                                .is_true(
                                    &world
                                        .call(&r, "get", Args::new([text("cost_source")]))
                                        .await?,
                                )
                                .await?
                        {
                            item(world, &r, &text("estimated_cost_usd")).await?
                        } else {
                            Val::None
                        },
                    )
                    .with(
                        "actual_cost",
                        item(world, &r, &text("actual_cost_usd")).await?,
                    )
                    .with(
                        "cost_status",
                        world
                            .call(&r, "get", Args::new([text("cost_status")]))
                            .await?,
                    ),
                )
                .await?;
        }
        let mut s = Val::None;
        let mut each_17 = Each::of(world, &sessions).await?;
        while let Some(thing_18) = each_17.next(world).await? {
            s = thing_18;
            totals = item(world, &usage_totals, &item(world, &s, &text("id")).await?).await?;
            let residual = {
                let new_19 = NewDict::default();
                let mut each_20 = Each::of(
                    world,
                    &op(
                        world,
                        Op::Add,
                        &world.look_up("agent.insights:_TOKEN_KEYS").await?,
                        &Val::tuple([text("api_call_count")]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_21) = each_20.next(world).await? {
                    let k = thing_21;
                    new_19.put(
                        k.clone(),
                        call(
                            world,
                            "builtins:max",
                            Args::new([
                                Val::Int(0),
                                op(
                                    world,
                                    Op::Sub,
                                    &{
                                        let first_22 =
                                            world.call(&s, "get", Args::new([k.clone()])).await?;
                                        if world.is_true(&first_22).await? {
                                            first_22
                                        } else {
                                            Val::Int(0)
                                        }
                                    },
                                    &item(world, &totals, &k).await?,
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    );
                }
                new_19.done()
            };
            put_item(world, &residual, &text("reasoning_tokens"), Val::Int(0)).await?;
            let residual_cost = call(
                world,
                "builtins:max",
                Args::new([
                    Val::Float(0.0),
                    op(
                        world,
                        Op::Sub,
                        &call(
                            world,
                            "builtins:float",
                            Args::new([{
                                let first_23 = world
                                    .call(&s, "get", Args::new([text("estimated_cost_usd")]))
                                    .await?;
                                if world.is_true(&first_23).await? {
                                    first_23
                                } else {
                                    Val::Float(0.0)
                                }
                            }]),
                        )
                        .await?,
                        &item(world, &totals, &text("estimated_cost_usd")).await?,
                    )
                    .await?,
                ]),
            )
            .await?;
            let residual_actual = call(
                world,
                "builtins:max",
                Args::new([
                    Val::Float(0.0),
                    op(
                        world,
                        Op::Sub,
                        &call(
                            world,
                            "builtins:float",
                            Args::new([{
                                let first_24 = world
                                    .call(&s, "get", Args::new([text("actual_cost_usd")]))
                                    .await?;
                                if world.is_true(&first_24).await? {
                                    first_24
                                } else {
                                    Val::Float(0.0)
                                }
                            }]),
                        )
                        .await?,
                        &item(world, &totals, &text("actual_cost_usd")).await?,
                    )
                    .await?,
                ]),
            )
            .await?;
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:any",
                        Args::new([world.call(&residual, "values", Args::default()).await?]),
                    )
                    .await?,
                )
                .await?
                || world.is_true(&residual_cost).await?
                || world.is_true(&residual_actual).await?
            {
                world
                    .call(
                        &accumulate,
                        "__call__",
                        Args::new([
                            world.call(&s, "get", Args::new([text("model")])).await?,
                            world
                                .call(&s, "get", Args::new([text("billing_provider")]))
                                .await?,
                            world
                                .call(&s, "get", Args::new([text("billing_base_url")]))
                                .await?,
                            item(world, &s, &text("id")).await?,
                            residual.clone(),
                        ])
                        .with("stored_cost", residual_cost.clone())
                        .with("actual_cost", residual_actual.clone())
                        .with(
                            "cost_status",
                            world
                                .call(&s, "get", Args::new([text("cost_status")]))
                                .await?,
                        ),
                    )
                    .await?;
            }
        }
        let mut each_25 = Each::of(world, &sessions).await?;
        while let Some(thing_26) = each_25.next(world).await? {
            s = thing_26;
            if world
                .is_true(
                    &world
                        .call(&s, "get", Args::new([text("tool_call_count")]))
                        .await?,
                )
                .await?
            {
                let own_27 = item(
                    world,
                    &model_data.get(),
                    &call(
                        world,
                        "agent.insights:_short_model",
                        Args::new([world.call(&s, "get", Args::new([text("model")])).await?]),
                    )
                    .await?,
                )
                .await?;
                let index_28 = text("tool_calls");
                let new = change(
                    world,
                    Op::Add,
                    &item(world, &own_27, &index_28).await?,
                    &item(world, &s, &text("tool_call_count")).await?,
                )
                .await?;
                put_item(world, &own_27, &index_28, new).await?;
            }
        }
        let defaults = Val::tuple([
            Val::tuple([text("has_pricing"), Val::Bool(false)]),
            Val::tuple([text("cost_status"), text("unknown")]),
        ]);
        let result = list({
            let mut all_29 = Vec::new();
            let mut each_30 = Each::of(
                world,
                &world
                    .call(&model_data.get(), "items", Args::default())
                    .await?,
            )
            .await?;
            while let Some(thing_31) = each_30.next(world).await? {
                let [part_32, part_33] = unpack(world, &thing_31).await?;
                let model = part_32;
                let data = part_33;
                all_29.push({
                    let new_34 = NewDict::default();
                    new_34.put(text("model"), model.clone());
                    new_34.all(&data, world).await?;
                    new_34.put(
                        text("sessions"),
                        call(
                            world,
                            "builtins:len",
                            Args::new([item(world, &data, &text("sessions")).await?]),
                        )
                        .await?,
                    );
                    new_34
                        .all(
                            &{
                                let new_35 = NewDict::default();
                                let mut each_36 = Each::of(world, &defaults).await?;
                                while let Some(thing_37) = each_36.next(world).await? {
                                    let [part_38, part_39] = unpack(world, &thing_37).await?;
                                    let k = part_38;
                                    let v = part_39;
                                    if !(!contains(world, &data, &k).await?) {
                                        continue;
                                    }
                                    new_35.put(k.clone(), v.clone());
                                }
                                new_35.done()
                            },
                            world,
                        )
                        .await?;
                    new_34.done()
                });
            }
            all_29
        });
        call(
            world,
            "builtins:sorted",
            Args::new([result.clone()])
                .with(
                    "key",
                    world.closure(
                        "agent.insights:InsightsEngine._compute_model_breakdown.<locals>.<lambda>",
                        &[],
                        insights_engine_compute_model_breakdown_lambda_3,
                        vec![Param {
                            name: "x",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                )
                .with("reverse", Val::Bool(true)),
        )
        .await
    })
}

/// `agent.insights:InsightsEngine._compute_model_breakdown.<locals>.<lambda>`
fn insights_engine_compute_model_breakdown_lambda(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("sessions"),
                call(world, "builtins:set", Args::default()).await?,
            );
            new_1
                .all(
                    &world
                        .call(
                            &world.name("builtins:dict")?,
                            "fromkeys",
                            Args::new([
                                world.look_up("agent.insights:_TOKEN_KEYS").await?,
                                Val::Int(0),
                            ]),
                        )
                        .await?,
                    world,
                )
                .await?;
            new_1.put(text("reasoning_tokens"), Val::Int(0));
            new_1.put(text("total_tokens"), Val::Int(0));
            new_1.put(text("api_calls"), Val::Int(0));
            new_1.put(text("tool_calls"), Val::Int(0));
            new_1.put(text("cost"), Val::Float(0.0));
            new_1.put(text("actual_cost"), Val::Float(0.0));
            new_1.done()
        })
    })
}

/// `agent.insights:InsightsEngine._compute_model_breakdown.<locals>._accumulate`
fn insights_engine_compute_model_breakdown_accumulate(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut model = locals.take("model");
        let provider = locals.take("provider");
        let base_url = locals.take("base_url");
        let session_id = locals.take("session_id");
        let counts = locals.take("counts");
        let stored_cost = locals.take("stored_cost");
        let actual_cost = locals.take("actual_cost");
        let cost_status = locals.take("cost_status");
        let model_data = locals.shared("model_data");
        model = {
            let first_1 = model.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("unknown")
            }
        };
        let d = item(
            world,
            &model_data.get(),
            &call(
                world,
                "agent.insights:_short_model",
                Args::new([model.clone()]),
            )
            .await?,
        )
        .await?;
        world
            .call(
                &item(world, &d, &text("sessions")).await?,
                "add",
                Args::new([session_id.clone()]),
            )
            .await?;
        let mut each_2 = Each::of(
            world,
            &op(
                world,
                Op::Add,
                &world.look_up("agent.insights:_TOKEN_KEYS").await?,
                &Val::tuple([text("reasoning_tokens")]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let key = thing_3;
            let own_4 = d.clone();
            let index_5 = key.clone();
            let new = change(
                world,
                Op::Add,
                &item(world, &own_4, &index_5).await?,
                &item(world, &counts, &key).await?,
            )
            .await?;
            put_item(world, &own_4, &index_5, new).await?;
        }
        let own_6 = d.clone();
        let index_7 = text("total_tokens");
        let new = change(
            world,
            Op::Add,
            &item(world, &own_6, &index_7).await?,
            &call(
                world,
                "builtins:sum",
                Args::new([list({
                    let mut all_8 = Vec::new();
                    let mut each_9 =
                        Each::of(world, &world.look_up("agent.insights:_TOKEN_KEYS").await?)
                            .await?;
                    while let Some(thing_10) = each_9.next(world).await? {
                        let k = thing_10;
                        all_8.push(item(world, &counts, &k).await?);
                    }
                    all_8
                })]),
            )
            .await?,
        )
        .await?;
        put_item(world, &own_6, &index_7, new).await?;
        let own_11 = d.clone();
        let index_12 = text("api_calls");
        let new = change(
            world,
            Op::Add,
            &item(world, &own_11, &index_12).await?,
            &item(world, &counts, &text("api_call_count")).await?,
        )
        .await?;
        put_item(world, &own_11, &index_12, new).await?;
        let mut estimate = Val::None;
        let mut status = Val::None;
        if stored_cost.is_none() {
            let [part_14, part_15] = unpack(
                world,
                &call(
                    world,
                    "agent.insights:_estimate_cost",
                    Args::new([
                        model.clone(),
                        item(world, &counts, &text("input_tokens")).await?,
                        item(world, &counts, &text("output_tokens")).await?,
                    ])
                    .with(
                        "cache_read_tokens",
                        item(world, &counts, &text("cache_read_tokens")).await?,
                    )
                    .with(
                        "cache_write_tokens",
                        item(world, &counts, &text("cache_write_tokens")).await?,
                    )
                    .with("provider", {
                        let first_13 = provider.clone();
                        if world.is_true(&first_13).await? {
                            first_13
                        } else {
                            Val::None
                        }
                    })
                    .with("base_url", base_url.clone()),
                )
                .await?,
            )
            .await?;
            estimate = part_14;
            status = part_15;
        } else {
            let [part_18, part_19] = unpack(
                world,
                &Val::tuple([
                    call(
                        world,
                        "builtins:float",
                        Args::new([{
                            let first_16 = stored_cost.clone();
                            if world.is_true(&first_16).await? {
                                first_16
                            } else {
                                Val::Float(0.0)
                            }
                        }]),
                    )
                    .await?,
                    {
                        let first_17 = cost_status.clone();
                        if world.is_true(&first_17).await? {
                            first_17
                        } else {
                            text("unknown")
                        }
                    },
                ]),
            )
            .await?;
            estimate = part_18;
            status = part_19;
        }
        let own_20 = d.clone();
        let index_21 = text("cost");
        let new = change(
            world,
            Op::Add,
            &item(world, &own_20, &index_21).await?,
            &estimate,
        )
        .await?;
        put_item(world, &own_20, &index_21, new).await?;
        let own_22 = d.clone();
        let index_23 = text("actual_cost");
        let new = change(
            world,
            Op::Add,
            &item(world, &own_22, &index_23).await?,
            &call(
                world,
                "builtins:float",
                Args::new([{
                    let first_24 = actual_cost.clone();
                    if world.is_true(&first_24).await? {
                        first_24
                    } else {
                        Val::Float(0.0)
                    }
                }]),
            )
            .await?,
        )
        .await?;
        put_item(world, &own_22, &index_23, new).await?;
        put_item(world, &d, &text("cost_status"), status.clone()).await?;
        put_item(world, &d, &text("has_pricing"), {
            let first_25 = call(
                world,
                "agent.insights:has_known_pricing",
                Args::new([
                    model.clone(),
                    {
                        let first_26 = provider.clone();
                        if world.is_true(&first_26).await? {
                            first_26
                        } else {
                            Val::None
                        }
                    },
                    base_url.clone(),
                ]),
            )
            .await?;
            if world.is_true(&first_25).await? {
                first_25
            } else {
                world
                    .call(
                        &d,
                        "get",
                        Args::new([text("has_pricing"), Val::Bool(false)]),
                    )
                    .await?
            }
        })
        .await?;
        Ok(Val::None)
    })
}

/// `agent.insights:InsightsEngine._compute_model_breakdown.<locals>.<lambda>`
fn insights_engine_compute_model_breakdown_lambda_2(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let count_keys = locals.shared("count_keys");
        Ok(op(
            world,
            Op::Or,
            &world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([count_keys.get(), Val::Int(0)]),
                )
                .await?,
            &{
                let new_1 = NewDict::default();
                new_1.put(text("estimated_cost_usd"), Val::Float(0.0));
                new_1.put(text("actual_cost_usd"), Val::Float(0.0));
                new_1.done()
            },
        )
        .await?)
    })
}

/// `agent.insights:InsightsEngine._compute_model_breakdown.<locals>.<lambda>`
fn insights_engine_compute_model_breakdown_lambda_3(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let x = locals.take("x");
        Ok(Val::tuple([
            item(world, &x, &text("total_tokens")).await?,
            item(world, &x, &text("sessions")).await?,
        ]))
    })
}

/// `agent.insights:InsightsEngine._compute_platform_breakdown`
fn insights_engine_compute_platform_breakdown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sessions = locals.take("sessions");
        let platform_data = call(
            world,
            "agent.insights:defaultdict",
            Args::new([world.closure(
                "agent.insights:InsightsEngine._compute_platform_breakdown.<locals>.<lambda>",
                &[],
                insights_engine_compute_platform_breakdown_lambda,
                vec![],
                &[],
            )]),
        )
        .await?;
        let mut k = Val::None;
        let mut each_1 = Each::of(world, &sessions).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let s = thing_2;
            let d = item(world, &platform_data, &{
                let first_3 = world.call(&s, "get", Args::new([text("source")])).await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    text("unknown")
                }
            })
            .await?;
            let own_4 = d.clone();
            let index_5 = text("sessions");
            let new = change(
                world,
                Op::Add,
                &item(world, &own_4, &index_5).await?,
                &Val::Int(1),
            )
            .await?;
            put_item(world, &own_4, &index_5, new).await?;
            let own_6 = d.clone();
            let index_7 = text("messages");
            let new = change(world, Op::Add, &item(world, &own_6, &index_7).await?, &{
                let first_8 = world
                    .call(&s, "get", Args::new([text("message_count")]))
                    .await?;
                if world.is_true(&first_8).await? {
                    first_8
                } else {
                    Val::Int(0)
                }
            })
            .await?;
            put_item(world, &own_6, &index_7, new).await?;
            let mut each_9 =
                Each::of(world, &world.look_up("agent.insights:_TOKEN_KEYS").await?).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                k = thing_10;
                let own_11 = d.clone();
                let index_12 = k.clone();
                let new = change(world, Op::Add, &item(world, &own_11, &index_12).await?, &{
                    let first_13 = world.call(&s, "get", Args::new([k.clone()])).await?;
                    if world.is_true(&first_13).await? {
                        first_13
                    } else {
                        Val::Int(0)
                    }
                })
                .await?;
                put_item(world, &own_11, &index_12, new).await?;
                let own_14 = d.clone();
                let index_15 = text("total_tokens");
                let new = change(world, Op::Add, &item(world, &own_14, &index_15).await?, &{
                    let first_16 = world.call(&s, "get", Args::new([k.clone()])).await?;
                    if world.is_true(&first_16).await? {
                        first_16
                    } else {
                        Val::Int(0)
                    }
                })
                .await?;
                put_item(world, &own_14, &index_15, new).await?;
            }
            let own_17 = d.clone();
            let index_18 = text("tool_calls");
            let new = change(world, Op::Add, &item(world, &own_17, &index_18).await?, &{
                let first_19 = world
                    .call(&s, "get", Args::new([text("tool_call_count")]))
                    .await?;
                if world.is_true(&first_19).await? {
                    first_19
                } else {
                    Val::Int(0)
                }
            })
            .await?;
            put_item(world, &own_17, &index_18, new).await?;
        }
        call(
            world,
            "builtins:sorted",
            Args::new([list({
                let mut all_20 = Vec::new();
                let mut each_21 = Each::of(
                    world,
                    &world.call(&platform_data, "items", Args::default()).await?,
                )
                .await?;
                while let Some(thing_22) = each_21.next(world).await? {
                    let [part_23, part_24] = unpack(world, &thing_22).await?;
                    let platform = part_23;
                    let data = part_24;
                    all_20.push({
                        let new_25 = NewDict::default();
                        new_25.put(text("platform"), platform.clone());
                        new_25.all(&data, world).await?;
                        new_25.done()
                    });
                }
                all_20
            })])
            .with(
                "key",
                world.closure(
                    "agent.insights:InsightsEngine._compute_platform_breakdown.<locals>.<lambda>",
                    &[],
                    insights_engine_compute_platform_breakdown_lambda_2,
                    vec![Param {
                        name: "x",
                        kind: "",
                        default: None,
                    }],
                    &[],
                ),
            )
            .with("reverse", Val::Bool(true)),
        )
        .await
    })
}

/// `agent.insights:InsightsEngine._compute_platform_breakdown.<locals>.<lambda>`
fn insights_engine_compute_platform_breakdown_lambda(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("sessions"), Val::Int(0));
            new_1.put(text("messages"), Val::Int(0));
            new_1
                .all(
                    &world
                        .call(
                            &world.name("builtins:dict")?,
                            "fromkeys",
                            Args::new([
                                world.look_up("agent.insights:_TOKEN_KEYS").await?,
                                Val::Int(0),
                            ]),
                        )
                        .await?,
                    world,
                )
                .await?;
            new_1.put(text("total_tokens"), Val::Int(0));
            new_1.put(text("tool_calls"), Val::Int(0));
            new_1.done()
        })
    })
}

/// `agent.insights:InsightsEngine._compute_platform_breakdown.<locals>.<lambda>`
fn insights_engine_compute_platform_breakdown_lambda_2(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let x = locals.take("x");
        Ok(item(world, &x, &text("sessions")).await?)
    })
}

/// `agent.insights:InsightsEngine._compute_tool_breakdown`
fn insights_engine_compute_tool_breakdown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool_usage = locals.take("tool_usage");
        let total_calls = call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &tool_usage).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let t = thing_3;
                    all_1.push(item(world, &t, &text("count")).await?);
                }
                all_1
            })]),
        )
        .await?;
        Ok(list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &tool_usage).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let t = thing_6;
                all_4.push({
                    let new_7 = NewDict::default();
                    new_7.put(text("tool"), item(world, &t, &text("tool_name")).await?);
                    new_7.put(text("count"), item(world, &t, &text("count")).await?);
                    new_7.put(
                        text("percentage"),
                        if world.is_true(&total_calls).await? {
                            op(
                                world,
                                Op::Mul,
                                &op(
                                    world,
                                    Op::Div,
                                    &item(world, &t, &text("count")).await?,
                                    &total_calls,
                                )
                                .await?,
                                &Val::Int(100),
                            )
                            .await?
                        } else {
                            Val::Int(0)
                        },
                    );
                    new_7.done()
                });
            }
            all_4
        }))
    })
}

/// `agent.insights:InsightsEngine._compute_skill_breakdown`
fn insights_engine_compute_skill_breakdown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let skill_usage = locals.take("skill_usage");
        let total_skill_loads = call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &skill_usage).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let s = thing_3;
                    all_1.push(item(world, &s, &text("view_count")).await?);
                }
                all_1
            })]),
        )
        .await?;
        let total_skill_edits = call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &skill_usage).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let s = thing_6;
                    all_4.push(item(world, &s, &text("manage_count")).await?);
                }
                all_4
            })]),
        )
        .await?;
        let total_skill_actions =
            op(world, Op::Add, &total_skill_loads, &total_skill_edits).await?;
        let top_skills = list({
            let mut all_7 = Vec::new();
            let mut each_8 = Each::of(world, &skill_usage).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let skill = thing_9;
                let mut each_10 = Each::of(
                    world,
                    &Val::tuple([op(
                        world,
                        Op::Add,
                        &item(world, &skill, &text("view_count")).await?,
                        &item(world, &skill, &text("manage_count")).await?,
                    )
                    .await?]),
                )
                .await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let total_count = thing_11;
                    all_7.push({
                        let new_12 = NewDict::default();
                        new_12.put(text("skill"), item(world, &skill, &text("skill")).await?);
                        new_12.put(
                            text("view_count"),
                            item(world, &skill, &text("view_count")).await?,
                        );
                        new_12.put(
                            text("manage_count"),
                            item(world, &skill, &text("manage_count")).await?,
                        );
                        new_12.put(text("total_count"), total_count.clone());
                        new_12.put(
                            text("percentage"),
                            if world.is_true(&total_skill_actions).await? {
                                op(
                                    world,
                                    Op::Mul,
                                    &op(world, Op::Div, &total_count, &total_skill_actions).await?,
                                    &Val::Int(100),
                                )
                                .await?
                            } else {
                                Val::Int(0)
                            },
                        );
                        new_12.put(
                            text("last_used_at"),
                            world
                                .call(&skill, "get", Args::new([text("last_used_at")]))
                                .await?,
                        );
                        new_12.done()
                    });
                }
            }
            all_7
        });
        world.call(&top_skills, "sort", Args::default().with("key", world.closure("agent.insights:InsightsEngine._compute_skill_breakdown.<locals>.<lambda>", &[], insights_engine_compute_skill_breakdown_lambda, vec![Param { name: "s", kind: "", default: None }], &[])).with("reverse", Val::Bool(true))).await?;
        Ok({
            let new_13 = NewDict::default();
            new_13.put(text("summary"), {
                let new_14 = NewDict::default();
                new_14.put(text("total_skill_loads"), total_skill_loads.clone());
                new_14.put(text("total_skill_edits"), total_skill_edits.clone());
                new_14.put(text("total_skill_actions"), total_skill_actions.clone());
                new_14.put(
                    text("distinct_skills_used"),
                    call(world, "builtins:len", Args::new([skill_usage.clone()])).await?,
                );
                new_14.done()
            });
            new_13.put(text("top_skills"), top_skills.clone());
            new_13.done()
        })
    })
}

/// `agent.insights:InsightsEngine._compute_skill_breakdown.<locals>.<lambda>`
fn insights_engine_compute_skill_breakdown_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(Val::tuple([
            item(world, &s, &text("total_count")).await?,
            item(world, &s, &text("view_count")).await?,
            item(world, &s, &text("manage_count")).await?,
            {
                let first_1 = item(world, &s, &text("last_used_at")).await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::Int(0)
                }
            },
            item(world, &s, &text("skill")).await?,
        ]))
    })
}

/// `agent.insights:InsightsEngine._compute_activity_patterns`
fn insights_engine_compute_activity_patterns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sessions = locals.take("sessions");
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([
                call(world, "agent.insights:Counter", Args::default()).await?,
                call(world, "agent.insights:Counter", Args::default()).await?,
                call(world, "agent.insights:Counter", Args::default()).await?,
            ]),
        )
        .await?;
        let day_counts = part_1;
        let hour_counts = part_2;
        let daily_counts = part_3;
        let mut each_4 = Each::of(world, &sessions).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let s = thing_5;
            let ts = world
                .call(&s, "get", Args::new([text("started_at")]))
                .await?;
            if !world.is_true(&ts).await? {
                continue;
            }
            let dt = world
                .call(
                    &world.look_up("agent.insights:datetime").await?,
                    "fromtimestamp",
                    Args::new([ts.clone()]),
                )
                .await?;
            let own_6 = day_counts.clone();
            let index_7 = world.call(&dt, "weekday", Args::default()).await?;
            let new = change(
                world,
                Op::Add,
                &item(world, &own_6, &index_7).await?,
                &Val::Int(1),
            )
            .await?;
            put_item(world, &own_6, &index_7, new).await?;
            let own_8 = hour_counts.clone();
            let index_9 = world.get(&dt, "hour").await?;
            let new = change(
                world,
                Op::Add,
                &item(world, &own_8, &index_9).await?,
                &Val::Int(1),
            )
            .await?;
            put_item(world, &own_8, &index_9, new).await?;
            let own_10 = daily_counts.clone();
            let index_11 = world
                .call(&dt, "strftime", Args::new([text("%Y-%m-%d")]))
                .await?;
            let new = change(
                world,
                Op::Add,
                &item(world, &own_10, &index_11).await?,
                &Val::Int(1),
            )
            .await?;
            put_item(world, &own_10, &index_11, new).await?;
        }
        let day_names = list(vec![
            text("Mon"),
            text("Tue"),
            text("Wed"),
            text("Thu"),
            text("Fri"),
            text("Sat"),
            text("Sun"),
        ]);
        let day_breakdown = list({
            let mut all_12 = Vec::new();
            let mut each_13 = Each::of(
                world,
                &call(world, "builtins:range", Args::new([Val::Int(7)])).await?,
            )
            .await?;
            while let Some(thing_14) = each_13.next(world).await? {
                let i = thing_14;
                all_12.push({
                    let new_15 = NewDict::default();
                    new_15.put(text("day"), item(world, &day_names, &i).await?);
                    new_15.put(
                        text("count"),
                        world
                            .call(&day_counts, "get", Args::new([i.clone(), Val::Int(0)]))
                            .await?,
                    );
                    new_15.done()
                });
            }
            all_12
        });
        let hour_breakdown = list({
            let mut all_16 = Vec::new();
            let mut each_17 = Each::of(
                world,
                &call(world, "builtins:range", Args::new([Val::Int(24)])).await?,
            )
            .await?;
            while let Some(thing_18) = each_17.next(world).await? {
                let i = thing_18;
                all_16.push({
                    let new_19 = NewDict::default();
                    new_19.put(text("hour"), i.clone());
                    new_19.put(
                        text("count"),
                        world
                            .call(&hour_counts, "get", Args::new([i.clone(), Val::Int(0)]))
                            .await?,
                    );
                    new_19.done()
                });
            }
            all_16
        });
        let mut max_streak = Val::Int(0);
        if world.is_true(&daily_counts).await? {
            let dates = list({
                let mut all_20 = Vec::new();
                let mut each_21 = Each::of(
                    world,
                    &call(world, "builtins:sorted", Args::new([daily_counts.clone()])).await?,
                )
                .await?;
                while let Some(thing_22) = each_21.next(world).await? {
                    let d = thing_22;
                    all_20.push(
                        world
                            .call(
                                &world.look_up("agent.insights:datetime").await?,
                                "strptime",
                                Args::new([d.clone(), text("%Y-%m-%d")]),
                            )
                            .await?,
                    );
                }
                all_20
            });
            let value_23 = Val::Int(1);
            let mut current_streak = value_23.clone();
            max_streak = value_23.clone();
            let mut each_24 = Each::of(
                world,
                &call(world, "itertools:pairwise", Args::new([dates.clone()])).await?,
            )
            .await?;
            while let Some(thing_25) = each_24.next(world).await? {
                let [part_26, part_27] = unpack(world, &thing_25).await?;
                let prev = part_26;
                let cur = part_27;
                current_streak = if equal(
                    world,
                    &world
                        .get(&op(world, Op::Sub, &cur, &prev).await?, "days")
                        .await?,
                    &Val::Int(1),
                )
                .await?
                {
                    op(world, Op::Add, &current_streak, &Val::Int(1)).await?
                } else {
                    Val::Int(1)
                };
                max_streak = call(
                    world,
                    "builtins:max",
                    Args::new([max_streak.clone(), current_streak.clone()]),
                )
                .await?;
            }
        }
        Ok({
            let new_28 = NewDict::default();
            new_28.put(text("by_day"), day_breakdown.clone());
            new_28.put(text("by_hour"), hour_breakdown.clone());
            new_28.put(text("busiest_day"), call(world, "builtins:max", Args::new([day_breakdown.clone()]).with("key", world.closure("agent.insights:InsightsEngine._compute_activity_patterns.<locals>.<lambda>", &[], insights_engine_compute_activity_patterns_lambda, vec![Param { name: "x", kind: "", default: None }], &[]))).await?);
            new_28.put(text("busiest_hour"), call(world, "builtins:max", Args::new([hour_breakdown.clone()]).with("key", world.closure("agent.insights:InsightsEngine._compute_activity_patterns.<locals>.<lambda>", &[], insights_engine_compute_activity_patterns_lambda_2, vec![Param { name: "x", kind: "", default: None }], &[]))).await?);
            new_28.put(
                text("active_days"),
                call(world, "builtins:len", Args::new([daily_counts.clone()])).await?,
            );
            new_28.put(text("max_streak"), max_streak.clone());
            new_28.done()
        })
    })
}

/// `agent.insights:InsightsEngine._compute_activity_patterns.<locals>.<lambda>`
fn insights_engine_compute_activity_patterns_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let x = locals.take("x");
        Ok(item(world, &x, &text("count")).await?)
    })
}

/// `agent.insights:InsightsEngine._compute_activity_patterns.<locals>.<lambda>`
fn insights_engine_compute_activity_patterns_lambda_2(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let x = locals.take("x");
        Ok(item(world, &x, &text("count")).await?)
    })
}

/// `agent.insights:InsightsEngine.<lambda>:369`
fn insights_engine_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok({
            let first_1 = world
                .call(&s, "get", Args::new([text("message_count")]))
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Int(0)
            }
        })
    })
}

/// `agent.insights:InsightsEngine.<lambda>:370`
fn insights_engine_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(op(
            world,
            Op::Add,
            &{
                let first_1 = world
                    .call(&s, "get", Args::new([text("input_tokens")]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::Int(0)
                }
            },
            &{
                let first_2 = world
                    .call(&s, "get", Args::new([text("output_tokens")]))
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    Val::Int(0)
                }
            },
        )
        .await?)
    })
}

/// `agent.insights:InsightsEngine.<lambda>:371`
fn insights_engine_lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok({
            let first_1 = world
                .call(&s, "get", Args::new([text("tool_call_count")]))
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Int(0)
            }
        })
    })
}

/// `agent.insights:InsightsEngine._compute_top_sessions`
fn insights_engine_compute_top_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let sessions = locals.take("sessions");
        let top = list(vec![]);
        let timed = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &sessions).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let s = thing_3;
                if !(world
                    .is_true(
                        &world
                            .call(&s, "get", Args::new([text("started_at")]))
                            .await?,
                    )
                    .await?
                    && world
                        .is_true(&world.call(&s, "get", Args::new([text("ended_at")])).await?)
                        .await?)
                {
                    continue;
                }
                all_1.push(s.clone());
            }
            all_1
        });
        if world.is_true(&timed).await? {
            let longest = call(
                world,
                "builtins:max",
                Args::new([timed.clone()]).with(
                    "key",
                    world.closure(
                        "agent.insights:InsightsEngine._compute_top_sessions.<locals>.<lambda>",
                        &[],
                        insights_engine_compute_top_sessions_lambda,
                        vec![Param {
                            name: "s",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                ),
            )
            .await?;
            world
                .call(
                    &top,
                    "append",
                    Args::new([{
                        let new_4 = NewDict::default();
                        new_4.put(text("label"), text("Longest session"));
                        new_4.put(
                            text("session_id"),
                            item(
                                world,
                                &item(world, &longest, &text("id")).await?,
                                &slice(world, Val::None, Val::Int(16), Val::None).await?,
                            )
                            .await?,
                        );
                        new_4.put(
                            text("value"),
                            call(
                                world,
                                "agent.insights:format_duration_compact",
                                Args::new([op(
                                    world,
                                    Op::Sub,
                                    &item(world, &longest, &text("ended_at")).await?,
                                    &item(world, &longest, &text("started_at")).await?,
                                )
                                .await?]),
                            )
                            .await?,
                        );
                        new_4.put(
                            text("date"),
                            call(
                                world,
                                "agent.insights:_day",
                                Args::new([item(world, &longest, &text("started_at")).await?]),
                            )
                            .await?,
                        );
                        new_4.done()
                    }]),
                )
                .await?;
        }
        let mut each_5 = Each::of(world, &world.get(&this, "_TOP_METRICS").await?).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let [part_7, part_8, part_9] = unpack(world, &thing_6).await?;
            let label = part_7;
            let metric = part_8;
            let fmt = part_9;
            let best = call(
                world,
                "builtins:max",
                Args::new([sessions.clone()]).with("key", metric.clone()),
            )
            .await?;
            let value = world
                .call(&metric, "__call__", Args::new([best.clone()]))
                .await?;
            if ordered(world, &value, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                world
                    .call(
                        &top,
                        "append",
                        Args::new([{
                            let new_10 = NewDict::default();
                            new_10.put(text("label"), label.clone());
                            new_10.put(
                                text("session_id"),
                                item(
                                    world,
                                    &item(world, &best, &text("id")).await?,
                                    &slice(world, Val::None, Val::Int(16), Val::None).await?,
                                )
                                .await?,
                            );
                            new_10.put(
                                text("value"),
                                world
                                    .call(&fmt, "format", Args::new([value.clone()]))
                                    .await?,
                            );
                            new_10.put(
                                text("date"),
                                call(
                                    world,
                                    "agent.insights:_day",
                                    Args::new([world
                                        .call(&best, "get", Args::new([text("started_at")]))
                                        .await?]),
                                )
                                .await?,
                            );
                            new_10.done()
                        }]),
                    )
                    .await?;
            }
        }
        Ok(top.clone())
    })
}

/// `agent.insights:InsightsEngine._compute_top_sessions.<locals>.<lambda>`
fn insights_engine_compute_top_sessions_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(op(
            world,
            Op::Sub,
            &item(world, &s, &text("ended_at")).await?,
            &item(world, &s, &text("started_at")).await?,
        )
        .await?)
    })
}

/// `agent.insights:InsightsEngine._section`
fn insights_engine_section(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let title = locals.take("title");
        Ok(list(vec![
            {
                let mut shown_1 = String::new();
                shown_1.push_str("  ");
                shown_1 += &shown(world, &title, ' ', "").await?;
                Val::from(shown_1)
            },
            op(
                world,
                Op::Add,
                &text("  "),
                &op(world, Op::Mul, &text("─"), &Val::Int(56)).await?,
            )
            .await?,
        ]))
    })
}

/// `agent.insights:InsightsEngine._cost_lines`
fn insights_engine_cost_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let o = locals.take("o");
        let templates = locals.take("templates");
        let est_cost = world
            .call(
                &o,
                "get",
                Args::new([text("estimated_cost"), Val::Float(0.0)]),
            )
            .await?;
        let values = Val::tuple([
            if ordered(world, &est_cost, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                call(
                    world,
                    "agent.insights:_fmt_est_cost",
                    Args::new([est_cost.clone()]),
                )
                .await?
            } else {
                text("")
            },
            world
                .call(
                    &o,
                    "get",
                    Args::new([text("included_cost_sessions"), Val::Int(0)]),
                )
                .await?,
            world
                .call(
                    &o,
                    "get",
                    Args::new([text("unknown_cost_sessions"), Val::Int(0)]),
                )
                .await?,
        ]);
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:zip",
                    Args::new([templates.clone(), values.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let tpl = part_4;
                let v = part_5;
                if !world.is_true(&v).await? {
                    continue;
                }
                all_1.push(world.call(&tpl, "format", Args::new([v.clone()])).await?);
            }
            all_1
        }))
    })
}

/// `agent.insights:InsightsEngine.format_terminal`
fn insights_engine_format_terminal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let report = locals.take("report");
        if world
            .is_true(
                &world
                    .call(&report, "get", Args::new([text("empty")]))
                    .await?,
            )
            .await?
        {
            let src = if world
                .is_true(
                    &world
                        .call(&report, "get", Args::new([text("source_filter")]))
                        .await?,
                )
                .await?
            {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str(" (source: ");
                    shown_1 += &shown(
                        world,
                        &item(world, &report, &text("source_filter")).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(")");
                    Val::from(shown_1)
                }
            } else {
                text("")
            };
            return Ok({
                let mut shown_2 = String::new();
                shown_2.push_str("  No sessions found in the last ");
                shown_2 += &shown(
                    world,
                    &world
                        .call(&report, "get", Args::new([text("days"), Val::Int(30)]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str(" days");
                shown_2 += &shown(world, &src, ' ', "").await?;
                shown_2.push_str(".");
                Val::from(shown_2)
            });
        }
        let o = item(world, &report, &text("overview")).await?;
        let mut period_label = {
            let mut shown_3 = String::new();
            shown_3.push_str("Last ");
            shown_3 += &shown(world, &item(world, &report, &text("days")).await?, ' ', "").await?;
            shown_3.push_str(" days");
            Val::from(shown_3)
        };
        if world
            .is_true(
                &world
                    .call(&report, "get", Args::new([text("source_filter")]))
                    .await?,
            )
            .await?
        {
            period_label = change(world, Op::Add, &period_label, &{
                let mut shown_4 = String::new();
                shown_4.push_str(" (");
                shown_4 += &shown(
                    world,
                    &item(world, &report, &text("source_filter")).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_4.push_str(")");
                Val::from(shown_4)
            })
            .await?;
        }
        let padding = op(
            world,
            Op::Sub,
            &op(
                world,
                Op::Sub,
                &Val::Int(58),
                &call(world, "builtins:len", Args::new([period_label.clone()])).await?,
            )
            .await?,
            &Val::Int(2),
        )
        .await?;
        let left_pad = op(world, Op::Floor, &padding, &Val::Int(2)).await?;
        let mut lines = list(vec![
            text(""),
            text("  ╔══════════════════════════════════════════════════════════╗"),
            text("  ║                    📊 Hermes Insights                    ║"),
            {
                let mut shown_5 = String::new();
                shown_5.push_str("  ║");
                shown_5 += &shown(
                    world,
                    &op(world, Op::Mul, &text(" "), &left_pad).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_5.push_str(" ");
                shown_5 += &shown(world, &period_label, ' ', "").await?;
                shown_5.push_str(" ");
                shown_5 += &shown(
                    world,
                    &op(
                        world,
                        Op::Mul,
                        &text(" "),
                        &op(world, Op::Sub, &padding, &left_pad).await?,
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_5.push_str("║");
                Val::from(shown_5)
            },
            text("  ╚══════════════════════════════════════════════════════════╝"),
            text(""),
        ]);
        let mut start = Val::None;
        let mut end = Val::None;
        if (!{
            start = call(
                world,
                "agent.insights:coerce_epoch",
                Args::new([world
                    .call(&o, "get", Args::new([text("date_range_start")]))
                    .await?]),
            )
            .await?;
            start.clone()
        }
        .is_none())
            && (!{
                end = call(
                    world,
                    "agent.insights:coerce_epoch",
                    Args::new([world
                        .call(&o, "get", Args::new([text("date_range_end")]))
                        .await?]),
                )
                .await?;
                end.clone()
            }
            .is_none())
        {
            let start_str = call(
                world,
                "agent.insights:safe_strftime",
                Args::new([
                    world
                        .call(
                            &world.look_up("agent.insights:datetime").await?,
                            "fromtimestamp",
                            Args::new([start.clone()]),
                        )
                        .await?,
                    text("%b %d, %Y"),
                ]),
            )
            .await?;
            let end_str = call(
                world,
                "agent.insights:safe_strftime",
                Args::new([
                    world
                        .call(
                            &world.look_up("agent.insights:datetime").await?,
                            "fromtimestamp",
                            Args::new([end.clone()]),
                        )
                        .await?,
                    text("%b %d, %Y"),
                ]),
            )
            .await?;
            lines = change(
                world,
                Op::Add,
                &lines,
                &list(vec![
                    {
                        let mut shown_6 = String::new();
                        shown_6.push_str("  Period: ");
                        shown_6 += &shown(world, &start_str, ' ', "").await?;
                        shown_6.push_str(" — ");
                        shown_6 += &shown(world, &end_str, ' ', "").await?;
                        Val::from(shown_6)
                    },
                    text(""),
                ]),
            )
            .await?;
        }
        lines = change(
            world,
            Op::Add,
            &lines,
            &op(
                world,
                Op::Add,
                &world
                    .call(&this, "_section", Args::new([text("📋 Overview")]))
                    .await?,
                &list(vec![
                    {
                        let mut shown_7 = String::new();
                        shown_7.push_str("  Sessions:          ");
                        shown_7 += &shown(
                            world,
                            &item(world, &o, &text("total_sessions")).await?,
                            ' ',
                            "<12",
                        )
                        .await?;
                        shown_7.push_str("  Messages:        ");
                        shown_7 += &shown(
                            world,
                            &item(world, &o, &text("total_messages")).await?,
                            ' ',
                            ",",
                        )
                        .await?;
                        Val::from(shown_7)
                    },
                    {
                        let mut shown_8 = String::new();
                        shown_8.push_str("  Tool calls:        ");
                        shown_8 += &shown(
                            world,
                            &item(world, &o, &text("total_tool_calls")).await?,
                            ' ',
                            "<12,",
                        )
                        .await?;
                        shown_8.push_str("  User messages:   ");
                        shown_8 += &shown(
                            world,
                            &item(world, &o, &text("user_messages")).await?,
                            ' ',
                            ",",
                        )
                        .await?;
                        Val::from(shown_8)
                    },
                    {
                        let mut shown_9 = String::new();
                        shown_9.push_str("  Input tokens:      ");
                        shown_9 += &shown(
                            world,
                            &item(world, &o, &text("total_input_tokens")).await?,
                            ' ',
                            "<12,",
                        )
                        .await?;
                        shown_9.push_str("  Output tokens:   ");
                        shown_9 += &shown(
                            world,
                            &item(world, &o, &text("total_output_tokens")).await?,
                            ' ',
                            ",",
                        )
                        .await?;
                        Val::from(shown_9)
                    },
                    {
                        let mut shown_10 = String::new();
                        shown_10.push_str("  Total tokens:      ");
                        shown_10 += &shown(
                            world,
                            &item(world, &o, &text("total_tokens")).await?,
                            ' ',
                            ",",
                        )
                        .await?;
                        Val::from(shown_10)
                    },
                ]),
            )
            .await?,
        )
        .await?;
        if ordered(
            world,
            &item(world, &o, &text("total_hours")).await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_11 = String::new();
                        shown_11.push_str("  Active time:       ~");
                        shown_11 += &shown(
                            world,
                            &call(
                                world,
                                "agent.insights:format_duration_compact",
                                Args::new([op(
                                    world,
                                    Op::Mul,
                                    &item(world, &o, &text("total_hours")).await?,
                                    &Val::Int(3600),
                                )
                                .await?]),
                            )
                            .await?,
                            ' ',
                            "<11",
                        )
                        .await?;
                        shown_11.push_str("  Avg session:     ~");
                        shown_11 += &shown(
                            world,
                            &call(
                                world,
                                "agent.insights:format_duration_compact",
                                Args::new([item(world, &o, &text("avg_session_duration")).await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_11)
                    }]),
                )
                .await?;
        }
        lines = change(
            world,
            Op::Add,
            &lines,
            &list(vec![
                {
                    let mut shown_12 = String::new();
                    shown_12.push_str("  Avg msgs/session:  ");
                    shown_12 += &shown(
                        world,
                        &item(world, &o, &text("avg_messages_per_session")).await?,
                        ' ',
                        ".1f",
                    )
                    .await?;
                    Val::from(shown_12)
                },
                text(""),
            ]),
        )
        .await?;
        let cost_lines = world.call(&this, "_cost_lines", Args::new([o.clone(), Val::tuple([text("  Estimated:          {}"), text("  Included:           {} session(s) (subscription — no provider invoice)"), text("  Unknown:            {} session(s) (no pricing data)")])])).await?;
        if world.is_true(&cost_lines).await? {
            lines = change(
                world,
                Op::Add,
                &lines,
                &op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &world
                            .call(&this, "_section", Args::new([text("💰 Cost")]))
                            .await?,
                        &cost_lines,
                    )
                    .await?,
                    &list(vec![text("")]),
                )
                .await?,
            )
            .await?;
        }
        if world
            .is_true(&item(world, &report, &text("models")).await?)
            .await?
        {
            lines = change(
                world,
                Op::Add,
                &lines,
                &op(
                    world,
                    Op::Add,
                    &world
                        .call(&this, "_section", Args::new([text("🤖 Models Used")]))
                        .await?,
                    &list(vec![{
                        let mut shown_13 = String::new();
                        shown_13.push_str("  ");
                        shown_13 += &shown(world, &text("Model"), ' ', "<30").await?;
                        shown_13.push_str(" ");
                        shown_13 += &shown(world, &text("Sessions"), ' ', ">8").await?;
                        shown_13.push_str(" ");
                        shown_13 += &shown(world, &text("Tokens"), ' ', ">12").await?;
                        Val::from(shown_13)
                    }]),
                )
                .await?,
            )
            .await?;
            lines = change(
                world,
                Op::Add,
                &lines,
                &op(
                    world,
                    Op::Add,
                    &list({
                        let mut all_14 = Vec::new();
                        let mut each_15 =
                            Each::of(world, &item(world, &report, &text("models")).await?).await?;
                        while let Some(thing_16) = each_15.next(world).await? {
                            let m = thing_16;
                            all_14.push({
                                let mut shown_17 = String::new();
                                shown_17.push_str("  ");
                                shown_17 += &shown(
                                    world,
                                    &item(
                                        world,
                                        &item(world, &m, &text("model")).await?,
                                        &slice(world, Val::None, Val::Int(28), Val::None).await?,
                                    )
                                    .await?,
                                    ' ',
                                    "<30",
                                )
                                .await?;
                                shown_17.push_str(" ");
                                shown_17 += &shown(
                                    world,
                                    &item(world, &m, &text("sessions")).await?,
                                    ' ',
                                    ">8",
                                )
                                .await?;
                                shown_17.push_str(" ");
                                shown_17 += &shown(
                                    world,
                                    &item(world, &m, &text("total_tokens")).await?,
                                    ' ',
                                    ">12,",
                                )
                                .await?;
                                Val::from(shown_17)
                            });
                        }
                        all_14
                    }),
                    &list(vec![text("")]),
                )
                .await?,
            )
            .await?;
        }
        let platforms = item(world, &report, &text("platforms")).await?;
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([platforms.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?)
            || (world.is_true(&platforms).await?
                && (!equal(
                    world,
                    &item(
                        world,
                        &item(world, &platforms, &Val::Int(0)).await?,
                        &text("platform"),
                    )
                    .await?,
                    &text("cli"),
                )
                .await?))
        {
            lines = change(
                world,
                Op::Add,
                &lines,
                &op(
                    world,
                    Op::Add,
                    &world
                        .call(&this, "_section", Args::new([text("📱 Platforms")]))
                        .await?,
                    &list(vec![{
                        let mut shown_18 = String::new();
                        shown_18.push_str("  ");
                        shown_18 += &shown(world, &text("Platform"), ' ', "<14").await?;
                        shown_18.push_str(" ");
                        shown_18 += &shown(world, &text("Sessions"), ' ', ">8").await?;
                        shown_18.push_str(" ");
                        shown_18 += &shown(world, &text("Messages"), ' ', ">10").await?;
                        shown_18.push_str(" ");
                        shown_18 += &shown(world, &text("Tokens"), ' ', ">14").await?;
                        Val::from(shown_18)
                    }]),
                )
                .await?,
            )
            .await?;
            lines = change(
                world,
                Op::Add,
                &lines,
                &op(
                    world,
                    Op::Add,
                    &list({
                        let mut all_19 = Vec::new();
                        let mut each_20 = Each::of(world, &platforms).await?;
                        while let Some(thing_21) = each_20.next(world).await? {
                            let p = thing_21;
                            all_19.push({
                                let mut shown_22 = String::new();
                                shown_22.push_str("  ");
                                shown_22 += &shown(
                                    world,
                                    &item(world, &p, &text("platform")).await?,
                                    ' ',
                                    "<14",
                                )
                                .await?;
                                shown_22.push_str(" ");
                                shown_22 += &shown(
                                    world,
                                    &item(world, &p, &text("sessions")).await?,
                                    ' ',
                                    ">8",
                                )
                                .await?;
                                shown_22.push_str(" ");
                                shown_22 += &shown(
                                    world,
                                    &item(world, &p, &text("messages")).await?,
                                    ' ',
                                    ">10,",
                                )
                                .await?;
                                shown_22.push_str(" ");
                                shown_22 += &shown(
                                    world,
                                    &item(world, &p, &text("total_tokens")).await?,
                                    ' ',
                                    ">14,",
                                )
                                .await?;
                                Val::from(shown_22)
                            });
                        }
                        all_19
                    }),
                    &list(vec![text("")]),
                )
                .await?,
            )
            .await?;
        }
        if world
            .is_true(&item(world, &report, &text("tools")).await?)
            .await?
        {
            lines = change(
                world,
                Op::Add,
                &lines,
                &op(
                    world,
                    Op::Add,
                    &world
                        .call(&this, "_section", Args::new([text("🔧 Top Tools")]))
                        .await?,
                    &list(vec![{
                        let mut shown_23 = String::new();
                        shown_23.push_str("  ");
                        shown_23 += &shown(world, &text("Tool"), ' ', "<28").await?;
                        shown_23.push_str(" ");
                        shown_23 += &shown(world, &text("Calls"), ' ', ">8").await?;
                        shown_23.push_str(" ");
                        shown_23 += &shown(world, &text("%"), ' ', ">8").await?;
                        Val::from(shown_23)
                    }]),
                )
                .await?,
            )
            .await?;
            lines = change(
                world,
                Op::Add,
                &lines,
                &list({
                    let mut all_24 = Vec::new();
                    let mut each_25 = Each::of(
                        world,
                        &item(
                            world,
                            &item(world, &report, &text("tools")).await?,
                            &slice(world, Val::None, Val::Int(15), Val::None).await?,
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_26) = each_25.next(world).await? {
                        let t = thing_26;
                        all_24.push({
                            let mut shown_27 = String::new();
                            shown_27.push_str("  ");
                            shown_27 +=
                                &shown(world, &item(world, &t, &text("tool")).await?, ' ', "<28")
                                    .await?;
                            shown_27.push_str(" ");
                            shown_27 +=
                                &shown(world, &item(world, &t, &text("count")).await?, ' ', ">8,")
                                    .await?;
                            shown_27.push_str(" ");
                            shown_27 += &shown(
                                world,
                                &item(world, &t, &text("percentage")).await?,
                                ' ',
                                ">7.1f",
                            )
                            .await?;
                            shown_27.push_str("%");
                            Val::from(shown_27)
                        });
                    }
                    all_24
                }),
            )
            .await?;
            if ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([item(world, &report, &text("tools")).await?]),
                )
                .await?,
                &Val::Int(15),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([{
                            let mut shown_28 = String::new();
                            shown_28.push_str("  ... and ");
                            shown_28 += &shown(
                                world,
                                &op(
                                    world,
                                    Op::Sub,
                                    &call(
                                        world,
                                        "builtins:len",
                                        Args::new([item(world, &report, &text("tools")).await?]),
                                    )
                                    .await?,
                                    &Val::Int(15),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_28.push_str(" more tools");
                            Val::from(shown_28)
                        }]),
                    )
                    .await?;
            }
            world.call(&lines, "append", Args::new([text("")])).await?;
        }
        let skills = world
            .call(
                &report,
                "get",
                Args::new([text("skills"), NewDict::default().done()]),
            )
            .await?;
        let top_skills = world
            .call(
                &skills,
                "get",
                Args::new([text("top_skills"), list(vec![])]),
            )
            .await?;
        if world.is_true(&top_skills).await? {
            lines = change(
                world,
                Op::Add,
                &lines,
                &op(
                    world,
                    Op::Add,
                    &world
                        .call(&this, "_section", Args::new([text("🧠 Top Skills")]))
                        .await?,
                    &list(vec![{
                        let mut shown_29 = String::new();
                        shown_29.push_str("  ");
                        shown_29 += &shown(world, &text("Skill"), ' ', "<28").await?;
                        shown_29.push_str(" ");
                        shown_29 += &shown(world, &text("Loads"), ' ', ">7").await?;
                        shown_29.push_str(" ");
                        shown_29 += &shown(world, &text("Edits"), ' ', ">7").await?;
                        shown_29.push_str(" ");
                        shown_29 += &shown(world, &text("Last used"), ' ', ">11").await?;
                        Val::from(shown_29)
                    }]),
                )
                .await?,
            )
            .await?;
            let mut each_30 = Each::of(
                world,
                &item(
                    world,
                    &top_skills,
                    &slice(world, Val::None, Val::Int(10), Val::None).await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_31) = each_30.next(world).await? {
                let skill = thing_31;
                let last_used = if world
                    .is_true(
                        &world
                            .call(&skill, "get", Args::new([text("last_used_at")]))
                            .await?,
                    )
                    .await?
                {
                    call(
                        world,
                        "agent.insights:_day",
                        Args::new([world
                            .call(&skill, "get", Args::new([text("last_used_at")]))
                            .await?]),
                    )
                    .await?
                } else {
                    text("—")
                };
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([{
                            let mut shown_32 = String::new();
                            shown_32.push_str("  ");
                            shown_32 += &shown(
                                world,
                                &item(
                                    world,
                                    &item(world, &skill, &text("skill")).await?,
                                    &slice(world, Val::None, Val::Int(28), Val::None).await?,
                                )
                                .await?,
                                ' ',
                                "<28",
                            )
                            .await?;
                            shown_32.push_str(" ");
                            shown_32 += &shown(
                                world,
                                &item(world, &skill, &text("view_count")).await?,
                                ' ',
                                ">7,",
                            )
                            .await?;
                            shown_32.push_str(" ");
                            shown_32 += &shown(
                                world,
                                &item(world, &skill, &text("manage_count")).await?,
                                ' ',
                                ">7,",
                            )
                            .await?;
                            shown_32.push_str(" ");
                            shown_32 += &shown(world, &last_used, ' ', ">11").await?;
                            Val::from(shown_32)
                        }]),
                    )
                    .await?;
            }
            let summary = world
                .call(
                    &skills,
                    "get",
                    Args::new([text("summary"), NewDict::default().done()]),
                )
                .await?;
            lines = change(
                world,
                Op::Add,
                &lines,
                &list(vec![
                    {
                        let mut shown_33 = String::new();
                        shown_33.push_str("  Distinct skills: ");
                        shown_33 += &shown(
                            world,
                            &world
                                .call(
                                    &summary,
                                    "get",
                                    Args::new([text("distinct_skills_used"), Val::Int(0)]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_33.push_str("  Loads: ");
                        shown_33 += &shown(
                            world,
                            &world
                                .call(
                                    &summary,
                                    "get",
                                    Args::new([text("total_skill_loads"), Val::Int(0)]),
                                )
                                .await?,
                            ' ',
                            ",",
                        )
                        .await?;
                        shown_33.push_str("  Edits: ");
                        shown_33 += &shown(
                            world,
                            &world
                                .call(
                                    &summary,
                                    "get",
                                    Args::new([text("total_skill_edits"), Val::Int(0)]),
                                )
                                .await?,
                            ' ',
                            ",",
                        )
                        .await?;
                        Val::from(shown_33)
                    },
                    text(""),
                ]),
            )
            .await?;
        }
        let act = world
            .call(
                &report,
                "get",
                Args::new([text("activity"), NewDict::default().done()]),
            )
            .await?;
        if world
            .is_true(&world.call(&act, "get", Args::new([text("by_day")])).await?)
            .await?
        {
            lines = change(
                world,
                Op::Add,
                &lines,
                &world
                    .call(&this, "_section", Args::new([text("📅 Activity Patterns")]))
                    .await?,
            )
            .await?;
            let bars = call(
                world,
                "agent.insights:_bar_chart",
                Args::new([list({
                    let mut all_34 = Vec::new();
                    let mut each_35 =
                        Each::of(world, &item(world, &act, &text("by_day")).await?).await?;
                    while let Some(thing_36) = each_35.next(world).await? {
                        let d = thing_36;
                        all_34.push(item(world, &d, &text("count")).await?);
                    }
                    all_34
                })])
                .with("max_width", Val::Int(15)),
            )
            .await?;
            lines = change(
                world,
                Op::Add,
                &lines,
                &op(
                    world,
                    Op::Add,
                    &list({
                        let mut all_37 = Vec::new();
                        let mut each_38 = Each::of(
                            world,
                            &call(
                                world,
                                "builtins:zip",
                                Args::new([
                                    bars.clone(),
                                    item(world, &act, &text("by_day")).await?,
                                ]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_39) = each_38.next(world).await? {
                            let [part_40, part_41] = unpack(world, &thing_39).await?;
                            let bar = part_40;
                            let d = part_41;
                            all_37.push({
                                let mut shown_42 = String::new();
                                shown_42.push_str("  ");
                                shown_42 +=
                                    &shown(world, &item(world, &d, &text("day")).await?, ' ', "")
                                        .await?;
                                shown_42.push_str("  ");
                                shown_42 += &shown(world, &bar, ' ', "<15").await?;
                                shown_42.push_str(" ");
                                shown_42 +=
                                    &shown(world, &item(world, &d, &text("count")).await?, ' ', "")
                                        .await?;
                                Val::from(shown_42)
                            });
                        }
                        all_37
                    }),
                    &list(vec![text("")]),
                )
                .await?,
            )
            .await?;
            let busy_hours = item(world, &list({ let mut all_43 = Vec::new();
let mut each_44 = Each::of(world, &call(world, "builtins:sorted", Args::new([item(world, &act, &text("by_hour")).await?]).with("key", world.closure("agent.insights:InsightsEngine.format_terminal.<locals>.<lambda>", &[], insights_engine_format_terminal_lambda, vec![Param { name: "x", kind: "", default: None }], &[])).with("reverse", Val::Bool(true))).await?).await?;
while let Some(thing_45) = each_44.next(world).await? {
let h = thing_45;
if !(ordered(world, &item(world, &h, &text("count")).await?, &Val::Int(0), std::cmp::Ordering::is_gt).await?) { continue; }
all_43.push(h.clone());
}
all_43 }), &slice(world, Val::None, Val::Int(5), Val::None).await?).await?;
            if world.is_true(&busy_hours).await? {
                let hour_strs = list({
                    let mut all_46 = Vec::new();
                    let mut each_47 = Each::of(world, &busy_hours).await?;
                    while let Some(thing_48) = each_47.next(world).await? {
                        let h = thing_48;
                        all_46.push({
                            let mut shown_49 = String::new();
                            shown_49 += &shown(
                                world,
                                &call(
                                    world,
                                    "agent.insights:_hour12",
                                    Args::new([item(world, &h, &text("hour")).await?]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_49.push_str(" (");
                            shown_49 +=
                                &shown(world, &item(world, &h, &text("count")).await?, ' ', "")
                                    .await?;
                            shown_49.push_str(")");
                            Val::from(shown_49)
                        });
                    }
                    all_46
                });
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([{
                            let mut shown_50 = String::new();
                            shown_50.push_str("  Peak hours: ");
                            shown_50 += &shown(
                                world,
                                &world
                                    .call(&text(", "), "join", Args::new([hour_strs.clone()]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_50)
                        }]),
                    )
                    .await?;
            }
            if world
                .is_true(
                    &world
                        .call(&act, "get", Args::new([text("active_days")]))
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([{
                            let mut shown_51 = String::new();
                            shown_51.push_str("  Active days: ");
                            shown_51 += &shown(
                                world,
                                &item(world, &act, &text("active_days")).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_51)
                        }]),
                    )
                    .await?;
            }
            if world
                .is_true(
                    &world
                        .call(&act, "get", Args::new([text("max_streak")]))
                        .await?,
                )
                .await?
                && (ordered(
                    world,
                    &item(world, &act, &text("max_streak")).await?,
                    &Val::Int(1),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([{
                            let mut shown_52 = String::new();
                            shown_52.push_str("  Best streak: ");
                            shown_52 += &shown(
                                world,
                                &item(world, &act, &text("max_streak")).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_52.push_str(" consecutive days");
                            Val::from(shown_52)
                        }]),
                    )
                    .await?;
            }
            world.call(&lines, "append", Args::new([text("")])).await?;
        }
        if world
            .is_true(
                &world
                    .call(&report, "get", Args::new([text("top_sessions")]))
                    .await?,
            )
            .await?
        {
            lines = change(
                world,
                Op::Add,
                &lines,
                &world
                    .call(&this, "_section", Args::new([text("🏆 Notable Sessions")]))
                    .await?,
            )
            .await?;
            lines = change(
                world,
                Op::Add,
                &lines,
                &op(
                    world,
                    Op::Add,
                    &list({
                        let mut all_53 = Vec::new();
                        let mut each_54 =
                            Each::of(world, &item(world, &report, &text("top_sessions")).await?)
                                .await?;
                        while let Some(thing_55) = each_54.next(world).await? {
                            let ts = thing_55;
                            all_53.push({
                                let mut shown_56 = String::new();
                                shown_56.push_str("  ");
                                shown_56 += &shown(
                                    world,
                                    &item(world, &ts, &text("label")).await?,
                                    ' ',
                                    "<20",
                                )
                                .await?;
                                shown_56.push_str(" ");
                                shown_56 += &shown(
                                    world,
                                    &item(world, &ts, &text("value")).await?,
                                    ' ',
                                    "<18",
                                )
                                .await?;
                                shown_56.push_str(" (");
                                shown_56 +=
                                    &shown(world, &item(world, &ts, &text("date")).await?, ' ', "")
                                        .await?;
                                shown_56.push_str(", ");
                                shown_56 += &shown(
                                    world,
                                    &item(world, &ts, &text("session_id")).await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_56.push_str(")");
                                Val::from(shown_56)
                            });
                        }
                        all_53
                    }),
                    &list(vec![text("")]),
                )
                .await?,
            )
            .await?;
        }
        world
            .call(&text("\n"), "join", Args::new([lines.clone()]))
            .await
    })
}

/// `agent.insights:InsightsEngine.format_terminal.<locals>.<lambda>`
fn insights_engine_format_terminal_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let x = locals.take("x");
        Ok(item(world, &x, &text("count")).await?)
    })
}

/// `agent.insights:InsightsEngine.format_gateway`
fn insights_engine_format_gateway(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let report = locals.take("report");
        if world
            .is_true(
                &world
                    .call(&report, "get", Args::new([text("empty")]))
                    .await?,
            )
            .await?
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("No sessions found in the last ");
                shown_1 += &shown(
                    world,
                    &world
                        .call(&report, "get", Args::new([text("days"), Val::Int(30)]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" days.");
                Val::from(shown_1)
            });
        }
        let o = item(world, &report, &text("overview")).await?;
        let mut lines = list(vec![
            {
                let mut shown_2 = String::new();
                shown_2.push_str("📊 **Hermes Insights** — Last ");
                shown_2 +=
                    &shown(world, &item(world, &report, &text("days")).await?, ' ', "").await?;
                shown_2.push_str(" days\n");
                Val::from(shown_2)
            },
            {
                let mut shown_3 = String::new();
                shown_3.push_str("**Sessions:** ");
                shown_3 += &shown(
                    world,
                    &item(world, &o, &text("total_sessions")).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_3.push_str(" | **Messages:** ");
                shown_3 += &shown(
                    world,
                    &item(world, &o, &text("total_messages")).await?,
                    ' ',
                    ",",
                )
                .await?;
                shown_3.push_str(" | **Tool calls:** ");
                shown_3 += &shown(
                    world,
                    &item(world, &o, &text("total_tool_calls")).await?,
                    ' ',
                    ",",
                )
                .await?;
                Val::from(shown_3)
            },
            {
                let mut shown_4 = String::new();
                shown_4.push_str("**Tokens:** ");
                shown_4 += &shown(
                    world,
                    &item(world, &o, &text("total_tokens")).await?,
                    ' ',
                    ",",
                )
                .await?;
                shown_4.push_str(" (in: ");
                shown_4 += &shown(
                    world,
                    &item(world, &o, &text("total_input_tokens")).await?,
                    ' ',
                    ",",
                )
                .await?;
                shown_4.push_str(" / out: ");
                shown_4 += &shown(
                    world,
                    &item(world, &o, &text("total_output_tokens")).await?,
                    ' ',
                    ",",
                )
                .await?;
                shown_4.push_str(")");
                Val::from(shown_4)
            },
        ]);
        if ordered(
            world,
            &item(world, &o, &text("total_hours")).await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("**Active time:** ~");
                        shown_5 += &shown(
                            world,
                            &call(
                                world,
                                "agent.insights:format_duration_compact",
                                Args::new([op(
                                    world,
                                    Op::Mul,
                                    &item(world, &o, &text("total_hours")).await?,
                                    &Val::Int(3600),
                                )
                                .await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_5.push_str(" | **Avg session:** ~");
                        shown_5 += &shown(
                            world,
                            &call(
                                world,
                                "agent.insights:format_duration_compact",
                                Args::new([item(world, &o, &text("avg_session_duration")).await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_5)
                    }]),
                )
                .await?;
        }
        world.call(&lines, "append", Args::new([text("")])).await?;
        let cost_parts = world
            .call(
                &this,
                "_cost_lines",
                Args::new([
                    o.clone(),
                    Val::tuple([
                        text("{} estimated"),
                        text("{} included (subscription)"),
                        text("{} unknown"),
                    ]),
                ]),
            )
            .await?;
        if world.is_true(&cost_parts).await? {
            lines = change(
                world,
                Op::Add,
                &lines,
                &list(vec![
                    {
                        let mut shown_6 = String::new();
                        shown_6.push_str("**Cost:** ");
                        shown_6 += &shown(
                            world,
                            &world
                                .call(&text(" | "), "join", Args::new([cost_parts.clone()]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_6)
                    },
                    text(""),
                ]),
            )
            .await?;
        }
        if world
            .is_true(&item(world, &report, &text("models")).await?)
            .await?
        {
            lines = change(
                world,
                Op::Add,
                &lines,
                &op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &list(vec![text("**🤖 Models:**")]),
                        &list({
                            let mut all_7 = Vec::new();
                            let mut each_8 = Each::of(
                                world,
                                &item(
                                    world,
                                    &item(world, &report, &text("models")).await?,
                                    &slice(world, Val::None, Val::Int(5), Val::None).await?,
                                )
                                .await?,
                            )
                            .await?;
                            while let Some(thing_9) = each_8.next(world).await? {
                                let m = thing_9;
                                all_7.push({
                                    let mut shown_10 = String::new();
                                    shown_10.push_str("  ");
                                    shown_10 += &shown(
                                        world,
                                        &item(
                                            world,
                                            &item(world, &m, &text("model")).await?,
                                            &slice(world, Val::None, Val::Int(25), Val::None)
                                                .await?,
                                        )
                                        .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_10.push_str(" — ");
                                    shown_10 += &shown(
                                        world,
                                        &item(world, &m, &text("sessions")).await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_10.push_str(" sessions, ");
                                    shown_10 += &shown(
                                        world,
                                        &item(world, &m, &text("total_tokens")).await?,
                                        ' ',
                                        ",",
                                    )
                                    .await?;
                                    shown_10.push_str(" tokens");
                                    Val::from(shown_10)
                                });
                            }
                            all_7
                        }),
                    )
                    .await?,
                    &list(vec![text("")]),
                )
                .await?,
            )
            .await?;
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([item(world, &report, &text("platforms")).await?]),
            )
            .await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            lines = change(
                world,
                Op::Add,
                &lines,
                &op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &list(vec![text("**📱 Platforms:**")]),
                        &list({
                            let mut all_11 = Vec::new();
                            let mut each_12 =
                                Each::of(world, &item(world, &report, &text("platforms")).await?)
                                    .await?;
                            while let Some(thing_13) = each_12.next(world).await? {
                                let p = thing_13;
                                all_11.push({
                                    let mut shown_14 = String::new();
                                    shown_14.push_str("  ");
                                    shown_14 += &shown(
                                        world,
                                        &item(world, &p, &text("platform")).await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_14.push_str(" — ");
                                    shown_14 += &shown(
                                        world,
                                        &item(world, &p, &text("sessions")).await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_14.push_str(" sessions, ");
                                    shown_14 += &shown(
                                        world,
                                        &item(world, &p, &text("messages")).await?,
                                        ' ',
                                        ",",
                                    )
                                    .await?;
                                    shown_14.push_str(" msgs");
                                    Val::from(shown_14)
                                });
                            }
                            all_11
                        }),
                    )
                    .await?,
                    &list(vec![text("")]),
                )
                .await?,
            )
            .await?;
        }
        if world
            .is_true(&item(world, &report, &text("tools")).await?)
            .await?
        {
            lines = change(
                world,
                Op::Add,
                &lines,
                &op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &list(vec![text("**🔧 Top Tools:**")]),
                        &list({
                            let mut all_15 = Vec::new();
                            let mut each_16 = Each::of(
                                world,
                                &item(
                                    world,
                                    &item(world, &report, &text("tools")).await?,
                                    &slice(world, Val::None, Val::Int(8), Val::None).await?,
                                )
                                .await?,
                            )
                            .await?;
                            while let Some(thing_17) = each_16.next(world).await? {
                                let t = thing_17;
                                all_15.push({
                                    let mut shown_18 = String::new();
                                    shown_18.push_str("  ");
                                    shown_18 += &shown(
                                        world,
                                        &item(world, &t, &text("tool")).await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_18.push_str(" — ");
                                    shown_18 += &shown(
                                        world,
                                        &item(world, &t, &text("count")).await?,
                                        ' ',
                                        ",",
                                    )
                                    .await?;
                                    shown_18.push_str(" calls (");
                                    shown_18 += &shown(
                                        world,
                                        &item(world, &t, &text("percentage")).await?,
                                        ' ',
                                        ".1f",
                                    )
                                    .await?;
                                    shown_18.push_str("%)");
                                    Val::from(shown_18)
                                });
                            }
                            all_15
                        }),
                    )
                    .await?,
                    &list(vec![text("")]),
                )
                .await?,
            )
            .await?;
        }
        let skills = world
            .call(
                &report,
                "get",
                Args::new([text("skills"), NewDict::default().done()]),
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(&skills, "get", Args::new([text("top_skills")]))
                    .await?,
            )
            .await?
        {
            world
                .call(&lines, "append", Args::new([text("**🧠 Top Skills:**")]))
                .await?;
            let mut each_19 = Each::of(
                world,
                &item(
                    world,
                    &item(world, &skills, &text("top_skills")).await?,
                    &slice(world, Val::None, Val::Int(5), Val::None).await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_20) = each_19.next(world).await? {
                let skill = thing_20;
                let suffix = if world
                    .is_true(
                        &world
                            .call(&skill, "get", Args::new([text("last_used_at")]))
                            .await?,
                    )
                    .await?
                {
                    {
                        let mut shown_21 = String::new();
                        shown_21.push_str(", last used ");
                        shown_21 += &shown(
                            world,
                            &call(
                                world,
                                "agent.insights:_day",
                                Args::new([item(world, &skill, &text("last_used_at")).await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_21)
                    }
                } else {
                    text("")
                };
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([{
                            let mut shown_22 = String::new();
                            shown_22.push_str("  ");
                            shown_22 +=
                                &shown(world, &item(world, &skill, &text("skill")).await?, ' ', "")
                                    .await?;
                            shown_22.push_str(" — ");
                            shown_22 += &shown(
                                world,
                                &item(world, &skill, &text("view_count")).await?,
                                ' ',
                                ",",
                            )
                            .await?;
                            shown_22.push_str(" loads, ");
                            shown_22 += &shown(
                                world,
                                &item(world, &skill, &text("manage_count")).await?,
                                ' ',
                                ",",
                            )
                            .await?;
                            shown_22.push_str(" edits");
                            shown_22 += &shown(world, &suffix, ' ', "").await?;
                            Val::from(shown_22)
                        }]),
                    )
                    .await?;
            }
            world.call(&lines, "append", Args::new([text("")])).await?;
        }
        let act = world
            .call(
                &report,
                "get",
                Args::new([text("activity"), NewDict::default().done()]),
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(&act, "get", Args::new([text("busiest_day")]))
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(&act, "get", Args::new([text("busiest_hour")]))
                        .await?,
                )
                .await?
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_23 = String::new();
                        shown_23.push_str("**📅 Busiest:** ");
                        shown_23 += &shown(
                            world,
                            &item(
                                world,
                                &item(world, &act, &text("busiest_day")).await?,
                                &text("day"),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_23.push_str("s (");
                        shown_23 += &shown(
                            world,
                            &item(
                                world,
                                &item(world, &act, &text("busiest_day")).await?,
                                &text("count"),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_23.push_str(" sessions), ");
                        shown_23 += &shown(
                            world,
                            &call(
                                world,
                                "agent.insights:_hour12",
                                Args::new([item(
                                    world,
                                    &item(world, &act, &text("busiest_hour")).await?,
                                    &text("hour"),
                                )
                                .await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_23.push_str(" (");
                        shown_23 += &shown(
                            world,
                            &item(
                                world,
                                &item(world, &act, &text("busiest_hour")).await?,
                                &text("count"),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_23.push_str(" sessions)");
                        Val::from(shown_23)
                    }]),
                )
                .await?;
            if world
                .is_true(
                    &world
                        .call(&act, "get", Args::new([text("active_days")]))
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([{
                            let mut shown_24 = String::new();
                            shown_24.push_str("**Active days:** ");
                            shown_24 += &shown(
                                world,
                                &item(world, &act, &text("active_days")).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_24)
                        }]),
                    )
                    .await?;
            }
            if ordered(
                world,
                &world
                    .call(&act, "get", Args::new([text("max_streak"), Val::Int(0)]))
                    .await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([{
                            let mut shown_25 = String::new();
                            shown_25.push_str("**Best streak:** ");
                            shown_25 += &shown(
                                world,
                                &item(world, &act, &text("max_streak")).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_25.push_str(" consecutive days");
                            Val::from(shown_25)
                        }]),
                    )
                    .await?;
            }
        }
        world
            .call(&text("\n"), "join", Args::new([lines.clone()]))
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.insights:_fmt_est_cost", fmt_est_cost),
    code!("agent.insights:_estimate_cost", estimate_cost),
    code!("agent.insights:_bar_chart", bar_chart),
    code!("agent.insights:_short_model", short_model),
    code!("agent.insights:_parse_json", parse_json),
    code!("agent.insights:_iter_functions", iter_functions),
    code!("agent.insights:_hour12", hour12),
    code!("agent.insights:_day", day),
    code!(
        "agent.insights:InsightsEngine.__init__",
        insights_engine_init
    ),
    code!(
        "agent.insights:InsightsEngine._analytics",
        insights_engine_analytics
    ),
    code!(
        "agent.insights:InsightsEngine.generate",
        insights_engine_generate
    ),
    code!(
        "agent.insights:InsightsEngine.get_usage_breakdown",
        insights_engine_get_usage_breakdown
    ),
    code!(
        "agent.insights:InsightsEngine._get_sessions",
        insights_engine_get_sessions
    ),
    code!(
        "agent.insights:InsightsEngine._get_tool_usage",
        insights_engine_get_tool_usage
    ),
    code!(
        "agent.insights:InsightsEngine._get_skill_usage",
        insights_engine_get_skill_usage
    ),
    code!(
        "agent.insights:InsightsEngine._get_message_stats",
        insights_engine_get_message_stats
    ),
    code!(
        "agent.insights:InsightsEngine._get_model_usage",
        insights_engine_get_model_usage
    ),
    code!(
        "agent.insights:InsightsEngine._compute_overview",
        insights_engine_compute_overview
    ),
    code!(
        "agent.insights:InsightsEngine._compute_model_breakdown",
        insights_engine_compute_model_breakdown
    ),
    code!(
        "agent.insights:InsightsEngine._compute_platform_breakdown",
        insights_engine_compute_platform_breakdown
    ),
    code!(
        "agent.insights:InsightsEngine._compute_tool_breakdown",
        insights_engine_compute_tool_breakdown
    ),
    code!(
        "agent.insights:InsightsEngine._compute_skill_breakdown",
        insights_engine_compute_skill_breakdown
    ),
    code!(
        "agent.insights:InsightsEngine._compute_activity_patterns",
        insights_engine_compute_activity_patterns
    ),
    code!(
        "agent.insights:InsightsEngine.<lambda>:369",
        insights_engine_lambda
    ),
    code!(
        "agent.insights:InsightsEngine.<lambda>:370",
        insights_engine_lambda_2
    ),
    code!(
        "agent.insights:InsightsEngine.<lambda>:371",
        insights_engine_lambda_3
    ),
    code!(
        "agent.insights:InsightsEngine._compute_top_sessions",
        insights_engine_compute_top_sessions
    ),
    code!(
        "agent.insights:InsightsEngine._section",
        insights_engine_section
    ),
    code!(
        "agent.insights:InsightsEngine._cost_lines",
        insights_engine_cost_lines
    ),
    code!(
        "agent.insights:InsightsEngine.format_terminal",
        insights_engine_format_terminal
    ),
    code!(
        "agent.insights:InsightsEngine.format_gateway",
        insights_engine_format_gateway
    ),
];
