//! `agent.billing_usage` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.billing_usage:_finite`
fn finite(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if world
            .is_instance(&value, &world.name("builtins:bool")?)
            .await?
            || !(world
                .is_instance(
                    &value,
                    &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let f = call(world, "builtins:float", Args::new([value.clone()])).await?;
        Ok(
            if world
                .is_true(&call(world, "math:isfinite", Args::new([f.clone()])).await?)
                .await?
            {
                f.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `agent.billing_usage:_fmt_usd`
fn fmt_usd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("$");
            shown_1 += &shown(
                world,
                &{
                    let first_2 = value.clone();
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        Val::Float(0.0)
                    }
                },
                ' ',
                ",.2f",
            )
            .await?;
            Val::from(shown_1)
        })
    })
}

/// `agent.billing_usage:nous_logged_in`
fn nous_logged_in(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let get_provider_auth_state = world
                .look_up("hermes_cli.auth:get_provider_auth_state")
                .await?;
            let tok = world
                .call(
                    &{
                        let first_2 = world
                            .call(
                                &get_provider_auth_state,
                                "__call__",
                                Args::new([text("nous")]),
                            )
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([text("access_token")]),
                )
                .await?;
            return Ok(Flow::Return({
                let first_3 = Val::Bool(
                    world
                        .is_instance(&tok, &world.name("builtins:str")?)
                        .await?,
                );
                if world.is_true(&first_3).await? {
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world.call(&tok, "strip", Args::default()).await?]),
                    )
                    .await?
                } else {
                    first_3
                }
            }));
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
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

/// `agent.billing_usage:fetch_nous_account`
fn fetch_nous_account(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout = locals.take("timeout");
        let fetch_portal_account = world
            .look_up("agent.account_usage_nous:_fetch_portal_account")
            .await?;
        world
            .call(
                &fetch_portal_account,
                "__call__",
                Args::new([timeout.clone()]),
            )
            .await
    })
}

/// `agent.billing_usage:format_renews`
fn format_renews(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let datetime = world.look_up("datetime:datetime").await?;
        let text_ = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = value.clone();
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
            .await?;
        if !world.is_true(&text_).await? {
            return Ok(Val::None);
        }
        let iso = if world
            .is_true(
                &world
                    .call(&text_, "endswith", Args::new([text("Z")]))
                    .await?,
            )
            .await?
        {
            op(
                world,
                Op::Add,
                &item(
                    world,
                    &text_,
                    &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                )
                .await?,
                &text("+00:00"),
            )
            .await?
        } else {
            text_.clone()
        };
        let mut dt = Val::None;
        let mut done_2 = block(async {
            dt = world
                .call(&datetime, "fromisoformat", Args::new([iso.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:ValueError")?).await? {
                done_2 = block(async {
                    let mut done_4 = block(async {
                        dt = world
                            .call(
                                &datetime,
                                "strptime",
                                Args::new([
                                    item(
                                        world,
                                        &text_,
                                        &slice(world, Val::None, Val::Int(10), Val::None).await?,
                                    )
                                    .await?,
                                    text("%Y-%m-%d"),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_5) = &done_4 {
                        let error_5 = error_5.clone();
                        if takes(world, &error_5, &world.name("builtins:ValueError")?).await? {
                            done_4 = block(async {
                                return Ok(Flow::Return(text_.clone()));
                            })
                            .await;
                        }
                    }
                    match done_4? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok({
            let mut shown_6 = String::new();
            shown_6 += &shown(
                world,
                &call(
                    world,
                    "agent.billing_usage:safe_strftime",
                    Args::new([dt.clone(), text("%b")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_6.push_str(" ");
            shown_6 += &shown(world, &world.get(&dt, "day").await?, ' ', "").await?;
            shown_6.push_str(", ");
            shown_6 += &shown(world, &world.get(&dt, "year").await?, ' ', "").await?;
            Val::from(shown_6)
        })
    })
}

/// `agent.billing_usage:UsageBar.pct_used`
fn usage_bar_pct_used(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if (!equal(world, &world.get(&this, "kind").await?, &text("plan")).await?)
            || (ordered(
                world,
                &world.get(&this, "total_usd").await?,
                &Val::Int(0),
                std::cmp::Ordering::is_le,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "builtins:max",
            Args::new([
                Val::Int(0),
                call(
                    world,
                    "builtins:min",
                    Args::new([
                        Val::Int(100),
                        call(
                            world,
                            "builtins:round",
                            Args::new([op(
                                world,
                                Op::Mul,
                                &op(
                                    world,
                                    Op::Div,
                                    &world.get(&this, "spent_usd").await?,
                                    &world.get(&this, "total_usd").await?,
                                )
                                .await?,
                                &Val::Int(100),
                            )
                            .await?]),
                        )
                        .await?,
                    ]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `agent.billing_usage:UsageBar.fill_fraction`
fn usage_bar_fill_fraction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(
            if ordered(
                world,
                &world.get(&this, "total_usd").await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Float(0.0),
                        call(
                            world,
                            "builtins:min",
                            Args::new([
                                Val::Float(1.0),
                                op(
                                    world,
                                    Op::Div,
                                    &world.get(&this, "remaining_usd").await?,
                                    &world.get(&this, "total_usd").await?,
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    ]),
                )
                .await?
            } else {
                Val::Float(0.0)
            },
        )
    })
}

/// `agent.billing_usage:UsageModel.has_topup`
fn usage_model_has_topup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:bool",
            Args::new([{
                let first_1 = world.get(&this, "topup_remaining_usd").await?;
                if world.is_true(&first_1).await? {
                    Val::Bool(
                        ordered(
                            world,
                            &world.get(&this, "topup_remaining_usd").await?,
                            &Val::Int(0),
                            std::cmp::Ordering::is_gt,
                        )
                        .await?,
                    )
                } else {
                    first_1
                }
            }]),
        )
        .await
    })
}

/// `agent.billing_usage:usage_model_from_account`
fn usage_model_from_account(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let account_info = locals.take("account_info");
        let mut done_1 = block(async {
            if account_info.is_none()
                || !(world
                    .is_true(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([account_info.clone(), text("logged_in"), Val::Bool(false)]),
                        )
                        .await?,
                    )
                    .await?)
            {
                return Ok(Flow::Return(
                    call(
                        world,
                        "agent.billing_usage:UsageModel",
                        Args::default().with("available", Val::Bool(false)),
                    )
                    .await?,
                ));
            }
            let window_seed_fields = world
                .look_up("agent.credits_tracker:_window_seed_fields")
                .await?;
            if !world
                .call(
                    &window_seed_fields,
                    "__call__",
                    Args::new([call(
                        world,
                        "builtins:getattr",
                        Args::new([account_info.clone(), text("usage_window"), Val::None]),
                    )
                    .await?]),
                )
                .await?
                .is_none()
            {
                return Ok(Flow::Return(
                    call(
                        world,
                        "agent.billing_usage:UsageModel",
                        Args::default().with("available", Val::Bool(false)),
                    )
                    .await?,
                ));
            }
            let access = call(
                world,
                "builtins:getattr",
                Args::new([
                    account_info.clone(),
                    text("paid_service_access_info"),
                    Val::None,
                ]),
            )
            .await?;
            let sub = call(
                world,
                "builtins:getattr",
                Args::new([account_info.clone(), text("subscription"), Val::None]),
            )
            .await?;
            let paid = call(
                world,
                "builtins:getattr",
                Args::new([account_info.clone(), text("paid_service_access"), Val::None]),
            )
            .await?;
            let sub_remaining = call(
                world,
                "agent.billing_usage:_finite",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        access.clone(),
                        text("subscription_credits_remaining"),
                        Val::None,
                    ]),
                )
                .await?]),
            )
            .await?;
            let topup_remaining = call(
                world,
                "agent.billing_usage:_finite",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        access.clone(),
                        text("purchased_credits_remaining"),
                        Val::None,
                    ]),
                )
                .await?]),
            )
            .await?;
            let total_usable = call(
                world,
                "agent.billing_usage:_finite",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([access.clone(), text("total_usable_credits"), Val::None]),
                )
                .await?]),
            )
            .await?;
            let plan_name = call(
                world,
                "builtins:getattr",
                Args::new([sub.clone(), text("plan"), Val::None]),
            )
            .await?;
            let renews_at = call(
                world,
                "builtins:getattr",
                Args::new([sub.clone(), text("current_period_end"), Val::None]),
            )
            .await?;
            let monthly = call(
                world,
                "agent.billing_usage:_finite",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([sub.clone(), text("monthly_credits"), Val::None]),
                )
                .await?]),
            )
            .await?;
            let has_subscription = {
                let first_2 = call(world, "builtins:bool", Args::new([plan_name.clone()])).await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    Val::Bool(
                        !monthly.is_none()
                            && (ordered(world, &monthly, &Val::Int(0), std::cmp::Ordering::is_gt)
                                .await?),
                    )
                }
            };
            let has_topup = call(
                world,
                "builtins:bool",
                Args::new([{
                    let first_3 = topup_remaining.clone();
                    if world.is_true(&first_3).await? {
                        Val::Bool(
                            ordered(
                                world,
                                &topup_remaining,
                                &Val::Int(0),
                                std::cmp::Ordering::is_gt,
                            )
                            .await?,
                        )
                    } else {
                        first_3
                    }
                }]),
            )
            .await?;
            let parts = list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(
                    world,
                    &Val::tuple([sub_remaining.clone(), topup_remaining.clone()]),
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let v = thing_6;
                    if !!v.is_none() {
                        continue;
                    }
                    all_4.push(v.clone());
                }
                all_4
            });
            let total_spendable = if !total_usable.is_none() {
                total_usable.clone()
            } else {
                if world.is_true(&parts).await? {
                    call(world, "builtins:sum", Args::new([parts.clone()])).await?
                } else {
                    Val::None
                }
            };
            let mut status = Val::None;
            if matches!(paid.clone(), Val::Bool(false)) {
                status = text("depleted");
            } else if !world.is_true(&has_subscription).await? && !world.is_true(&has_topup).await?
            {
                status = text("free");
            } else if !total_spendable.is_none()
                && (ordered(
                    world,
                    &total_spendable,
                    &world
                        .look_up("agent.billing_usage:LOW_BALANCE_THRESHOLD_USD")
                        .await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                status = text("low");
            } else {
                status = text("healthy");
            }
            let value_7 = Val::None;
            let mut plan_bar = value_7.clone();
            let mut topup_bar = value_7.clone();
            if !monthly.is_none()
                && (ordered(world, &monthly, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
                && !sub_remaining.is_none()
            {
                plan_bar = call(
                    world,
                    "agent.billing_usage:UsageBar",
                    Args::default()
                        .with("kind", text("plan"))
                        .with(
                            "remaining_usd",
                            call(
                                world,
                                "builtins:max",
                                Args::new([
                                    Val::Float(0.0),
                                    call(
                                        world,
                                        "builtins:min",
                                        Args::new([monthly.clone(), sub_remaining.clone()]),
                                    )
                                    .await?,
                                ]),
                            )
                            .await?,
                        )
                        .with("total_usd", monthly.clone())
                        .with(
                            "spent_usd",
                            call(
                                world,
                                "builtins:max",
                                Args::new([
                                    Val::Float(0.0),
                                    op(world, Op::Sub, &monthly, &sub_remaining).await?,
                                ]),
                            )
                            .await?,
                        ),
                )
                .await?;
            }
            if !topup_remaining.is_none()
                && (ordered(
                    world,
                    &topup_remaining,
                    &Val::Int(0),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                topup_bar = call(
                    world,
                    "agent.billing_usage:UsageBar",
                    Args::default()
                        .with("kind", text("topup"))
                        .with("remaining_usd", topup_remaining.clone())
                        .with("total_usd", topup_remaining.clone())
                        .with("spent_usd", Val::Float(0.0)),
                )
                .await?;
            }
            return Ok(Flow::Return(
                call(
                    world,
                    "agent.billing_usage:UsageModel",
                    Args::default()
                        .with("available", Val::Bool(true))
                        .with("status", status.clone())
                        .with("plan_name", plan_name.clone())
                        .with("renews_at", renews_at.clone())
                        .with(
                            "renews_display",
                            call(
                                world,
                                "agent.billing_usage:format_renews",
                                Args::new([renews_at.clone()]),
                            )
                            .await?,
                        )
                        .with("subscription_remaining_usd", sub_remaining.clone())
                        .with("topup_remaining_usd", topup_remaining.clone())
                        .with("total_spendable_usd", total_spendable.clone())
                        .with("plan_bar", plan_bar.clone())
                        .with("topup_bar", topup_bar.clone()),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.billing_usage:logger").await?,
                            "debug",
                            Args::new([text("usage ▸ model build failed (fail-open)")])
                                .with("exc_info", error_8.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(
                        call(
                            world,
                            "agent.billing_usage:UsageModel",
                            Args::default().with("available", Val::Bool(false)),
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

/// `agent.billing_usage:usage_model_wire`
fn usage_model_wire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model = locals.take("model");
        Ok(
            if !model.is_none()
                && world
                    .is_true(&world.get(&model, "available").await?)
                    .await?
            {
                call(
                    world,
                    "agent.billing_usage:asdict",
                    Args::new([model.clone()]),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `agent.billing_usage:usage_model_from_wire`
fn usage_model_from_wire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !(world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let known = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "agent.billing_usage:fields",
                    Args::new([world.look_up("agent.billing_usage:UsageModel").await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let f = thing_3;
                all_1.push(world.get(&f, "name").await?);
            }
            all_1
        })
        .await?;
        let mut bar = Val::None;
        let bars = {
            let new_4 = NewDict::default();
            let mut each_5 =
                Each::of(world, &Val::tuple([text("plan_bar"), text("topup_bar")])).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let key = thing_6;
                new_4.put(
                    key.clone(),
                    if world
                        .is_instance(
                            &{
                                bar = world.call(&value, "get", Args::new([key.clone()])).await?;
                                bar.clone()
                            },
                            &world.name("builtins:dict")?,
                        )
                        .await?
                    {
                        call(
                            world,
                            "agent.billing_usage:UsageBar",
                            Args::default().all_named(&bar, world).await?,
                        )
                        .await?
                    } else {
                        Val::None
                    },
                );
            }
            new_4.done()
        };
        call(
            world,
            "agent.billing_usage:UsageModel",
            Args::default()
                .all_named(
                    &{
                        let new_7 = NewDict::default();
                        new_7
                            .all(
                                &{
                                    let new_8 = NewDict::default();
                                    let mut each_9 = Each::of(
                                        world,
                                        &world.call(&value, "items", Args::default()).await?,
                                    )
                                    .await?;
                                    while let Some(thing_10) = each_9.next(world).await? {
                                        let [part_11, part_12] = unpack(world, &thing_10).await?;
                                        let k = part_11;
                                        let v = part_12;
                                        if !(contains(world, &known, &k).await?) {
                                            continue;
                                        }
                                        new_8.put(k.clone(), v.clone());
                                    }
                                    new_8.done()
                                },
                                world,
                            )
                            .await?;
                        new_7.all(&bars, world).await?;
                        new_7.done()
                    },
                    world,
                )
                .await?,
        )
        .await
    })
}

/// `agent.billing_usage:build_usage_model`
fn build_usage_model(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout = locals.take("timeout");
        let fixture = call(
            world,
            "agent.billing_usage:_dev_fixture_usage_model",
            Args::default(),
        )
        .await?;
        if !fixture.is_none() {
            return Ok(fixture.clone());
        }
        if !(world
            .is_true(&call(world, "agent.billing_usage:nous_logged_in", Args::default()).await?)
            .await?)
        {
            return call(
                world,
                "agent.billing_usage:UsageModel",
                Args::default().with("available", Val::Bool(false)),
            )
            .await;
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "agent.billing_usage:usage_model_from_account",
                    Args::new([call(
                        world,
                        "agent.billing_usage:fetch_nous_account",
                        Args::new([timeout.clone()]),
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
                    world
                        .call(
                            &world.look_up("agent.billing_usage:logger").await?,
                            "debug",
                            Args::new([text("usage ▸ portal fetch failed (fail-open)")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(
                        call(
                            world,
                            "agent.billing_usage:UsageModel",
                            Args::default().with("available", Val::Bool(false)),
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

/// `agent.billing_usage:_plan_bar`
fn plan_bar(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let remaining = locals.take("remaining");
        let spent = locals.take("spent");
        call(
            world,
            "agent.billing_usage:UsageBar",
            Args::default()
                .with("kind", text("plan"))
                .with("remaining_usd", remaining.clone())
                .with("total_usd", Val::Float(20.0))
                .with("spent_usd", spent.clone()),
        )
        .await
    })
}

/// `agent.billing_usage:_dev_fixture_usage_model`
fn dev_fixture_usage_model(locals: Locals) -> BoxFuture<'static, Result> {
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
                                Args::new([text("HERMES_DEV_CREDITS_FIXTURE")]),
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
        name = world
            .call(
                &{
                    let new_2 = NewDict::default();
                    new_2.put(text("mid"), text("healthy"));
                    new_2.put(text("top-up"), text("topup"));
                    new_2.done()
                },
                "get",
                Args::new([name.clone(), name.clone()]),
            )
            .await?;
        let plus = call(
            world,
            "builtins:dict",
            Args::default()
                .with("available", Val::Bool(true))
                .with("plan_name", text("Plus"))
                .with("renews_at", text("2026-07-01")),
        )
        .await?;
        let specs = {
            let new_3 = NewDict::default();
            new_3.put(
                text("free"),
                call(
                    world,
                    "builtins:dict",
                    Args::default()
                        .with("available", Val::Bool(true))
                        .with("status", text("free"))
                        .with("plan_name", Val::None),
                )
                .await?,
            );
            new_3.put(
                text("healthy"),
                call(
                    world,
                    "builtins:dict",
                    Args::default()
                        .all_named(&plus, world)
                        .await?
                        .with("status", text("healthy"))
                        .with("subscription_remaining_usd", Val::Float(14.0))
                        .with("total_spendable_usd", Val::Float(14.0))
                        .with(
                            "plan_bar",
                            call(
                                world,
                                "agent.billing_usage:_plan_bar",
                                Args::new([Val::Float(14.0), Val::Float(6.0)]),
                            )
                            .await?,
                        ),
                )
                .await?,
            );
            new_3.put(
                text("topup"),
                call(
                    world,
                    "builtins:dict",
                    Args::default()
                        .all_named(&plus, world)
                        .await?
                        .with("status", text("healthy"))
                        .with("subscription_remaining_usd", Val::Float(14.0))
                        .with("topup_remaining_usd", Val::Float(12.0))
                        .with("total_spendable_usd", Val::Float(26.0))
                        .with(
                            "plan_bar",
                            call(
                                world,
                                "agent.billing_usage:_plan_bar",
                                Args::new([Val::Float(14.0), Val::Float(6.0)]),
                            )
                            .await?,
                        )
                        .with(
                            "topup_bar",
                            call(
                                world,
                                "agent.billing_usage:UsageBar",
                                Args::default()
                                    .with("kind", text("topup"))
                                    .with("remaining_usd", Val::Float(12.0))
                                    .with("total_usd", Val::Float(12.0))
                                    .with("spent_usd", Val::Float(0.0)),
                            )
                            .await?,
                        ),
                )
                .await?,
            );
            new_3.put(
                text("low"),
                call(
                    world,
                    "builtins:dict",
                    Args::default()
                        .all_named(&plus, world)
                        .await?
                        .with("status", text("low"))
                        .with("subscription_remaining_usd", Val::Float(3.4))
                        .with("total_spendable_usd", Val::Float(3.4))
                        .with(
                            "plan_bar",
                            call(
                                world,
                                "agent.billing_usage:_plan_bar",
                                Args::new([Val::Float(3.4), Val::Float(16.6)]),
                            )
                            .await?,
                        ),
                )
                .await?,
            );
            new_3.put(
                text("depleted"),
                call(
                    world,
                    "builtins:dict",
                    Args::default()
                        .all_named(&plus, world)
                        .await?
                        .with("status", text("depleted"))
                        .with("subscription_remaining_usd", Val::Float(0.0))
                        .with("total_spendable_usd", Val::Float(0.0))
                        .with(
                            "plan_bar",
                            call(
                                world,
                                "agent.billing_usage:_plan_bar",
                                Args::new([Val::Float(0.0), Val::Float(20.0)]),
                            )
                            .await?,
                        ),
                )
                .await?,
            );
            new_3.done()
        };
        let spec = world.call(&specs, "get", Args::new([name.clone()])).await?;
        Ok(if world.is_true(&spec).await? {
            call(
                world,
                "agent.billing_usage:UsageModel",
                Args::default().all_named(&spec, world).await?,
            )
            .await?
        } else {
            Val::None
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.billing_usage:_finite", finite),
    code!("agent.billing_usage:_fmt_usd", fmt_usd),
    code!("agent.billing_usage:nous_logged_in", nous_logged_in),
    code!("agent.billing_usage:fetch_nous_account", fetch_nous_account),
    code!("agent.billing_usage:format_renews", format_renews),
    code!("agent.billing_usage:UsageBar.pct_used", usage_bar_pct_used),
    code!(
        "agent.billing_usage:UsageBar.fill_fraction",
        usage_bar_fill_fraction
    ),
    code!(
        "agent.billing_usage:UsageModel.has_topup",
        usage_model_has_topup
    ),
    code!(
        "agent.billing_usage:usage_model_from_account",
        usage_model_from_account
    ),
    code!("agent.billing_usage:usage_model_wire", usage_model_wire),
    code!(
        "agent.billing_usage:usage_model_from_wire",
        usage_model_from_wire
    ),
    code!("agent.billing_usage:build_usage_model", build_usage_model),
    code!("agent.billing_usage:_plan_bar", plan_bar),
    code!(
        "agent.billing_usage:_dev_fixture_usage_model",
        dev_fixture_usage_model
    ),
];
