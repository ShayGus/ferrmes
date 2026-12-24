//! `agent.subscription_view` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.subscription_view:SubscriptionState.paid_plan`
fn subscription_state_paid_plan(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world.is_true(&world.get(&this, "logged_in").await?).await?) {
            return Ok(Val::None);
        }
        let tier = {
            let mut found_1 = None;
            let mut each_3 = Each::of(world, &world.get(&this, "tiers").await?).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let t = thing_4;
                if !(world
                    .is_true(
                        &if world.is_true(&world.get(&this, "current").await?).await? {
                            Val::Bool(
                                equal(
                                    world,
                                    &world.get(&t, "tier_id").await?,
                                    &world.get(&this, "current.tier_id").await?,
                                )
                                .await?,
                            )
                        } else {
                            world.get(&t, "is_current").await?
                        },
                    )
                    .await?)
                {
                    continue;
                }
                found_1 = Some(t.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        };
        if !tier.is_none() {
            if (ordered(
                world,
                &world.get(&tier, "tier_order").await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?)
                || (ordered(
                    world,
                    &{
                        let first_5 = world.get(&tier, "dollars_per_month").await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            Val::Int(0)
                        }
                    },
                    &Val::Int(0),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                return Ok(Val::Bool(true));
            }
            if (equal(
                world,
                &world
                    .call(
                        &world.get(&tier, "name").await?,
                        "casefold",
                        Args::default(),
                    )
                    .await?,
                &text("free"),
            )
            .await?)
                && (equal(
                    world,
                    &world.get(&tier, "dollars_per_month").await?,
                    &Val::Int(0),
                )
                .await?)
            {
                return Ok(Val::Bool(false));
            }
        } else if world
            .is_true(&world.get(&this, "no_subscription").await?)
            .await?
            || (world.is_true(&world.get(&this, "current").await?).await?
                && (equal(
                    world,
                    &world
                        .call(
                            &{
                                let first_6 = world.get(&this, "current.tier_name").await?;
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    text("")
                                }
                            },
                            "casefold",
                            Args::default(),
                        )
                        .await?,
                    &text("free"),
                )
                .await?))
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::None)
    })
}

/// `agent.subscription_view:_tier_id`
fn tier_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        Ok(
            if world
                .is_instance(&raw, &world.name("builtins:dict")?)
                .await?
            {
                {
                    let first_2 = world.call(&raw, "get", Args::new([text("tierId")])).await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        {
                            let first_1 = world.call(&raw, "get", Args::new([text("id")])).await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                Val::None
                            }
                        }
                    }
                }
            } else {
                Val::None
            },
        )
    })
}

/// `agent.subscription_view:_parse_current`
fn parse_current(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let tier_id = call(
            world,
            "agent.subscription_view:_tier_id",
            Args::new([raw.clone()]),
        )
        .await?;
        if !world.is_true(&tier_id).await? {
            return Ok(Val::None);
        }
        call(
            world,
            "agent.subscription_view:CurrentSubscription",
            Args::default()
                .with("tier_id", tier_id.clone())
                .with("tier_name", {
                    let first_1 = world
                        .call(&raw, "get", Args::new([text("tierName")]))
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world.call(&raw, "get", Args::new([text("name")])).await?
                    }
                })
                .with(
                    "monthly_credits",
                    call(
                        world,
                        "agent.subscription_view:parse_money",
                        Args::new([world
                            .call(&raw, "get", Args::new([text("monthlyCredits")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "credits_remaining",
                    call(
                        world,
                        "agent.subscription_view:parse_money",
                        Args::new([world
                            .call(&raw, "get", Args::new([text("creditsRemaining")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "cycle_ends_at",
                    world
                        .call(&raw, "get", Args::new([text("cycleEndsAt")]))
                        .await?,
                )
                .with(
                    "pending_downgrade_tier_name",
                    world
                        .call(&raw, "get", Args::new([text("pendingDowngradeTierName")]))
                        .await?,
                )
                .with(
                    "pending_downgrade_at",
                    world
                        .call(&raw, "get", Args::new([text("pendingDowngradeAt")]))
                        .await?,
                )
                .with(
                    "cancel_at_period_end",
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(&raw, "get", Args::new([text("cancelAtPeriodEnd")]))
                            .await?]),
                    )
                    .await?,
                )
                .with("cancellation_effective_at", {
                    let first_2 = world
                        .call(&raw, "get", Args::new([text("cancellationEffectiveAt")]))
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        Val::None
                    }
                }),
        )
        .await
    })
}

/// `agent.subscription_view:_coalesce`
fn coalesce(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let vals = locals.take("vals");
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(world, &vals).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let v = thing_4;
                if !!v.is_none() {
                    continue;
                }
                found_1 = Some(v.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        })
    })
}

/// `agent.subscription_view:_parse_tier`
fn parse_tier(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let tier_id = call(
            world,
            "agent.subscription_view:_tier_id",
            Args::new([raw.clone()]),
        )
        .await?;
        if !world.is_true(&tier_id).await? {
            return Ok(Val::None);
        }
        call(
            world,
            "agent.subscription_view:SubscriptionTier",
            Args::default()
                .with("tier_id", tier_id.clone())
                .with("name", {
                    let first_1 = world.call(&raw, "get", Args::new([text("name")])).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                })
                .with(
                    "tier_order",
                    call(
                        world,
                        "builtins:int",
                        Args::new([call(
                            world,
                            "agent.subscription_view:_coalesce",
                            Args::new([
                                world
                                    .call(&raw, "get", Args::new([text("tierOrder")]))
                                    .await?,
                                Val::Int(0),
                            ]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .with(
                    "dollars_per_month",
                    call(
                        world,
                        "agent.subscription_view:parse_money",
                        Args::new([world
                            .call(&raw, "get", Args::new([text("dollarsPerMonthDisplay")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "monthly_credits",
                    call(
                        world,
                        "agent.subscription_view:parse_money",
                        Args::new([world
                            .call(&raw, "get", Args::new([text("monthlyCredits")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "is_current",
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(&raw, "get", Args::new([text("isCurrent")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "is_enabled",
                    call(
                        world,
                        "builtins:bool",
                        Args::new([call(
                            world,
                            "agent.subscription_view:_coalesce",
                            Args::new([
                                world
                                    .call(&raw, "get", Args::new([text("isEnabled")]))
                                    .await?,
                                Val::Bool(true),
                            ]),
                        )
                        .await?]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `agent.subscription_view:subscription_change_preview_from_payload`
fn subscription_change_preview_from_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let effect = world
            .call(&payload, "get", Args::new([text("effect")]))
            .await?;
        let cents = world
            .call(&payload, "get", Args::new([text("amountDueNowCents")]))
            .await?;
        call(
            world,
            "agent.subscription_view:SubscriptionChangePreview",
            Args::default()
                .with(
                    "effect",
                    if world
                        .is_instance(&effect, &world.name("builtins:str")?)
                        .await?
                    {
                        effect.clone()
                    } else {
                        text("blocked")
                    },
                )
                .with("reason", {
                    let first_1 = world
                        .call(&payload, "get", Args::new([text("reason")]))
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::None
                    }
                })
                .with(
                    "current_tier_id",
                    world
                        .call(&payload, "get", Args::new([text("currentTierId")]))
                        .await?,
                )
                .with(
                    "current_tier_name",
                    world
                        .call(&payload, "get", Args::new([text("currentTierName")]))
                        .await?,
                )
                .with(
                    "target_tier_id",
                    world
                        .call(&payload, "get", Args::new([text("targetTierId")]))
                        .await?,
                )
                .with(
                    "target_tier_name",
                    world
                        .call(&payload, "get", Args::new([text("targetTierName")]))
                        .await?,
                )
                .with(
                    "monthly_credits_delta",
                    call(
                        world,
                        "agent.subscription_view:parse_money",
                        Args::new([world
                            .call(&payload, "get", Args::new([text("monthlyCreditsDelta")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "amount_due_now_cents",
                    if world
                        .is_instance(
                            &cents,
                            &Val::tuple([
                                world.name("builtins:int")?,
                                world.name("builtins:float")?,
                            ]),
                        )
                        .await?
                    {
                        call(world, "builtins:int", Args::new([cents.clone()])).await?
                    } else {
                        Val::None
                    },
                )
                .with("effective_at", {
                    let first_2 = world
                        .call(&payload, "get", Args::new([text("effectiveAt")]))
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        Val::None
                    }
                }),
        )
        .await
    })
}

/// `agent.subscription_view:subscription_state_from_payload`
fn subscription_state_from_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let portal_url = locals.take("portal_url");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "agent.subscription_view:parse_org_fields",
                Args::new([payload.clone()]),
            )
            .await?,
        )
        .await?;
        let org = part_1;
        let can_change_plan_raw = part_2;
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&payload, "get", Args::new([text("context")]))
                    .await?,
                world
                    .call(&payload, "get", Args::new([text("tiers")]))
                    .await?,
            ]),
        )
        .await?;
        let raw_context = part_3;
        let raw_tiers = part_4;
        call(
            world,
            "agent.subscription_view:SubscriptionState",
            Args::default()
                .with("logged_in", Val::Bool(true))
                .with(
                    "org_name",
                    world.call(&org, "get", Args::new([text("name")])).await?,
                )
                .with("org_id", {
                    let first_5 = world.call(&org, "get", Args::new([text("id")])).await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        Val::None
                    }
                })
                .with(
                    "role",
                    world.call(&org, "get", Args::new([text("role")])).await?,
                )
                .with("can_change_plan_raw", can_change_plan_raw.clone())
                .with(
                    "context",
                    if contains(
                        world,
                        &Val::tuple([text("personal"), text("team")]),
                        &raw_context,
                    )
                    .await?
                    {
                        raw_context.clone()
                    } else {
                        text("personal")
                    },
                )
                .with(
                    "current",
                    call(
                        world,
                        "agent.subscription_view:_parse_current",
                        Args::new([world
                            .call(&payload, "get", Args::new([text("current")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "no_subscription",
                    Val::Bool(
                        (contains(world, &payload, &text("current")).await?)
                            && (item(world, &payload, &text("current")).await?.is_none()),
                    ),
                )
                .with(
                    "tiers",
                    if world
                        .is_instance(&raw_tiers, &world.name("builtins:list")?)
                        .await?
                    {
                        call(
                            world,
                            "builtins:tuple",
                            Args::new([call(
                                world,
                                "builtins:filter",
                                Args::new([
                                    Val::None,
                                    call(
                                        world,
                                        "builtins:map",
                                        Args::new([
                                            world
                                                .look_up("agent.subscription_view:_parse_tier")
                                                .await?,
                                            raw_tiers.clone(),
                                        ]),
                                    )
                                    .await?,
                                ]),
                            )
                            .await?]),
                        )
                        .await?
                    } else {
                        Val::tuple([])
                    },
                )
                .with("portal_url", portal_url.clone()),
        )
        .await
    })
}

/// `agent.subscription_view:build_subscription_state`
fn build_subscription_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout = locals.take("timeout");
        let mut state = call(
            world,
            "agent.subscription_view:dev_fixture_subscription_state",
            Args::default(),
        )
        .await?;
        if state.is_none() {
            state = call(
                world,
                "agent.subscription_view:_live_subscription_state",
                Args::new([timeout.clone()]),
            )
            .await?;
        }
        if world.is_true(&world.get(&state, "org_id").await?).await?
            && matches!(world.get(&state, "paid_plan").await?, Val::Bool(true))
        {
            let clear_upgraded_free_plan_limit = world
                .look_up("agent.nous_rate_guard:clear_upgraded_free_plan_limit")
                .await?;
            world
                .call(
                    &clear_upgraded_free_plan_limit,
                    "__call__",
                    Args::new([world.get(&state, "org_id").await?]),
                )
                .await?;
        }
        Ok(state.clone())
    })
}

/// `agent.subscription_view:_live_subscription_state`
fn live_subscription_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout = locals.take("timeout");
        call(
            world,
            "agent.subscription_view:fetch_portal_state",
            Args::new([text("get_subscription_state"), text("subscription")])
                .with(
                    "failed",
                    world.closure(
                        "agent.subscription_view:_live_subscription_state.<locals>.<lambda>",
                        &[],
                        live_subscription_state_lambda,
                        vec![Param {
                            name: "kw",
                            kind: "**",
                            default: None,
                        }],
                        &[],
                    ),
                )
                .with(
                    "parse",
                    world.closure(
                        "agent.subscription_view:_live_subscription_state.<locals>.<lambda>",
                        &[],
                        live_subscription_state_lambda_2,
                        vec![
                            Param {
                                name: "payload",
                                kind: "",
                                default: None,
                            },
                            Param {
                                name: "portal_url",
                                kind: "",
                                default: None,
                            },
                        ],
                        &[],
                    ),
                )
                .with(
                    "portal_fallback",
                    world.closure(
                        "agent.subscription_view:_live_subscription_state.<locals>.<lambda>",
                        &[],
                        live_subscription_state_lambda_3,
                        vec![Param {
                            name: "base",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                )
                .with("timeout", timeout.clone())
                .with(
                    "log",
                    world.look_up("agent.subscription_view:logger").await?,
                ),
        )
        .await
    })
}

/// `agent.subscription_view:_live_subscription_state.<locals>.<lambda>`
fn live_subscription_state_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kw = locals.take("kw");
        Ok(call(
            world,
            "agent.subscription_view:SubscriptionState",
            Args::default()
                .with("logged_in", Val::Bool(false))
                .all_named(&kw, world)
                .await?,
        )
        .await?)
    })
}

/// `agent.subscription_view:_live_subscription_state.<locals>.<lambda>`
fn live_subscription_state_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let portal_url = locals.take("portal_url");
        Ok(call(
            world,
            "agent.subscription_view:subscription_state_from_payload",
            Args::new([payload.clone()]).with("portal_url", portal_url.clone()),
        )
        .await?)
    })
}

/// `agent.subscription_view:_live_subscription_state.<locals>.<lambda>`
fn live_subscription_state_lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let base = locals.take("base");
        Ok(base.clone())
    })
}

/// `agent.subscription_view:subscription_manage_url`
fn subscription_manage_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state = locals.take("state");
        let tier_id = locals.take("tier_id");
        let parse_qsl = world.look_up("urllib.parse:parse_qsl").await?;
        let urlencode = world.look_up("urllib.parse:urlencode").await?;
        let urlsplit = world.look_up("urllib.parse:urlsplit").await?;
        let urlunsplit = world.look_up("urllib.parse:urlunsplit").await?;
        let mut parts = Val::None;
        let mut done_1 = block(async {
            parts = world
                .call(
                    &urlsplit,
                    "__call__",
                    Args::new([{
                        let first_2 = world.get(&state, "portal_url").await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if (!contains(
            world,
            &Val::tuple([text("http"), text("https")]),
            &world.get(&parts, "scheme").await?,
        )
        .await?)
            || !(world.is_true(&world.get(&parts, "netloc").await?).await?)
        {
            return Ok(Val::None);
        }
        let params = call(
            world,
            "builtins:dict",
            Args::new([world
                .call(
                    &parse_qsl,
                    "__call__",
                    Args::new([world.get(&parts, "query").await?])
                        .with("keep_blank_values", Val::Bool(true)),
                )
                .await?]),
        )
        .await?;
        world
            .call(&params, "pop", Args::new([text("org_id"), Val::None]))
            .await?;
        world
            .call(&params, "pop", Args::new([text("plan"), Val::None]))
            .await?;
        if world.is_true(&world.get(&state, "org_id").await?).await? {
            put_item(
                world,
                &params,
                &text("org_id"),
                world.get(&state, "org_id").await?,
            )
            .await?;
        }
        if world.is_true(&tier_id).await? {
            put_item(world, &params, &text("plan"), tier_id.clone()).await?;
        }
        world
            .call(
                &urlunsplit,
                "__call__",
                Args::new([Val::tuple([
                    world.get(&parts, "scheme").await?,
                    world.get(&parts, "netloc").await?,
                    text("/manage-subscription"),
                    world
                        .call(&urlencode, "__call__", Args::new([params.clone()]))
                        .await?,
                    text(""),
                ])]),
            )
            .await
    })
}

/// `agent.subscription_view:selectable_tiers`
fn selectable_tiers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state = locals.take("state");
        call(
            world,
            "builtins:sorted",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &{
                    let first_4 = world.get(&state, "tiers").await?;
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        Val::tuple([])
                    }
                })
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let t = thing_3;
                    if !(world.is_true(&world.get(&t, "is_enabled").await?).await?
                        && !(world.is_true(&world.get(&t, "is_current").await?).await?)
                        && (ordered(
                            world,
                            &{
                                let first_5 = world.get(&t, "tier_order").await?;
                                if world.is_true(&first_5).await? {
                                    first_5
                                } else {
                                    Val::Int(0)
                                }
                            },
                            &Val::Int(0),
                            std::cmp::Ordering::is_gt,
                        )
                        .await?))
                    {
                        continue;
                    }
                    all_1.push(t.clone());
                }
                all_1
            })])
            .with(
                "key",
                world.closure(
                    "agent.subscription_view:selectable_tiers.<locals>.<lambda>",
                    &[],
                    selectable_tiers_lambda,
                    vec![Param {
                        name: "t",
                        kind: "",
                        default: None,
                    }],
                    &[],
                ),
            ),
        )
        .await
    })
}

/// `agent.subscription_view:selectable_tiers.<locals>.<lambda>`
fn selectable_tiers_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let t = locals.take("t");
        Ok({
            let first_1 = world.get(&t, "tier_order").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Int(0)
            }
        })
    })
}

/// `agent.subscription_view:format_tier_row`
fn format_tier_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tier = locals.take("tier");
        let mut row = {
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &world.get(&tier, "name").await?, ' ', "").await?;
            shown_1.push_str(" · ");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "agent.subscription_view:format_money",
                    Args::new([world.get(&tier, "dollars_per_month").await?])
                        .with("grouped", Val::Bool(true)),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("/mo");
            Val::from(shown_1)
        };
        let mc = world.get(&tier, "monthly_credits").await?;
        if !mc.is_none() && (ordered(world, &mc, &Val::Int(0), std::cmp::Ordering::is_gt).await?) {
            row = change(world, Op::Add, &row, &{
                let mut shown_2 = String::new();
                shown_2.push_str(" · ");
                shown_2 += &shown(
                    world,
                    &call(
                        world,
                        "agent.subscription_view:format_money",
                        Args::new([mc.clone()]).with("grouped", Val::Bool(true)),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str(" credits/mo");
                Val::from(shown_2)
            })
            .await?;
        }
        Ok(row.clone())
    })
}

/// `agent.subscription_view:is_upgrade`
fn is_upgrade(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state = locals.take("state");
        let tier_id = locals.take("tier_id");
        let tiers = {
            let first_1 = world.get(&state, "tiers").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::tuple([])
            }
        };
        let orders = {
            let new_2 = NewDict::default();
            let mut each_3 = Each::of(world, &tiers).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let t = thing_4;
                new_2.put(world.get(&t, "tier_id").await?, {
                    let first_5 = world.get(&t, "tier_order").await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        Val::Int(0)
                    }
                });
            }
            new_2.done()
        };
        let cur_id = if world.is_true(&world.get(&state, "current").await?).await? {
            world.get(&state, "current.tier_id").await?
        } else {
            Val::None
        };
        let cur_order = if contains(world, &orders, &cur_id).await? {
            item(world, &orders, &cur_id).await?
        } else {
            {
                let mut found_6 = None;
                let mut each_8 = Each::of(world, &tiers).await?;
                'search_7: while let Some(thing_9) = each_8.next(world).await? {
                    let t = thing_9;
                    if !(world.is_true(&world.get(&t, "is_current").await?).await?) {
                        continue;
                    }
                    found_6 = Some({
                        let first_10 = world.get(&t, "tier_order").await?;
                        if world.is_true(&first_10).await? {
                            first_10
                        } else {
                            Val::Int(0)
                        }
                    });
                    break 'search_7;
                }
                match found_6 {
                    Some(found_6) => found_6,
                    None => Val::Int(0),
                }
            }
        };
        Ok(Val::Bool(
            ordered(
                world,
                &world
                    .call(&orders, "get", Args::new([tier_id.clone(), Val::Int(0)]))
                    .await?,
                &cur_order,
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

/// `agent.subscription_view:_dev_tiers`
fn dev_tiers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current_id = locals.take("current_id");
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .look_up("agent.subscription_view:_DEV_TIER_SPECS")
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5, part_6, part_7, part_8] = unpack(world, &thing_3).await?;
                    let tid = part_4;
                    let name = part_5;
                    let order = part_6;
                    let dpm = part_7;
                    let mc = part_8;
                    all_1.push(
                        call(
                            world,
                            "agent.subscription_view:SubscriptionTier",
                            Args::default()
                                .with("tier_id", tid.clone())
                                .with("name", name.clone())
                                .with("tier_order", order.clone())
                                .with(
                                    "dollars_per_month",
                                    call(
                                        world,
                                        "agent.subscription_view:parse_money",
                                        Args::new([dpm.clone()]),
                                    )
                                    .await?,
                                )
                                .with(
                                    "monthly_credits",
                                    call(
                                        world,
                                        "agent.subscription_view:parse_money",
                                        Args::new([mc.clone()]),
                                    )
                                    .await?,
                                )
                                .with(
                                    "is_current",
                                    Val::Bool(equal(world, &tid, &current_id).await?),
                                )
                                .with("is_enabled", Val::Bool(true)),
                        )
                        .await?,
                    );
                }
                all_1
            })]),
        )
        .await
    })
}

/// `agent.subscription_view:_dev_plan`
fn dev_plan(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tier_id = locals.take("tier_id");
        let remaining = locals.take("remaining");
        let over = locals.take("over");
        let [part_5, part_6, part_7, part_8, part_9] = unpack(world, &{
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &world
                    .look_up("agent.subscription_view:_DEV_TIER_SPECS")
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let spec = thing_4;
                if !(equal(world, &item(world, &spec, &Val::Int(0)).await?, &tier_id).await?) {
                    continue;
                }
                found_1 = Some(spec.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => return Err(Error::with_args("builtins:StopIteration", Vec::new())),
            }
        })
        .await?;
        let tid = part_5;
        let name = part_6;
        let _order = part_7;
        let _dpm = part_8;
        let mc = part_9;
        let current = call(
            world,
            "agent.subscription_view:CurrentSubscription",
            Args::default()
                .with("tier_id", tid.clone())
                .with("tier_name", name.clone())
                .with(
                    "monthly_credits",
                    call(
                        world,
                        "agent.subscription_view:Decimal",
                        Args::new([mc.clone()]),
                    )
                    .await?,
                )
                .with(
                    "credits_remaining",
                    call(
                        world,
                        "agent.subscription_view:Decimal",
                        Args::new([remaining.clone()]),
                    )
                    .await?,
                )
                .with("cycle_ends_at", text("2026-07-01"))
                .all_named(&over, world)
                .await?,
        )
        .await?;
        call(
            world,
            "builtins:dict",
            Args::default().with("current", current.clone()).with(
                "tiers",
                call(
                    world,
                    "agent.subscription_view:_dev_tiers",
                    Args::new([tid.clone()]),
                )
                .await?,
            ),
        )
        .await
    })
}

/// `agent.subscription_view:dev_fixture_subscription_state`
fn dev_fixture_subscription_state(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut name = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = call(
                                world,
                                "os:getenv",
                                Args::new([text("HERMES_DEV_SUBSCRIPTION_FIXTURE")]),
                            )
                            .await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if !world.is_true(&name).await? {
            return Ok(Val::None);
        }
        name = world
            .call(
                &world
                    .look_up("agent.subscription_view:_DEV_FIXTURE_ALIASES")
                    .await?,
                "get",
                Args::new([name.clone(), name.clone()]),
            )
            .await?;
        if equal(world, &name, &text("logged-out")).await? {
            return call(
                world,
                "agent.subscription_view:SubscriptionState",
                Args::default().with("logged_in", Val::Bool(false)),
            )
            .await;
        }
        let common = call(
            world,
            "builtins:dict",
            Args::default()
                .with("logged_in", Val::Bool(true))
                .with("org_name", text("Acme Inc"))
                .with("org_id", text("org_acme"))
                .with("role", text("OWNER"))
                .with(
                    "portal_url",
                    world
                        .look_up("agent.subscription_view:_DEV_FIXTURE_PORTAL")
                        .await?,
                ),
        )
        .await?;
        let states = {
            let new_2 = NewDict::default();
            new_2.put(
                text("free"),
                call(
                    world,
                    "builtins:dict",
                    Args::default()
                        .with("current", Val::None)
                        .with("no_subscription", Val::Bool(true))
                        .with(
                            "tiers",
                            call(
                                world,
                                "agent.subscription_view:_dev_tiers",
                                Args::new([Val::None]),
                            )
                            .await?,
                        ),
                )
                .await?,
            );
            new_2.put(
                text("mid"),
                call(
                    world,
                    "agent.subscription_view:_dev_plan",
                    Args::new([text("plus"), text("420")]),
                )
                .await?,
            );
            new_2.put(
                text("top"),
                call(
                    world,
                    "agent.subscription_view:_dev_plan",
                    Args::new([text("ultra"), text("5000")]),
                )
                .await?,
            );
            new_2.put(text("not-admin"), {
                let new_3 = NewDict::default();
                new_3
                    .all(
                        &call(
                            world,
                            "agent.subscription_view:_dev_plan",
                            Args::new([text("plus"), text("420")]),
                        )
                        .await?,
                        world,
                    )
                    .await?;
                new_3.put(text("role"), text("MEMBER"));
                new_3.done()
            });
            new_2.put(
                text("downgrade"),
                call(
                    world,
                    "agent.subscription_view:_dev_plan",
                    Args::new([text("super"), text("1500")])
                        .with("pending_downgrade_tier_name", text("Plus"))
                        .with("pending_downgrade_at", text("2026-07-15")),
                )
                .await?,
            );
            new_2.put(
                text("cancel"),
                call(
                    world,
                    "agent.subscription_view:_dev_plan",
                    Args::new([text("plus"), text("420")])
                        .with("cancel_at_period_end", Val::Bool(true))
                        .with("cancellation_effective_at", text("2026-07-01")),
                )
                .await?,
            );
            new_2.put(
                text("team"),
                call(
                    world,
                    "builtins:dict",
                    Args::default()
                        .with("context", text("team"))
                        .with("current", Val::None)
                        .with("org_name", text("Acme Engineering"))
                        .with("org_id", text("org_eng")),
                )
                .await?,
            );
            new_2.done()
        };
        if !contains(world, &states, &name).await? {
            return call(
                world,
                "agent.subscription_view:SubscriptionState",
                Args::default()
                    .with("logged_in", Val::Bool(false))
                    .with("error", {
                        let mut shown_4 = String::new();
                        shown_4.push_str("unknown HERMES_DEV_SUBSCRIPTION_FIXTURE: ");
                        shown_4 += &shown(world, &name, ' ', "").await?;
                        Val::from(shown_4)
                    }),
            )
            .await;
        }
        call(
            world,
            "agent.subscription_view:SubscriptionState",
            Args::default()
                .all_named(
                    &{
                        let new_5 = NewDict::default();
                        new_5.all(&common, world).await?;
                        new_5
                            .all(&item(world, &states, &name).await?, world)
                            .await?;
                        new_5.done()
                    },
                    world,
                )
                .await?,
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.subscription_view:SubscriptionState.paid_plan",
        subscription_state_paid_plan
    ),
    code!("agent.subscription_view:_tier_id", tier_id),
    code!("agent.subscription_view:_parse_current", parse_current),
    code!("agent.subscription_view:_coalesce", coalesce),
    code!("agent.subscription_view:_parse_tier", parse_tier),
    code!(
        "agent.subscription_view:subscription_change_preview_from_payload",
        subscription_change_preview_from_payload
    ),
    code!(
        "agent.subscription_view:subscription_state_from_payload",
        subscription_state_from_payload
    ),
    code!(
        "agent.subscription_view:build_subscription_state",
        build_subscription_state
    ),
    code!(
        "agent.subscription_view:_live_subscription_state",
        live_subscription_state
    ),
    code!(
        "agent.subscription_view:subscription_manage_url",
        subscription_manage_url
    ),
    code!("agent.subscription_view:selectable_tiers", selectable_tiers),
    code!(
        "agent.subscription_view:selectable_tiers.<locals>.<lambda>",
        selectable_tiers_lambda
    ),
    code!("agent.subscription_view:format_tier_row", format_tier_row),
    code!("agent.subscription_view:is_upgrade", is_upgrade),
    code!("agent.subscription_view:_dev_tiers", dev_tiers),
    code!("agent.subscription_view:_dev_plan", dev_plan),
    code!(
        "agent.subscription_view:dev_fixture_subscription_state",
        dev_fixture_subscription_state
    ),
];
