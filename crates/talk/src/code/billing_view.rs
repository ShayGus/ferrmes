//! `agent.billing_view` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.billing_view:parse_money`
fn parse_money(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let mut done_1 = block(async {
            return Ok(Flow::Return(if !value.is_none() {
                call(
                    world,
                    "agent.billing_view:Decimal",
                    Args::new([world
                        .call(
                            &call(world, "builtins:str", Args::new([value.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?
            } else {
                Val::None
            }));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.look_up("agent.billing_view:InvalidOperation").await?,
                    world.name("builtins:ValueError")?,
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
        Ok(Val::None)
    })
}

/// `agent.billing_view:format_money`
fn format_money(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let grouped = locals.take("grouped");
        if value.is_none() {
            return Ok(text("—"));
        }
        let spec = if world.is_true(&grouped).await? {
            text(",f")
        } else {
            text("f")
        };
        if equal(
            world,
            &value,
            &world
                .call(&value, "to_integral_value", Args::default())
                .await?,
        )
        .await?
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("$");
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "builtins:format",
                        Args::new([
                            world
                                .call(&value, "to_integral_value", Args::default())
                                .await?,
                            spec.clone(),
                        ]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            });
        }
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("$");
            shown_2 += &shown(
                world,
                &call(
                    world,
                    "builtins:format",
                    Args::new([
                        world
                            .call(
                                &value,
                                "quantize",
                                Args::new([call(
                                    world,
                                    "agent.billing_view:Decimal",
                                    Args::new([text("0.01")]),
                                )
                                .await?]),
                            )
                            .await?,
                        spec.clone(),
                    ]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_2)
        })
    })
}

/// `agent.billing_view:_optional_str`
fn optional_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let key = locals.take("key");
        let value = world.call(&raw, "get", Args::new([key.clone()])).await?;
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
            {
                value.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `agent.billing_view:_dict_parser`
fn dict_parser(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fn_ = locals.shared("fn");
        Ok(world.closure(
            "agent.billing_view:_dict_parser.<locals>.<lambda>",
            &[],
            dict_parser_lambda,
            vec![Param {
                name: "raw",
                kind: "",
                default: None,
            }],
            &[("fn", &fn_)],
        ))
    })
}

/// `agent.billing_view:_dict_parser.<locals>.<lambda>`
fn dict_parser_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let fn_ = locals.shared("fn");
        Ok(
            if world
                .is_instance(&raw, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&fn_.get(), "__call__", Args::new([raw.clone()]))
                    .await?
            } else {
                Val::None
            },
        )
    })
}

/// `agent.billing_view:CardInfo.masked`
fn card_info_masked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(if world.is_true(&world.get(&this, "last4").await?).await? {
            {
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &world.get(&this, "brand").await?, ' ', "").await?;
                shown_1.push_str(" ····");
                shown_1 += &shown(world, &world.get(&this, "last4").await?, ' ', "").await?;
                Val::from(shown_1)
            }
        } else {
            world.get(&this, "brand").await?
        })
    })
}

/// `agent.billing_view:CardInfo.provenance`
fn card_info_provenance(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(if !world.get(&this, "resolved_via").await?.is_none() {
            world
                .call(
                    &world
                        .look_up("agent.billing_view:_CARD_PROVENANCE_LABELS")
                        .await?,
                    "get",
                    Args::new([world.get(&this, "resolved_via").await?]),
                )
                .await?
        } else {
            Val::None
        })
    })
}

/// `agent.billing_view:CardInfo.display`
fn card_info_display(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let label = world.get(&this, "provenance").await?;
        Ok(if world.is_true(&label).await? {
            {
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &world.get(&this, "masked").await?, ' ', "").await?;
                shown_1.push_str(" — ");
                shown_1 += &shown(world, &label, ' ', "").await?;
                Val::from(shown_1)
            }
        } else {
            world.get(&this, "masked").await?
        })
    })
}

/// `agent.billing_view:OrgRoleCapability.is_admin`
fn org_role_capability_is_admin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::Bool(
            contains(
                world,
                &Val::tuple([text("OWNER"), text("ADMIN")]),
                &world
                    .call(
                        &{
                            let first_1 = world.get(&this, "role").await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        },
                        "upper",
                        Args::default(),
                    )
                    .await?,
            )
            .await?,
        ))
    })
}

/// `agent.billing_view:OrgRoleCapability.can_change_plan`
fn org_role_capability_can_change_plan(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(
            if !world.get(&this, "can_change_plan_raw").await?.is_none() {
                world.get(&this, "can_change_plan_raw").await?
            } else {
                world.get(&this, "is_admin").await?
            },
        )
    })
}

/// `agent.billing_view:BillingState.can_charge`
fn billing_state_can_charge(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let first_1 = world.get(&this, "can_change_plan").await?;
            if world.is_true(&first_1).await? {
                world.get(&this, "cli_billing_enabled").await?
            } else {
                first_1
            }
        })
    })
}

/// `agent.billing_view:_parse_card`
fn parse_card(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world.call(&raw, "get", Args::new([text("brand")])).await?,
                world.call(&raw, "get", Args::new([text("last4")])).await?,
            ]),
        )
        .await?;
        let brand = part_1;
        let last4 = part_2;
        if !(world
            .is_instance(&brand, &world.name("builtins:str")?)
            .await?
            && world
                .is_instance(&last4, &world.name("builtins:str")?)
                .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "agent.billing_view:CardInfo",
            Args::default()
                .with("brand", brand.clone())
                .with("last4", last4.clone())
                .with(
                    "resolved_via",
                    call(
                        world,
                        "agent.billing_view:_optional_str",
                        Args::new([raw.clone(), text("resolvedVia")]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `agent.billing_view:_parse_payment_method`
fn parse_payment_method(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let mut kind = Val::None;
        if !(world
            .is_instance(
                &{
                    kind = world.call(&raw, "get", Args::new([text("kind")])).await?;
                    kind.clone()
                },
                &world.name("builtins:str")?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let resolved_via = call(
            world,
            "agent.billing_view:_optional_str",
            Args::new([raw.clone(), text("resolvedVia")]),
        )
        .await?;
        let brand = call(
            world,
            "agent.billing_view:_optional_str",
            Args::new([raw.clone(), text("brand")]),
        )
        .await?;
        let last4 = call(
            world,
            "agent.billing_view:_optional_str",
            Args::new([raw.clone(), text("last4")]),
        )
        .await?;
        if (equal(world, &kind, &text("card")).await?)
            && world.is_true(&brand).await?
            && world.is_true(&last4).await?
        {
            return call(
                world,
                "agent.billing_view:PaymentMethodInfo",
                Args::default()
                    .with("kind", text("card"))
                    .with("brand", brand.clone())
                    .with("last4", last4.clone())
                    .with(
                        "wallet",
                        call(
                            world,
                            "agent.billing_view:_optional_str",
                            Args::new([raw.clone(), text("wallet")]),
                        )
                        .await?,
                    )
                    .with("resolved_via", resolved_via.clone()),
            )
            .await;
        }
        if equal(world, &kind, &text("link")).await? {
            return call(
                world,
                "agent.billing_view:PaymentMethodInfo",
                Args::default()
                    .with("kind", text("link"))
                    .with(
                        "email",
                        call(
                            world,
                            "agent.billing_view:_optional_str",
                            Args::new([raw.clone(), text("email")]),
                        )
                        .await?,
                    )
                    .with("resolved_via", resolved_via.clone()),
            )
            .await;
        }
        call(
            world,
            "agent.billing_view:PaymentMethodInfo",
            Args::default()
                .with("kind", text("unknown"))
                .with("raw_kind", kind.clone())
                .with("resolved_via", resolved_via.clone()),
        )
        .await
    })
}

/// `agent.billing_view:_parse_monthly_cap`
fn parse_monthly_cap(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        call(
            world,
            "agent.billing_view:MonthlyCap",
            Args::default()
                .with(
                    "limit_usd",
                    call(
                        world,
                        "agent.billing_view:parse_money",
                        Args::new([world
                            .call(&raw, "get", Args::new([text("limitUsd")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "spent_this_month_usd",
                    call(
                        world,
                        "agent.billing_view:parse_money",
                        Args::new([world
                            .call(&raw, "get", Args::new([text("spentThisMonthUsd")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "is_default_ceiling",
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(&raw, "get", Args::new([text("isDefaultCeiling")]))
                            .await?]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `agent.billing_view:_parse_auto_reload`
fn parse_auto_reload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        call(
            world,
            "agent.billing_view:AutoReload",
            Args::default()
                .with(
                    "enabled",
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(&raw, "get", Args::new([text("enabled")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "threshold_usd",
                    call(
                        world,
                        "agent.billing_view:parse_money",
                        Args::new([world
                            .call(&raw, "get", Args::new([text("thresholdUsd")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "reload_to_usd",
                    call(
                        world,
                        "agent.billing_view:parse_money",
                        Args::new([world
                            .call(&raw, "get", Args::new([text("reloadToUsd")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "card",
                    call(
                        world,
                        "agent.billing_view:_parse_auto_reload_card",
                        Args::new([world.call(&raw, "get", Args::new([text("card")])).await?]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `agent.billing_view:_parse_auto_reload_card`
fn parse_auto_reload_card(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let mut kind = Val::None;
        if !contains(
            world,
            &Val::tuple([text("canonical"), text("distinct"), text("none")]),
            &{
                kind = world.call(&raw, "get", Args::new([text("kind")])).await?;
                kind.clone()
            },
        )
        .await?
        {
            return Ok(Val::None);
        }
        if !equal(world, &kind, &text("distinct")).await? {
            return call(
                world,
                "agent.billing_view:AutoReloadCard",
                Args::default().with("kind", kind.clone()),
            )
            .await;
        }
        call(
            world,
            "agent.billing_view:AutoReloadCard",
            Args::default()
                .with("kind", kind.clone())
                .with(
                    "payment_method_id",
                    call(
                        world,
                        "agent.billing_view:_optional_str",
                        Args::new([raw.clone(), text("paymentMethodId")]),
                    )
                    .await?,
                )
                .with(
                    "brand",
                    call(
                        world,
                        "agent.billing_view:_optional_str",
                        Args::new([raw.clone(), text("brand")]),
                    )
                    .await?,
                )
                .with(
                    "last4",
                    call(
                        world,
                        "agent.billing_view:_optional_str",
                        Args::new([raw.clone(), text("last4")]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `agent.billing_view:parse_org_fields`
fn parse_org_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&payload, "get", Args::new([text("org")]))
                    .await?,
                world
                    .call(&payload, "get", Args::new([text("canChangePlan")]))
                    .await?,
            ]),
        )
        .await?;
        let raw_org = part_1;
        let ccp = part_2;
        Ok(Val::tuple([
            if world
                .is_instance(&raw_org, &world.name("builtins:dict")?)
                .await?
            {
                raw_org.clone()
            } else {
                NewDict::default().done()
            },
            if world
                .is_instance(&ccp, &world.name("builtins:bool")?)
                .await?
            {
                ccp.clone()
            } else {
                Val::None
            },
        ]))
    })
}

/// `agent.billing_view:billing_state_from_payload`
fn billing_state_from_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let portal_url = locals.take("portal_url");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "agent.billing_view:parse_org_fields",
                Args::new([payload.clone()]),
            )
            .await?,
        )
        .await?;
        let org = part_1;
        let can_change_plan_raw = part_2;
        let raw_bounds = world
            .call(&payload, "get", Args::new([text("bounds")]))
            .await?;
        let bounds = if world
            .is_instance(&raw_bounds, &world.name("builtins:dict")?)
            .await?
        {
            raw_bounds.clone()
        } else {
            NewDict::default().done()
        };
        let presets = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &call(
                    world,
                    "builtins:map",
                    Args::new([world.look_up("agent.billing_view:parse_money").await?, {
                        let first_6 = world
                            .call(&payload, "get", Args::new([text("chargePresets")]))
                            .await?;
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            Val::tuple([])
                        }
                    }]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let p = thing_5;
                if !!p.is_none() {
                    continue;
                }
                all_3.push(p.clone());
            }
            all_3
        });
        call(
            world,
            "agent.billing_view:BillingState",
            Args::default()
                .with("logged_in", Val::Bool(true))
                .with(
                    "org_id",
                    world.call(&org, "get", Args::new([text("id")])).await?,
                )
                .with(
                    "org_slug",
                    world.call(&org, "get", Args::new([text("slug")])).await?,
                )
                .with(
                    "org_name",
                    world.call(&org, "get", Args::new([text("name")])).await?,
                )
                .with(
                    "role",
                    world.call(&org, "get", Args::new([text("role")])).await?,
                )
                .with("can_change_plan_raw", can_change_plan_raw.clone())
                .with(
                    "balance_usd",
                    call(
                        world,
                        "agent.billing_view:parse_money",
                        Args::new([world
                            .call(&payload, "get", Args::new([text("balanceUsd")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "cli_billing_enabled",
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(&payload, "get", Args::new([text("cliBillingEnabled")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "charge_presets",
                    call(world, "builtins:tuple", Args::new([presets.clone()])).await?,
                )
                .with(
                    "min_usd",
                    call(
                        world,
                        "agent.billing_view:parse_money",
                        Args::new([world
                            .call(&bounds, "get", Args::new([text("minUsd")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "max_usd",
                    call(
                        world,
                        "agent.billing_view:parse_money",
                        Args::new([world
                            .call(&bounds, "get", Args::new([text("maxUsd")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "card",
                    call(
                        world,
                        "agent.billing_view:_parse_card",
                        Args::new([world
                            .call(&payload, "get", Args::new([text("card")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "payment_method",
                    call(
                        world,
                        "agent.billing_view:_parse_payment_method",
                        Args::new([world
                            .call(&payload, "get", Args::new([text("paymentMethod")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "monthly_cap",
                    call(
                        world,
                        "agent.billing_view:_parse_monthly_cap",
                        Args::new([world
                            .call(&payload, "get", Args::new([text("monthlyCap")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "auto_reload",
                    call(
                        world,
                        "agent.billing_view:_parse_auto_reload",
                        Args::new([world
                            .call(&payload, "get", Args::new([text("autoReload")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "keep_going_on_credits",
                    call(
                        world,
                        "agent.billing_view:_parse_keep_going_on_credits",
                        Args::new([world
                            .call(&payload, "get", Args::new([text("keepGoingOnCredits")]))
                            .await?]),
                    )
                    .await?,
                )
                .with("portal_url", portal_url.clone()),
        )
        .await
    })
}

/// `agent.billing_view:_parse_keep_going_on_credits`
fn parse_keep_going_on_credits(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let enabled = if world
            .is_instance(&raw, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&raw, "get", Args::new([text("enabled")]))
                .await?
        } else {
            Val::None
        };
        Ok(
            if world
                .is_instance(&enabled, &world.name("builtins:bool")?)
                .await?
            {
                enabled.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `agent.billing_view:fetch_portal_state`
fn fetch_portal_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let endpoint = locals.take("endpoint");
        let label = locals.take("label");
        let failed = locals.take("failed");
        let parse = locals.take("parse");
        let portal_fallback = locals.take("portal_fallback");
        let timeout = locals.take("timeout");
        let log = locals.take("log");
        let mut nb = Val::None;
        let mut done_1 = block(async {
            nb = world.look_up("hermes_cli.nous_billing").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        world
                            .call(
                                &failed,
                                "__call__",
                                Args::default().with("error", text("billing client unavailable")),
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
        let mut payload = Val::None;
        let mut done_3 = block(async {
            payload = world
                .call(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([nb.clone(), endpoint.clone()]),
                    )
                    .await?,
                    "__call__",
                    Args::default().with("timeout", timeout.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.get(&nb, "BillingAuthError").await?).await? {
                let exc = Val::from(error_4.clone());
                done_3 = block(async {
                    return Ok(Flow::Return(
                        world
                            .call(
                                &failed,
                                "__call__",
                                Args::default().with(
                                    "failure",
                                    world
                                        .call(
                                            &nb,
                                            "classify_billing_lookup_failure",
                                            Args::new([exc.clone()]),
                                        )
                                        .await?,
                                ),
                            )
                            .await?,
                    ));
                })
                .await;
            } else if takes(world, &error_4, &world.get(&nb, "BillingError").await?).await? {
                let exc = Val::from(error_4.clone());
                done_3 = block(async {
                    world
                        .call(
                            &log,
                            "debug",
                            Args::new([
                                text("%s ▸ /state fetch failed (fail-open)"),
                                label.clone(),
                            ])
                            .with("exc_info", error_4.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(
                        world
                            .call(
                                &failed,
                                "__call__",
                                Args::default()
                                    .with(
                                        "error",
                                        call(world, "builtins:str", Args::new([exc.clone()]))
                                            .await?,
                                    )
                                    .with(
                                        "failure",
                                        world
                                            .call(
                                                &nb,
                                                "classify_billing_lookup_failure",
                                                Args::new([exc.clone()]),
                                            )
                                            .await?,
                                    ),
                            )
                            .await?,
                    ));
                })
                .await;
            } else if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_4.clone());
                done_3 = block(async {
                    world
                        .call(
                            &log,
                            "debug",
                            Args::new([
                                text("%s ▸ /state unexpected error (fail-open)"),
                                label.clone(),
                            ])
                            .with("exc_info", error_4.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(
                        world
                            .call(
                                &failed,
                                "__call__",
                                Args::default()
                                    .with("error", {
                                        let mut shown_5 = String::new();
                                        shown_5.push_str("could not load ");
                                        shown_5 += &shown(world, &label, ' ', "").await?;
                                        shown_5.push_str(" state");
                                        Val::from(shown_5)
                                    })
                                    .with(
                                        "failure",
                                        world
                                            .call(
                                                &nb,
                                                "classify_billing_lookup_failure",
                                                Args::new([exc.clone()]),
                                            )
                                            .await?,
                                    ),
                            )
                            .await?,
                    ));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let raw_portal = if world
            .is_instance(&payload, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&payload, "get", Args::new([text("portalUrl")]))
                .await?
        } else {
            Val::None
        };
        let mut portal_url = if world.is_true(&raw_portal).await? {
            world
                .call(
                    &nb,
                    "_absolutize_portal_url",
                    Args::new([raw_portal.clone()]),
                )
                .await?
        } else {
            Val::None
        };
        if !world.is_true(&portal_url).await? {
            let mut done_6 = block(async {
                portal_url = world
                    .call(
                        &portal_fallback,
                        "__call__",
                        Args::new([world
                            .call(&nb, "resolve_portal_base_url", Args::default())
                            .await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                    done_6 = block(async {
                        portal_url = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        world
            .call(
                &parse,
                "__call__",
                Args::new([payload.clone(), portal_url.clone()]),
            )
            .await
    })
}

/// `agent.billing_view:build_billing_state`
fn build_billing_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout = locals.take("timeout");
        let fixture = call(
            world,
            "agent.billing_view:_dev_fixture_billing_state",
            Args::default(),
        )
        .await?;
        if !fixture.is_none() {
            return Ok(fixture.clone());
        }
        call(
            world,
            "agent.billing_view:fetch_portal_state",
            Args::new([text("get_billing_state"), text("billing")])
                .with("timeout", timeout.clone())
                .with("log", world.look_up("agent.billing_view:logger").await?)
                .with(
                    "failed",
                    world.closure(
                        "agent.billing_view:build_billing_state.<locals>.<lambda>",
                        &[],
                        build_billing_state_lambda,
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
                        "agent.billing_view:build_billing_state.<locals>.<lambda>",
                        &[],
                        build_billing_state_lambda_2,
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
                        "agent.billing_view:build_billing_state.<locals>.<lambda>",
                        &[],
                        build_billing_state_lambda_3,
                        vec![Param {
                            name: "base",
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

/// `agent.billing_view:build_billing_state.<locals>.<lambda>`
fn build_billing_state_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kw = locals.take("kw");
        Ok(call(
            world,
            "agent.billing_view:BillingState",
            Args::default()
                .with("logged_in", Val::Bool(false))
                .all_named(&kw, world)
                .await?,
        )
        .await?)
    })
}

/// `agent.billing_view:build_billing_state.<locals>.<lambda>`
fn build_billing_state_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let portal_url = locals.take("portal_url");
        Ok(call(
            world,
            "agent.billing_view:billing_state_from_payload",
            Args::new([payload.clone()]).with("portal_url", portal_url.clone()),
        )
        .await?)
    })
}

/// `agent.billing_view:build_billing_state.<locals>.<lambda>`
fn build_billing_state_lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base = locals.take("base");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world.call(&base, "rstrip", Args::new([text("/")])).await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("/billing?topup=open");
            Val::from(shown_1)
        })
    })
}

/// `agent.billing_view:_dev_fixture_billing_state`
fn dev_fixture_billing_state(locals: Locals) -> BoxFuture<'static, Result> {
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
                                Args::new([text("HERMES_DEV_BILLING_FIXTURE")]),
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
                &world.look_up("agent.billing_view:_FIXTURE_ALIASES").await?,
                "get",
                Args::new([name.clone(), name.clone()]),
            )
            .await?;
        if equal(world, &name, &text("logged-out")).await? {
            return call(
                world,
                "agent.billing_view:BillingState",
                Args::default().with("logged_in", Val::Bool(false)),
            )
            .await;
        }
        let common = call(
            world,
            "builtins:dict",
            Args::default()
                .with("logged_in", Val::Bool(true))
                .with("org_id", text("org_acme"))
                .with("org_slug", text("acme"))
                .with("org_name", text("Acme Inc"))
                .with("role", text("OWNER"))
                .with(
                    "balance_usd",
                    call(
                        world,
                        "agent.billing_view:Decimal",
                        Args::new([text("3.40")]),
                    )
                    .await?,
                )
                .with("cli_billing_enabled", Val::Bool(true))
                .with(
                    "min_usd",
                    call(
                        world,
                        "agent.billing_view:Decimal",
                        Args::new([Val::Int(5)]),
                    )
                    .await?,
                )
                .with(
                    "max_usd",
                    call(
                        world,
                        "agent.billing_view:Decimal",
                        Args::new([Val::Int(500)]),
                    )
                    .await?,
                )
                .with(
                    "charge_presets",
                    Val::tuple([
                        call(
                            world,
                            "agent.billing_view:Decimal",
                            Args::new([Val::Int(10)]),
                        )
                        .await?,
                        call(
                            world,
                            "agent.billing_view:Decimal",
                            Args::new([Val::Int(25)]),
                        )
                        .await?,
                        call(
                            world,
                            "agent.billing_view:Decimal",
                            Args::new([Val::Int(50)]),
                        )
                        .await?,
                    ]),
                )
                .with(
                    "portal_url",
                    text("https://portal.nousresearch.com/billing?topup=open"),
                ),
        )
        .await?;
        let card = call(
            world,
            "agent.billing_view:CardInfo",
            Args::default()
                .with("brand", text("Visa"))
                .with("last4", text("4242")),
        )
        .await?;
        let overrides = {
            let new_2 = NewDict::default();
            new_2.put(
                text("nocard"),
                call(
                    world,
                    "builtins:dict",
                    Args::default().with("card", Val::None),
                )
                .await?,
            );
            new_2.put(
                text("card"),
                call(
                    world,
                    "builtins:dict",
                    Args::default().with("card", card.clone()),
                )
                .await?,
            );
            new_2.put(
                text("card-sub"),
                call(
                    world,
                    "builtins:dict",
                    Args::default().with(
                        "card",
                        call(
                            world,
                            "agent.billing_view:CardInfo",
                            Args::default()
                                .with("brand", text("Visa"))
                                .with("last4", text("4242"))
                                .with("resolved_via", text("subPin")),
                        )
                        .await?,
                    ),
                )
                .await?,
            );
            new_2.put(
                text("card-autoreload"),
                call(
                    world,
                    "builtins:dict",
                    Args::default().with("card", card.clone()).with(
                        "auto_reload",
                        call(
                            world,
                            "agent.billing_view:AutoReload",
                            Args::default()
                                .with("enabled", Val::Bool(true))
                                .with(
                                    "threshold_usd",
                                    call(
                                        world,
                                        "agent.billing_view:Decimal",
                                        Args::new([Val::Int(5)]),
                                    )
                                    .await?,
                                )
                                .with(
                                    "reload_to_usd",
                                    call(
                                        world,
                                        "agent.billing_view:Decimal",
                                        Args::new([Val::Int(25)]),
                                    )
                                    .await?,
                                ),
                        )
                        .await?,
                    ),
                )
                .await?,
            );
            new_2.put(
                text("notadmin"),
                call(
                    world,
                    "builtins:dict",
                    Args::default()
                        .with("card", card.clone())
                        .with("role", text("MEMBER")),
                )
                .await?,
            );
            new_2.put(
                text("billing-off"),
                call(
                    world,
                    "builtins:dict",
                    Args::default()
                        .with("card", Val::None)
                        .with("cli_billing_enabled", Val::Bool(false)),
                )
                .await?,
            );
            new_2.done()
        };
        if !contains(world, &overrides, &name).await? {
            return call(
                world,
                "agent.billing_view:BillingState",
                Args::default()
                    .with("logged_in", Val::Bool(false))
                    .with("error", {
                        let mut shown_3 = String::new();
                        shown_3.push_str("unknown HERMES_DEV_BILLING_FIXTURE: ");
                        shown_3 += &shown(world, &name, ' ', "").await?;
                        Val::from(shown_3)
                    }),
            )
            .await;
        }
        call(
            world,
            "agent.billing_view:BillingState",
            Args::default()
                .all_named(
                    &{
                        let new_4 = NewDict::default();
                        new_4.all(&common, world).await?;
                        new_4
                            .all(&item(world, &overrides, &name).await?, world)
                            .await?;
                        new_4.done()
                    },
                    world,
                )
                .await?,
        )
        .await
    })
}

/// `agent.billing_view:new_idempotency_key`
fn new_idempotency_key(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "builtins:str",
            Args::new([call(world, "uuid:uuid4", Args::default()).await?]),
        )
        .await
    })
}

/// `agent.billing_view:validate_charge_amount`
fn validate_charge_amount(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let min_usd = locals.take("min_usd");
        let max_usd = locals.take("max_usd");
        let amount = call(
            world,
            "agent.billing_view:parse_money",
            Args::new([world
                .call(
                    &world
                        .call(
                            &world
                                .call(
                                    &{
                                        let first_1 = raw.clone();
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
                            "lstrip",
                            Args::new([text("$")]),
                        )
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?]),
        )
        .await?;
        let mut error = Val::None;
        if amount.is_none() {
            error = text("Enter a dollar amount, e.g. 100");
        } else if ordered(world, &amount, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            error = text("Amount must be greater than $0");
        } else if !equal(
            world,
            &amount,
            &world
                .call(
                    &amount,
                    "quantize",
                    Args::new([call(
                        world,
                        "agent.billing_view:Decimal",
                        Args::new([text("0.01")]),
                    )
                    .await?]),
                )
                .await?,
        )
        .await?
        {
            error = text("Amount can't be smaller than a cent");
        } else if !min_usd.is_none()
            && (ordered(world, &amount, &min_usd, std::cmp::Ordering::is_lt).await?)
        {
            error = {
                let mut shown_2 = String::new();
                shown_2.push_str("Minimum is ");
                shown_2 += &shown(
                    world,
                    &call(
                        world,
                        "agent.billing_view:format_money",
                        Args::new([min_usd.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_2)
            };
        } else if !max_usd.is_none()
            && (ordered(world, &amount, &max_usd, std::cmp::Ordering::is_gt).await?)
        {
            error = {
                let mut shown_3 = String::new();
                shown_3.push_str("Maximum is ");
                shown_3 += &shown(
                    world,
                    &call(
                        world,
                        "agent.billing_view:format_money",
                        Args::new([max_usd.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_3)
            };
        } else {
            return call(
                world,
                "agent.billing_view:AmountValidation",
                Args::default()
                    .with("ok", Val::Bool(true))
                    .with("amount", amount.clone()),
            )
            .await;
        }
        call(
            world,
            "agent.billing_view:AmountValidation",
            Args::default()
                .with("ok", Val::Bool(false))
                .with("error", error.clone()),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.billing_view:parse_money", parse_money),
    code!("agent.billing_view:format_money", format_money),
    code!("agent.billing_view:_optional_str", optional_str),
    code!("agent.billing_view:_dict_parser", dict_parser),
    code!("agent.billing_view:CardInfo.masked", card_info_masked),
    code!(
        "agent.billing_view:CardInfo.provenance",
        card_info_provenance
    ),
    code!("agent.billing_view:CardInfo.display", card_info_display),
    code!(
        "agent.billing_view:OrgRoleCapability.is_admin",
        org_role_capability_is_admin
    ),
    code!(
        "agent.billing_view:OrgRoleCapability.can_change_plan",
        org_role_capability_can_change_plan
    ),
    code!(
        "agent.billing_view:BillingState.can_charge",
        billing_state_can_charge
    ),
    code!("agent.billing_view:_parse_card", parse_card),
    code!(
        "agent.billing_view:_parse_payment_method",
        parse_payment_method
    ),
    code!("agent.billing_view:_parse_monthly_cap", parse_monthly_cap),
    code!("agent.billing_view:_parse_auto_reload", parse_auto_reload),
    code!(
        "agent.billing_view:_parse_auto_reload_card",
        parse_auto_reload_card
    ),
    code!("agent.billing_view:parse_org_fields", parse_org_fields),
    code!(
        "agent.billing_view:billing_state_from_payload",
        billing_state_from_payload
    ),
    code!(
        "agent.billing_view:_parse_keep_going_on_credits",
        parse_keep_going_on_credits
    ),
    code!("agent.billing_view:fetch_portal_state", fetch_portal_state),
    code!(
        "agent.billing_view:build_billing_state",
        build_billing_state
    ),
    code!(
        "agent.billing_view:_dev_fixture_billing_state",
        dev_fixture_billing_state
    ),
    code!(
        "agent.billing_view:new_idempotency_key",
        new_idempotency_key
    ),
    code!(
        "agent.billing_view:validate_charge_amount",
        validate_charge_amount
    ),
];
