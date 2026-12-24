//! `agent.plan_limits` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.plan_limits:ModelSuggestion.to_payload`
fn model_suggestion_to_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("model"), world.get(&this, "model").await?);
            new_1.put(text("label"), world.get(&this, "label").await?);
            new_1.put(text("note"), world.get(&this, "note").await?);
            new_1.put(text("provider"), world.get(&this, "provider").await?);
            new_1.done()
        })
    })
}

/// `agent.plan_limits:CreditsOption.to_payload`
fn credits_option_to_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("action"), world.get(&this, "action").await?);
            new_1.done()
        })
    })
}

/// `agent.plan_limits:LimitHit.to_payload`
fn limit_hit_to_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("gauge_id"), world.get(&this, "gauge_id").await?);
            new_1.put(text("scope"), world.get(&this, "scope").await?);
            new_1.put(text("limit_name"), world.get(&this, "limit_name").await?);
            new_1.put(
                text("resets_at_ms"),
                world.get(&this, "resets_at_ms").await?,
            );
            new_1.put(text("message"), world.get(&this, "message").await?);
            new_1.put(
                text("suggestions"),
                list({
                    let mut all_2 = Vec::new();
                    let mut each_3 =
                        Each::of(world, &world.get(&this, "suggestions").await?).await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let s = thing_4;
                        all_2.push(world.call(&s, "to_payload", Args::default()).await?);
                    }
                    all_2
                }),
            );
            new_1.put(
                text("credits"),
                if world.is_true(&world.get(&this, "credits").await?).await? {
                    world
                        .call(
                            &world.get(&this, "credits").await?,
                            "to_payload",
                            Args::default(),
                        )
                        .await?
                } else {
                    Val::None
                },
            );
            new_1.put(
                text("current_model"),
                world.get(&this, "current_model").await?,
            );
            new_1.done()
        })
    })
}

/// `agent.plan_limits:cached_pricing`
fn cached_pricing(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let get_pricing_for_provider = world
                .look_up("hermes_cli.models_pricing:get_pricing_for_provider")
                .await?;
            return Ok(Flow::Return({
                let first_2 = world
                    .call(
                        &get_pricing_for_provider,
                        "__call__",
                        Args::new([world.look_up("agent.plan_limits:PROVIDER").await?])
                            .with("cached_only", Val::Bool(true)),
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    NewDict::default().done()
                }
            }));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.plan_limits:logger").await?,
                            "debug",
                            Args::new([text("Cached pricing unavailable")])
                                .with("exc_info", error_3.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(NewDict::default().done()));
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

/// `agent.plan_limits:_billed_elsewhere`
fn billed_elsewhere(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model = locals.take("model");
        let pricing = locals.take("pricing");
        let mut done_1 = block(async {
            let is_subscription_billed = world
                .look_up("hermes_cli.models:_is_subscription_billed")
                .await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &is_subscription_billed,
                        "__call__",
                        Args::new([world
                            .call(
                                &{
                                    let first_2 = pricing.clone();
                                    if world.is_true(&first_2).await? {
                                        first_2
                                    } else {
                                        NewDict::default().done()
                                    }
                                },
                                "get",
                                Args::new([model.clone()]),
                            )
                            .await?]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.plan_limits:logger").await?,
                            "debug",
                            Args::new([text("Subscription billing lookup failed")])
                                .with("exc_info", error_3.clone()),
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

/// `agent.plan_limits:is_free`
fn is_free(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model = locals.take("model");
        let pricing = locals.take("pricing");
        if !world.is_true(&model).await? {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &world
                    .call(&model, "endswith", Args::new([text(":free")]))
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let mut done_1 = block(async {
            let is_model_free = world.look_up("hermes_cli.models:_is_model_free").await?;
            return Ok(Flow::Return({
                let first_2 = call(world, "builtins:bool", Args::new([pricing.clone()])).await?;
                if world.is_true(&first_2).await? {
                    world
                        .call(
                            &is_model_free,
                            "__call__",
                            Args::new([model.clone(), pricing.clone()]),
                        )
                        .await?
                } else {
                    first_2
                }
            }));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.plan_limits:logger").await?,
                            "debug",
                            Args::new([text("Free-model lookup failed")])
                                .with("exc_info", error_3.clone()),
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

/// `agent.plan_limits:model_label`
fn model_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model = locals.take("model");
        let pricing = locals.take("pricing");
        let entry = world
            .call(
                &{
                    let first_1 = pricing.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                },
                "get",
                Args::new([model.clone()]),
            )
            .await?;
        let name = if world
            .is_instance(&entry, &world.name("builtins:dict")?)
            .await?
        {
            world.call(&entry, "get", Args::new([text("name")])).await?
        } else {
            Val::None
        };
        Ok(
            if world
                .is_instance(&name, &world.name("builtins:str")?)
                .await?
                && world
                    .is_true(&world.call(&name, "strip", Args::default()).await?)
                    .await?
            {
                world.call(&name, "strip", Args::default()).await?
            } else {
                model.clone()
            },
        )
    })
}

/// `agent.plan_limits:blocking_gauge`
fn blocking_gauge(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let gauges = locals.take("gauges");
        let free = locals.take("free");
        let top_tier = locals.take("top_tier");
        if world.is_true(&free).await? {
            return Ok(Val::None);
        }
        let scope_all = world.look_up("agent.usage_gauges:SCOPE_ALL").await?;
        let scope_top_tier = world.look_up("agent.usage_gauges:SCOPE_TOP_TIER").await?;
        let full = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &gauges).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let g = thing_3;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([g.clone(), text("full"), Val::Bool(false)]),
                        )
                        .await?,
                    )
                    .await?
                    && ((equal(world, &world.get(&g, "scope").await?, &scope_all).await?)
                        || ((equal(world, &world.get(&g, "scope").await?, &scope_top_tier)
                            .await?)
                            && world.is_true(&top_tier).await?)))
                {
                    continue;
                }
                all_1.push(g.clone());
            }
            all_1
        });
        Ok(if world.is_true(&full).await? {
            call(
                world,
                "builtins:max",
                Args::new([full.clone()]).with(
                    "key",
                    world.closure(
                        "agent.plan_limits:blocking_gauge.<locals>.<lambda>",
                        &[],
                        blocking_gauge_lambda,
                        vec![Param {
                            name: "g",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                ),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `agent.plan_limits:blocking_gauge.<locals>.<lambda>`
fn blocking_gauge_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let g = locals.take("g");
        Ok({
            let first_1 = world.get(&g, "resets_at_ms").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Int(0)
            }
        })
    })
}

/// `agent.plan_limits:is_blocked`
fn is_blocked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model = locals.take("model");
        let gauges = locals.take("gauges");
        let pricing = locals.take("pricing");
        Ok(Val::Bool(
            !call(
                world,
                "agent.plan_limits:blocking_gauge",
                Args::new([model.clone(), gauges.clone()])
                    .with(
                        "free",
                        call(
                            world,
                            "agent.plan_limits:is_free",
                            Args::new([model.clone(), pricing.clone()]),
                        )
                        .await?,
                    )
                    .with("top_tier", Val::Bool(false)),
            )
            .await?
            .is_none(),
        ))
    })
}

/// `agent.plan_limits:_plan_usage`
fn plan_usage(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let nous_picker_usage = world
                .look_up("hermes_cli.model_picker_usage:nous_picker_usage")
                .await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &nous_picker_usage,
                        "__call__",
                        Args::default().with("any_age", Val::Bool(true)),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.plan_limits:logger").await?,
                            "debug",
                            Args::new([text("Plan usage unavailable")])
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
        Ok(Val::None)
    })
}

/// `agent.plan_limits:_portal_free_models`
fn portal_free_models(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let m = world.look_up("hermes_cli.models").await?;
            let base = world
                .call(&m, "_resolve_nous_portal_url", Args::default())
                .await?;
            let mut payload = item(
                world,
                &{
                    let first_2 = world
                        .call(
                            &world.get(&m, "_nous_recommended_cache").await?,
                            "get",
                            Args::new([Val::tuple([
                                world
                                    .call(&m, "_pricing_profile_key", Args::default())
                                    .await?,
                                base.clone(),
                            ])]),
                        )
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        Val::tuple([Val::None])
                    }
                },
                &Val::Int(0),
            )
            .await?;
            if !world.is_true(&payload).await? {
                let disk = world
                    .call(&m, "_read_nous_recommended_disk", Args::new([base.clone()]))
                    .await?;
                payload = if world.is_true(&disk).await? {
                    item(world, &disk, &Val::Int(0)).await?
                } else {
                    Val::None
                };
            }
            let entries = if world
                .is_instance(&payload, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&payload, "get", Args::new([text("freeRecommendedModels")]))
                    .await?
            } else {
                Val::None
            };
            let mut n = Val::None;
            return Ok(Flow::Return(list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &{
                    let first_6 = entries.clone();
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        list(vec![])
                    }
                })
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let e = thing_5;
                    if !(world
                        .is_true(&{
                            n = world
                                .call(&m, "_extract_model_name", Args::new([e.clone()]))
                                .await?;
                            n.clone()
                        })
                        .await?)
                    {
                        continue;
                    }
                    all_3.push(n.clone());
                }
                all_3
            })));
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.plan_limits:logger").await?,
                            "debug",
                            Args::new([text("Portal free models unavailable")])
                                .with("exc_info", error_7.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(list(vec![])));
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

/// `agent.plan_limits:_fits_context`
fn fits_context(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model = locals.take("model");
        let needed_tokens = locals.take("needed_tokens");
        let base_url = locals.take("base_url");
        if !world.is_true(&needed_tokens).await?
            || (ordered(
                world,
                &needed_tokens,
                &Val::Int(0),
                std::cmp::Ordering::is_le,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        let mut done_1 = block(async {
            let get_model_context_length = world
                .look_up("agent.model_metadata:get_model_context_length")
                .await?;
            let ctx = world
                .call(
                    &get_model_context_length,
                    "__call__",
                    Args::new([model.clone()])
                        .with("base_url", base_url.clone())
                        .with(
                            "provider",
                            world.look_up("agent.plan_limits:PROVIDER").await?,
                        ),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(
                !world.is_true(&ctx).await?
                    || (ordered(
                        world,
                        &ctx,
                        &op(
                            world,
                            Op::Add,
                            &needed_tokens,
                            &world
                                .look_up("agent.plan_limits:_CONTEXT_HEADROOM_TOKENS")
                                .await?,
                        )
                        .await?,
                        std::cmp::Ordering::is_ge,
                    )
                    .await?),
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.plan_limits:logger").await?,
                            "debug",
                            Args::new([text("Context length lookup failed")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(true)));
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

/// `agent.plan_limits:suggest_models`
fn suggest_models(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current_model = locals.take("current_model");
        let mut gauges = locals.take("gauges");
        let pricing = locals.take("pricing");
        let featured = locals.take("featured");
        let needed_tokens = locals.take("needed_tokens");
        let base_url = locals.take("base_url");
        let limit = locals.take("limit");
        gauges = call(world, "builtins:tuple", Args::new([gauges.clone()])).await?;
        let mut pool = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &featured).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let m = thing_3;
                if !(world.is_instance(&m, &world.name("builtins:str")?).await?
                    && world.is_true(&m).await?)
                {
                    continue;
                }
                all_1.push(m.clone());
            }
            all_1
        });
        pool = change(
            world,
            Op::Add,
            &pool,
            &list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(
                    world,
                    &call(
                        world,
                        "agent.plan_limits:_portal_free_models",
                        Args::default(),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let m = thing_6;
                    if !(!contains(world, &pool, &m).await?) {
                        continue;
                    }
                    all_4.push(m.clone());
                }
                all_4
            }),
        )
        .await?;
        let out = list(vec![]);
        let mut each_7 = Each::of(world, &pool).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let model = thing_8;
            if (equal(world, &model, &current_model).await?)
                || world
                    .is_true(
                        &call(
                            world,
                            "agent.plan_limits:_billed_elsewhere",
                            Args::new([model.clone(), pricing.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                continue;
            }
            if world
                .is_true(
                    &call(
                        world,
                        "agent.plan_limits:is_blocked",
                        Args::new([model.clone(), gauges.clone(), pricing.clone()]),
                    )
                    .await?,
                )
                .await?
                || !(world
                    .is_true(
                        &call(
                            world,
                            "agent.plan_limits:_fits_context",
                            Args::new([model.clone(), needed_tokens.clone(), base_url.clone()]),
                        )
                        .await?,
                    )
                    .await?)
            {
                continue;
            }
            world
                .call(
                    &out,
                    "append",
                    Args::new([call(
                        world,
                        "agent.plan_limits:ModelSuggestion",
                        Args::default()
                            .with("model", model.clone())
                            .with(
                                "label",
                                call(
                                    world,
                                    "agent.plan_limits:model_label",
                                    Args::new([model.clone(), pricing.clone()]),
                                )
                                .await?,
                            )
                            .with(
                                "note",
                                if world
                                    .is_true(
                                        &call(
                                            world,
                                            "agent.plan_limits:is_free",
                                            Args::new([model.clone(), pricing.clone()]),
                                        )
                                        .await?,
                                    )
                                    .await?
                                {
                                    world.look_up("agent.plan_limits:NOTE_FREE").await?
                                } else {
                                    world.look_up("agent.plan_limits:NOTE_INCLUDED").await?
                                },
                            ),
                    )
                    .await?]),
                )
                .await?;
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([out.clone()])).await?,
                &limit,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                break;
            }
        }
        call(world, "builtins:tuple", Args::new([out.clone()])).await
    })
}

/// `agent.plan_limits:credits_action`
fn credits_action(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let keep_going_on_credits = locals.take("keep_going_on_credits");
        let purchased_micros = locals.take("purchased_micros");
        let has_balance = Val::Bool(
            ordered(
                world,
                &call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_1 = purchased_micros.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            Val::Int(0)
                        }
                    }]),
                )
                .await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?,
        );
        if matches!(keep_going_on_credits.clone(), Val::Bool(false)) {
            return Ok(if world.is_true(&has_balance).await? {
                world.look_up("agent.plan_limits:USE_CREDITS").await?
            } else {
                world
                    .look_up("agent.plan_limits:ADD_CREDITS_AND_KEEP_GOING")
                    .await?
            });
        }
        world.look_up("agent.plan_limits:ADD_CREDITS").await
    })
}

/// `agent.plan_limits:credits_option`
fn credits_option(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state = locals.take("state");
        if state.is_none()
            || world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([state.clone(), text("paused_reason"), Val::None]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        call(
            world,
            "agent.plan_limits:CreditsOption",
            Args::new([call(
                world,
                "agent.plan_limits:credits_action",
                Args::new([
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([state.clone(), text("keep_going_on_credits"), Val::None]),
                    )
                    .await?,
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([state.clone(), text("purchased_micros"), Val::Int(0)]),
                    )
                    .await?,
                ]),
            )
            .await?]),
        )
        .await
    })
}

/// `agent.plan_limits:limit_hit`
fn limit_hit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let message = locals.take("message");
        let needed_tokens = locals.take("needed_tokens");
        let mut done_1 = block(async {
            let state = call(
                world,
                "builtins:getattr",
                Args::new([agent.clone(), text("_credits_state"), Val::None]),
            )
            .await?;
            if state.is_none()
                || !(world
                    .is_true(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([state.clone(), text("is_usage_window"), Val::Bool(false)]),
                        )
                        .await?,
                    )
                    .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let model = call(
                world,
                "builtins:str",
                Args::new([{
                    let first_2 = call(
                        world,
                        "builtins:getattr",
                        Args::new([agent.clone(), text("model"), text("")]),
                    )
                    .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
            let base_url = call(
                world,
                "builtins:str",
                Args::new([{
                    let first_3 = call(
                        world,
                        "builtins:getattr",
                        Args::new([agent.clone(), text("base_url"), text("")]),
                    )
                    .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
            let pricing = call(
                world,
                "agent.plan_limits:cached_pricing",
                Args::new([base_url.clone()]),
            )
            .await?;
            let gauges = call(
                world,
                "builtins:tuple",
                Args::new([{
                    let first_4 = call(
                        world,
                        "builtins:getattr",
                        Args::new([state.clone(), text("gauges"), Val::tuple([])]),
                    )
                    .await?;
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        Val::tuple([])
                    }
                }]),
            )
            .await?;
            let mut g = call(
                world,
                "agent.plan_limits:blocking_gauge",
                Args::new([model.clone(), gauges.clone()])
                    .with(
                        "free",
                        call(
                            world,
                            "agent.plan_limits:is_free",
                            Args::new([model.clone(), pricing.clone()]),
                        )
                        .await?,
                    )
                    .with("top_tier", Val::Bool(false)),
            )
            .await?;
            if g.is_none() {
                let top_tier_gauge = world.look_up("agent.usage_gauges:top_tier_gauge").await?;
                let top = world
                    .call(&top_tier_gauge, "__call__", Args::new([gauges.clone()]))
                    .await?;
                g = if !top.is_none() && world.is_true(&world.get(&top, "full").await?).await? {
                    top.clone()
                } else {
                    Val::None
                };
            }
            if g.is_none() {
                return Ok(Flow::Return(Val::None));
            }
            let gauge_limit_name = world.look_up("agent.usage_gauges:gauge_limit_name").await?;
            let usage = call(world, "agent.plan_limits:_plan_usage", Args::default()).await?;
            let featured = call(
                world,
                "builtins:tuple",
                Args::new([{
                    let first_5 = call(
                        world,
                        "builtins:getattr",
                        Args::new([usage.clone(), text("featured_model_ids"), Val::tuple([])]),
                    )
                    .await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        Val::tuple([])
                    }
                }]),
            )
            .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "agent.plan_limits:LimitHit",
                    Args::default()
                        .with("gauge_id", world.get(&g, "id").await?)
                        .with("scope", world.get(&g, "scope").await?)
                        .with(
                            "limit_name",
                            world
                                .call(&gauge_limit_name, "__call__", Args::new([g.clone()]))
                                .await?,
                        )
                        .with("resets_at_ms", world.get(&g, "resets_at_ms").await?)
                        .with("message", message.clone())
                        .with("current_model", model.clone())
                        .with(
                            "credits",
                            call(
                                world,
                                "agent.plan_limits:credits_option",
                                Args::new([state.clone()]),
                            )
                            .await?,
                        )
                        .with(
                            "suggestions",
                            call(
                                world,
                                "agent.plan_limits:suggest_models",
                                Args::new([model.clone(), gauges.clone()])
                                    .with("pricing", pricing.clone())
                                    .with("featured", featured.clone())
                                    .with("needed_tokens", needed_tokens.clone())
                                    .with("base_url", base_url.clone()),
                            )
                            .await?,
                        ),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.plan_limits:logger").await?,
                            "debug",
                            Args::new([text("plan limits: limit_hit failed")])
                                .with("exc_info", error_6.clone()),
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
        Ok(Val::None)
    })
}

/// `agent.plan_limits:portal_wording`
fn portal_wording(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        world
            .call(
                &world
                    .call(
                        &world
                            .call(
                                &world
                                    .call(
                                        &text_,
                                        "replace",
                                        Args::new([
                                            text("turn on Keep going in /billing topup"),
                                            text("turn on Keep going in the Portal"),
                                        ]),
                                    )
                                    .await?,
                                "replace",
                                Args::new([
                                    text("(turn on in /billing topup)"),
                                    text("(turn on in the Portal)"),
                                ]),
                            )
                            .await?,
                        "replace",
                        Args::new([
                            text("/billing topup to add credits"),
                            text("add credits in the Portal"),
                        ]),
                    )
                    .await?,
                "replace",
                Args::new([
                    text("add credits in /billing topup"),
                    text("add credits in the Portal"),
                ]),
            )
            .await
    })
}

/// `agent.plan_limits:chat_refusal_wording`
fn chat_refusal_wording(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut text_ = locals.take("text");
        let resets_at = locals.take("resets_at");
        text_ = call(
            world,
            "agent.plan_limits:portal_wording",
            Args::new([text_.clone()]),
        )
        .await?;
        if world
            .is_instance(
                &resets_at,
                &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
            )
            .await?
            && !(world
                .is_instance(&resets_at, &world.name("builtins:bool")?)
                .await?)
            && (ordered(world, &resets_at, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
        {
            let mut done_1 = block(async {
                let format_window_reset = world
                    .look_up("agent.credits_tracker:format_window_reset")
                    .await?;
                let compact_duration = world
                    .look_up("hermes_cli.model_picker_usage:compact_duration")
                    .await?;
                let ms = call(
                    world,
                    "builtins:round",
                    Args::new([op(world, Op::Mul, &resets_at, &Val::Int(1000)).await?]),
                )
                .await?;
                let mut left = Val::None;
                if world
                    .is_true(&{
                        left = world
                            .call(&compact_duration, "__call__", Args::new([ms.clone()]))
                            .await?;
                        left.clone()
                    })
                    .await?
                {
                    text_ = world
                        .call(
                            &text_,
                            "replace",
                            Args::new([
                                {
                                    let mut shown_2 = String::new();
                                    shown_2.push_str("resets ");
                                    shown_2 += &shown(
                                        world,
                                        &world
                                            .call(
                                                &format_window_reset,
                                                "__call__",
                                                Args::new([ms.clone()]),
                                            )
                                            .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_2)
                                },
                                {
                                    let mut shown_3 = String::new();
                                    shown_3.push_str("resets in ");
                                    shown_3 += &shown(world, &left, ' ', "").await?;
                                    Val::from(shown_3)
                                },
                            ]),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_1 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
                        world
                            .call(
                                &world.look_up("agent.plan_limits:logger").await?,
                                "debug",
                                Args::new([text("chat reset wording failed")])
                                    .with("exc_info", error_4.clone()),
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
        Ok(text_.clone())
    })
}

/// `agent.plan_limits:suggestion_phrase`
fn suggestion_phrase(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &world.get(&s, "label").await?, ' ', "").await?;
            shown_1.push_str(" (");
            shown_1 += &shown(world, &world.get(&s, "note").await?, ' ', "").await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        })
    })
}

/// `agent.plan_limits:next_steps_text`
fn next_steps_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hit = locals.take("hit");
        let model_command = locals.take("model_command");
        let topup_command = locals.take("topup_command");
        let portal = locals.take("portal");
        let parts = list(vec![]);
        if world
            .is_true(&world.get(&hit, "suggestions").await?)
            .await?
        {
            world
                .call(
                    &parts,
                    "append",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Switch to ");
                        shown_1 += &shown(
                            world,
                            &call(
                                world,
                                "agent.plan_limits:suggestion_phrase",
                                Args::new([item(
                                    world,
                                    &world.get(&hit, "suggestions").await?,
                                    &Val::Int(0),
                                )
                                .await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(" with ");
                        shown_1 += &shown(world, &model_command, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?;
        } else {
            world
                .call(
                    &parts,
                    "append",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("Pick another model with ");
                        shown_2 += &shown(world, &model_command, ' ', "").await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?;
        }
        if !world.get(&hit, "credits").await?.is_none() {
            let where_ = if world.is_true(&portal).await? || !world.is_true(&topup_command).await? {
                text("the Portal")
            } else {
                topup_command.clone()
            };
            if equal(
                world,
                &world.get(&hit, "credits.action").await?,
                &world.look_up("agent.plan_limits:USE_CREDITS").await?,
            )
            .await?
            {
                world
                    .call(
                        &parts,
                        "append",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("turn on Keep going in ");
                            shown_3 += &shown(world, &where_, ' ', "").await?;
                            shown_3.push_str(" to use credits");
                            Val::from(shown_3)
                        }]),
                    )
                    .await?;
            } else if equal(
                world,
                &world.get(&hit, "credits.action").await?,
                &world
                    .look_up("agent.plan_limits:ADD_CREDITS_AND_KEEP_GOING")
                    .await?,
            )
            .await?
            {
                world
                    .call(
                        &parts,
                        "append",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("add credits and turn on Keep going in ");
                            shown_4 += &shown(world, &where_, ' ', "").await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &parts,
                        "append",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("add credits ");
                            shown_5 += &shown(
                                world,
                                &if equal(world, &where_, &text("the Portal")).await? {
                                    text("in")
                                } else {
                                    text("with")
                                },
                                ' ',
                                "",
                            )
                            .await?;
                            shown_5.push_str(" ");
                            shown_5 += &shown(world, &where_, ' ', "").await?;
                            Val::from(shown_5)
                        }]),
                    )
                    .await?;
            }
        }
        op(
            world,
            Op::Add,
            &world
                .call(&text(", or "), "join", Args::new([parts.clone()]))
                .await?,
            &text("."),
        )
        .await
    })
}

/// `agent.plan_limits:limit_next_steps_from_payload`
fn limit_next_steps_from_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let limit = locals.take("limit");
        let mut model_command = locals.take("model_command");
        let mut topup_command = locals.take("topup_command");
        let portal = locals.take("portal");
        let markup = locals.take("markup");
        let sug = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &{
                let first_4 = world
                    .call(&limit, "get", Args::new([text("suggestions")]))
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    list(vec![])
                }
            })
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let s = thing_3;
                if !(world.is_instance(&s, &world.name("builtins:dict")?).await?
                    && world
                        .is_true(&world.call(&s, "get", Args::new([text("model")])).await?)
                        .await?)
                {
                    continue;
                }
                all_1.push(
                    call(
                        world,
                        "agent.plan_limits:ModelSuggestion",
                        Args::default()
                            .with(
                                "model",
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_5 = world
                                            .call(&s, "get", Args::new([text("model")]))
                                            .await?;
                                        if world.is_true(&first_5).await? {
                                            first_5
                                        } else {
                                            text("")
                                        }
                                    }]),
                                )
                                .await?,
                            )
                            .with(
                                "label",
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_7 = world
                                            .call(&s, "get", Args::new([text("label")]))
                                            .await?;
                                        if world.is_true(&first_7).await? {
                                            first_7
                                        } else {
                                            {
                                                let first_6 = world
                                                    .call(&s, "get", Args::new([text("model")]))
                                                    .await?;
                                                if world.is_true(&first_6).await? {
                                                    first_6
                                                } else {
                                                    text("")
                                                }
                                            }
                                        }
                                    }]),
                                )
                                .await?,
                            )
                            .with(
                                "note",
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_8 = world
                                            .call(&s, "get", Args::new([text("note")]))
                                            .await?;
                                        if world.is_true(&first_8).await? {
                                            first_8
                                        } else {
                                            world.look_up("agent.plan_limits:NOTE_INCLUDED").await?
                                        }
                                    }]),
                                )
                                .await?,
                            ),
                    )
                    .await?,
                );
            }
            all_1
        });
        let credits = if world
            .is_instance(
                &world
                    .call(&limit, "get", Args::new([text("credits")]))
                    .await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            world
                .call(&limit, "get", Args::new([text("credits")]))
                .await?
        } else {
            Val::None
        };
        let hit = call(
            world,
            "agent.plan_limits:LimitHit",
            Args::default()
                .with(
                    "gauge_id",
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_9 = world
                                .call(&limit, "get", Args::new([text("gauge_id")]))
                                .await?;
                            if world.is_true(&first_9).await? {
                                first_9
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                )
                .with(
                    "scope",
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_10 = world
                                .call(&limit, "get", Args::new([text("scope")]))
                                .await?;
                            if world.is_true(&first_10).await? {
                                first_10
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                )
                .with(
                    "limit_name",
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_11 = world
                                .call(&limit, "get", Args::new([text("limit_name")]))
                                .await?;
                            if world.is_true(&first_11).await? {
                                first_11
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                )
                .with(
                    "resets_at_ms",
                    world
                        .call(&limit, "get", Args::new([text("resets_at_ms")]))
                        .await?,
                )
                .with(
                    "message",
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_12 = world
                                .call(&limit, "get", Args::new([text("message")]))
                                .await?;
                            if world.is_true(&first_12).await? {
                                first_12
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                )
                .with(
                    "suggestions",
                    call(world, "builtins:tuple", Args::new([sug.clone()])).await?,
                )
                .with(
                    "credits",
                    if world.is_true(&credits).await?
                        && world
                            .is_true(
                                &world
                                    .call(&credits, "get", Args::new([text("action")]))
                                    .await?,
                            )
                            .await?
                    {
                        call(
                            world,
                            "agent.plan_limits:CreditsOption",
                            Args::new([call(
                                world,
                                "builtins:str",
                                Args::new([world
                                    .call(&credits, "get", Args::new([text("action")]))
                                    .await?]),
                            )
                            .await?]),
                        )
                        .await?
                    } else {
                        Val::None
                    },
                ),
        )
        .await?;
        if world.is_true(&markup).await? {
            let [part_15, part_16] = unpack(
                world,
                &Val::tuple([
                    {
                        let mut shown_13 = String::new();
                        shown_13.push_str("[bold]");
                        shown_13 += &shown(world, &model_command, ' ', "").await?;
                        shown_13.push_str("[/]");
                        Val::from(shown_13)
                    },
                    if world.is_true(&topup_command).await? {
                        {
                            let mut shown_14 = String::new();
                            shown_14.push_str("[bold]");
                            shown_14 += &shown(world, &topup_command, ' ', "").await?;
                            shown_14.push_str("[/]");
                            Val::from(shown_14)
                        }
                    } else {
                        Val::None
                    },
                ]),
            )
            .await?;
            model_command = part_15;
            topup_command = part_16;
        }
        call(
            world,
            "agent.plan_limits:next_steps_text",
            Args::new([hit.clone()])
                .with("model_command", model_command.clone())
                .with("topup_command", topup_command.clone())
                .with("portal", portal.clone()),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.plan_limits:ModelSuggestion.to_payload",
        model_suggestion_to_payload
    ),
    code!(
        "agent.plan_limits:CreditsOption.to_payload",
        credits_option_to_payload
    ),
    code!(
        "agent.plan_limits:LimitHit.to_payload",
        limit_hit_to_payload
    ),
    code!("agent.plan_limits:cached_pricing", cached_pricing),
    code!("agent.plan_limits:_billed_elsewhere", billed_elsewhere),
    code!("agent.plan_limits:is_free", is_free),
    code!("agent.plan_limits:model_label", model_label),
    code!("agent.plan_limits:blocking_gauge", blocking_gauge),
    code!("agent.plan_limits:is_blocked", is_blocked),
    code!("agent.plan_limits:_plan_usage", plan_usage),
    code!("agent.plan_limits:_portal_free_models", portal_free_models),
    code!("agent.plan_limits:_fits_context", fits_context),
    code!("agent.plan_limits:suggest_models", suggest_models),
    code!("agent.plan_limits:credits_action", credits_action),
    code!("agent.plan_limits:credits_option", credits_option),
    code!("agent.plan_limits:limit_hit", limit_hit),
    code!("agent.plan_limits:portal_wording", portal_wording),
    code!(
        "agent.plan_limits:chat_refusal_wording",
        chat_refusal_wording
    ),
    code!("agent.plan_limits:suggestion_phrase", suggestion_phrase),
    code!("agent.plan_limits:next_steps_text", next_steps_text),
    code!(
        "agent.plan_limits:limit_next_steps_from_payload",
        limit_next_steps_from_payload
    ),
];
