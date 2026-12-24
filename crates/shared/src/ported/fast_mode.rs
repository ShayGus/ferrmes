//! `agent.fast_mode` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.fast_mode:parse_service_tier`
fn parse_service_tier(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let value = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = raw.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        Ok(
            if contains(
                world,
                &world.look_up("agent.fast_mode:NORMAL_TIER_WORDS").await?,
                &value,
            )
            .await?
            {
                Val::None
            } else {
                world
                    .call(
                        &world.look_up("agent.fast_mode:SERVICE_TIER_WORDS").await?,
                        "get",
                        Args::new([value.clone()]),
                    )
                    .await?
            },
        )
    })
}

/// `agent.fast_mode:parse_exact_service_tier`
fn parse_exact_service_tier(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let value = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = raw.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if (!contains(
            world,
            &world.look_up("agent.fast_mode:NORMAL_TIER_WORDS").await?,
            &value,
        )
        .await?)
            && (!contains(
                world,
                &world.look_up("agent.fast_mode:SERVICE_TIER_WORDS").await?,
                &value,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("unknown service tier: ");
                        shown_2 += &shown(world, &value, ' ', "").await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok({
            let first_3 = call(
                world,
                "agent.fast_mode:parse_service_tier",
                Args::new([value.clone()]),
            )
            .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                text("")
            }
        })
    })
}

/// `agent.fast_mode:service_tier_word`
fn service_tier_word(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tier = locals.take("tier");
        world
            .call(
                &{
                    let new_1 = NewDict::default();
                    new_1.put(text("priority"), text("fast"));
                    new_1.put(Val::None, text("normal"));
                    new_1.put(text(""), text("normal"));
                    new_1.done()
                },
                "get",
                Args::new([tier.clone(), tier.clone()]),
            )
            .await
    })
}

/// `agent.fast_mode:begin_turn`
fn begin_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let conversation_history = locals.take("conversation_history");
        let mode = call(
            world,
            "builtins:getattr",
            Args::new([agent.clone(), text("service_tier"), Val::None]),
        )
        .await?;
        world.set(&agent, "_fast_until", Val::Float(0.0)).await?;
        if !contains(
            world,
            &world.look_up("agent.fast_mode:BOUNDED_MODES").await?,
            &mode,
        )
        .await?
        {
            return Ok(Val::None);
        }
        if (equal(world, &mode, &text("cold")).await?) && {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &{
                let first_5 = conversation_history.clone();
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    Val::tuple([])
                }
            })
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let m = thing_4;
                if world.is_instance(&m, &world.name("builtins:dict")?).await?
                    && (contains(
                        world,
                        &Val::tuple([text("user"), text("assistant"), text("tool")]),
                        &world.call(&m, "get", Args::new([text("role")])).await?,
                    )
                    .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Ok(Val::None);
        }
        let mut window = Val::None;
        let mut done_6 = block(async {
            window = call(
                world,
                "builtins:float",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        agent.clone(),
                        text("fast_auto_seconds"),
                        world
                            .look_up("agent.fast_mode:DEFAULT_WINDOW_SECONDS")
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_6 {
            let error_7 = error_7.clone();
            if takes(
                world,
                &error_7,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_6 = block(async {
                    window = world
                        .look_up("agent.fast_mode:DEFAULT_WINDOW_SECONDS")
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_6?;
        world
            .set(
                &agent,
                "_fast_until",
                op(
                    world,
                    Op::Add,
                    &call(world, "time:monotonic", Args::default()).await?,
                    &call(
                        world,
                        "builtins:max",
                        Args::new([window.clone(), Val::Float(0.0)]),
                    )
                    .await?,
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `agent.fast_mode:effective_request_overrides`
fn effective_request_overrides(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let overrides = call(
            world,
            "builtins:dict",
            Args::new([{
                let first_1 = call(
                    world,
                    "builtins:getattr",
                    Args::new([agent.clone(), text("request_overrides"), Val::None]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    NewDict::default().done()
                }
            }]),
        )
        .await?;
        if (contains(
            world,
            &world.look_up("agent.fast_mode:BOUNDED_MODES").await?,
            &call(
                world,
                "builtins:getattr",
                Args::new([agent.clone(), text("service_tier"), Val::None]),
            )
            .await?,
        )
        .await?)
            && (ordered(
                world,
                &call(world, "time:monotonic", Args::default()).await?,
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([agent.clone(), text("_fast_until"), Val::Float(0.0)]),
                )
                .await?,
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            let resolve_fast_mode_overrides = world
                .look_up("hermes_cli.models:resolve_fast_mode_overrides")
                .await?;
            let mut base_url = call(
                world,
                "builtins:getattr",
                Args::new([agent.clone(), text("base_url"), Val::None]),
            )
            .await?;
            if equal(
                world,
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([agent.clone(), text("api_mode"), Val::None]),
                )
                .await?,
                &text("anthropic_messages"),
            )
            .await?
            {
                base_url = {
                    let first_2 = call(
                        world,
                        "builtins:getattr",
                        Args::new([agent.clone(), text("_anthropic_base_url"), Val::None]),
                    )
                    .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        base_url.clone()
                    }
                };
            }
            world
                .call(
                    &overrides,
                    "update",
                    Args::new([{
                        let first_3 = world
                            .call(
                                &resolve_fast_mode_overrides,
                                "__call__",
                                Args::new([call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([agent.clone(), text("model"), Val::None]),
                                )
                                .await?])
                                .with(
                                    "provider",
                                    call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([agent.clone(), text("provider"), Val::None]),
                                    )
                                    .await?,
                                )
                                .with("base_url", base_url.clone()),
                            )
                            .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            NewDict::default().done()
                        }
                    }]),
                )
                .await?;
        }
        if (contains(world, &overrides, &text("speed")).await?)
            && (contains(
                world,
                &{
                    let first_4 = call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            agent.clone(),
                            text("_fast_mode_unavailable_models"),
                            Val::None,
                        ]),
                    )
                    .await?;
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        Val::tuple([])
                    }
                },
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([agent.clone(), text("model"), Val::None]),
                )
                .await?,
            )
            .await?)
        {
            world
                .call(&overrides, "pop", Args::new([text("speed"), Val::None]))
                .await?;
        }
        let apply_daybreak = world
            .look_up("agent.codex_service_tiers:apply_daybreak")
            .await?;
        let negotiate_request_tier = world
            .look_up("agent.codex_service_tiers:negotiate_request_tier")
            .await?;
        world
            .call(
                &negotiate_request_tier,
                "__call__",
                Args::new([agent.clone(), overrides.clone()]),
            )
            .await?;
        world
            .call(
                &apply_daybreak,
                "__call__",
                Args::new([agent.clone(), overrides.clone()]),
            )
            .await?;
        Ok(overrides.clone())
    })
}

/// `agent.fast_mode:fast_mode_unprovisioned`
fn fast_mode_unprovisioned(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let api_error = locals.take("api_error");
        let api_kwargs = locals.take("api_kwargs");
        if (!equal(
            world,
            &call(
                world,
                "builtins:getattr",
                Args::new([api_error.clone(), text("status_code"), Val::None]),
            )
            .await?,
            &Val::Int(429),
        )
        .await?)
            || !(world
                .is_instance(&api_kwargs, &world.name("builtins:dict")?)
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        if !equal(
            world,
            &world
                .call(
                    &{
                        let first_1 = world
                            .call(&api_kwargs, "get", Args::new([text("extra_body")]))
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([text("speed")]),
                )
                .await?,
            &text("fast"),
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let headers = call(
            world,
            "builtins:getattr",
            Args::new([
                call(
                    world,
                    "builtins:getattr",
                    Args::new([api_error.clone(), text("response"), Val::None]),
                )
                .await?,
                text("headers"),
                Val::None,
            ]),
        )
        .await?;
        if headers.is_none() {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool({
            let mut found_2 = false;
            let mut each_4 = Each::of(
                world,
                &world.look_up("agent.fast_mode:_FAST_LIMIT_HEADERS").await?,
            )
            .await?;
            'search_3: while let Some(thing_5) = each_4.next(world).await? {
                let name = thing_5;
                if equal(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([world
                                    .call(&headers, "get", Args::new([name.clone(), text("")]))
                                    .await?]),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    &text("0"),
                )
                .await?
                {
                    found_2 = true;
                    break 'search_3;
                }
            }
            found_2
        }))
    })
}

/// `agent.fast_mode:mark_fast_mode_unavailable`
fn mark_fast_mode_unavailable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let model = call(
            world,
            "builtins:getattr",
            Args::new([agent.clone(), text("model"), Val::None]),
        )
        .await?;
        let mut unavailable = call(
            world,
            "builtins:getattr",
            Args::new([
                agent.clone(),
                text("_fast_mode_unavailable_models"),
                Val::None,
            ]),
        )
        .await?;
        if !(world
            .is_instance(&unavailable, &world.name("builtins:set")?)
            .await?)
        {
            let value_1 = call(world, "builtins:set", Args::default()).await?;
            unavailable = value_1.clone();
            world
                .set(&agent, "_fast_mode_unavailable_models", value_1.clone())
                .await?;
        }
        if !world.is_true(&model).await? || (contains(world, &unavailable, &model).await?) {
            return Ok(Val::Bool(false));
        }
        world
            .call(&unavailable, "add", Args::new([model.clone()]))
            .await?;
        Ok(Val::Bool(true))
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.fast_mode:parse_service_tier", parse_service_tier),
    code!(
        "agent.fast_mode:parse_exact_service_tier",
        parse_exact_service_tier
    ),
    code!("agent.fast_mode:service_tier_word", service_tier_word),
    code!("agent.fast_mode:begin_turn", begin_turn),
    code!(
        "agent.fast_mode:effective_request_overrides",
        effective_request_overrides
    ),
    code!(
        "agent.fast_mode:fast_mode_unprovisioned",
        fast_mode_unprovisioned
    ),
    code!(
        "agent.fast_mode:mark_fast_mode_unavailable",
        mark_fast_mode_unavailable
    ),
];
