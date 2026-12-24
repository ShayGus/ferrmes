//! `agent.account_usage_nous` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.account_usage_nous:_fmt_usd`
fn fmt_usd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let d = locals.take("d");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("$");
            shown_1 += &shown(world, &d, ' ', ",.2f").await?;
            Val::from(shown_1)
        })
    })
}

/// `agent.account_usage_nous:_is_finite_num`
fn is_finite_num(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let v = locals.take("v");
        Ok({
            let first_2 = Val::Bool(
                world
                    .is_instance(
                        &v,
                        &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                    )
                    .await?,
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 =
                        Val::Bool(!(world.is_instance(&v, &world.name("builtins:bool")?).await?));
                    if world.is_true(&first_1).await? {
                        call(world, "math:isfinite", Args::new([v.clone()])).await?
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `agent.account_usage_nous:_nous_snapshot`
fn nous_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let windows = locals.take("windows");
        let details = locals.take("details");
        let tail = locals.take("tail");
        let source = locals.take("source");
        let plan = locals.take("plan");
        let usage_window = locals.take("usage_window");
        let snapshot = world.look_up("agent.account_usage:_snapshot").await?;
        if !world.is_true(&windows).await? && !world.is_true(&details).await? {
            return Ok(Val::None);
        }
        world
            .call(
                &snapshot,
                "__call__",
                Args::new([
                    text("nous"),
                    source.clone(),
                    windows.clone(),
                    op(world, Op::Add, &details, &tail).await?,
                ])
                .with("title", text("Nous credits"))
                .with("plan", plan.clone())
                .with("usage_window", usage_window.clone()),
            )
            .await
    })
}

/// `agent.account_usage_nous:_bp_window`
fn bp_window(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let label = locals.take("label");
        let used_bp = locals.take("used_bp");
        let resets_at_ms = locals.take("resets_at_ms");
        let accountusagewindow = world
            .look_up("agent.account_usage:AccountUsageWindow")
            .await?;
        if world
            .is_instance(&used_bp, &world.name("builtins:bool")?)
            .await?
            || !(world
                .is_instance(&used_bp, &world.name("builtins:int")?)
                .await?)
        {
            return Ok(Val::None);
        }
        let known = {
            let first_1 = Val::Bool(
                world
                    .is_instance(&resets_at_ms, &world.name("builtins:int")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(
                    !(world
                        .is_instance(&resets_at_ms, &world.name("builtins:bool")?)
                        .await?),
                )
            } else {
                first_1
            }
        };
        let reset_at = if world.is_true(&known).await? {
            world
                .call(
                    &world.look_up("agent.account_usage_nous:datetime").await?,
                    "fromtimestamp",
                    Args::new([op(world, Op::Div, &resets_at_ms, &Val::Int(1000)).await?])
                        .with("tz", world.look_up("agent.account_usage_nous:UTC").await?),
                )
                .await?
        } else {
            Val::None
        };
        world
            .call(
                &accountusagewindow,
                "__call__",
                Args::default()
                    .with("label", label.clone())
                    .with(
                        "used_percent",
                        call(
                            world,
                            "builtins:max",
                            Args::new([
                                Val::Float(0.0),
                                call(
                                    world,
                                    "builtins:min",
                                    Args::new([
                                        Val::Float(100.0),
                                        op(
                                            world,
                                            Op::Mul,
                                            &op(
                                                world,
                                                Op::Div,
                                                &used_bp,
                                                &world
                                                    .look_up("agent.account_usage_nous:BP_FULL")
                                                    .await?,
                                            )
                                            .await?,
                                            &Val::Float(100.0),
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    )
                    .with("reset_at", reset_at.clone()),
            )
            .await
    })
}

/// `agent.account_usage_nous:_window_top_tier_line`
fn window_top_tier_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let reset_at = locals.take("reset_at");
        let keep_going_on_credits = locals.take("keep_going_on_credits");
        let mut resets = text("");
        if world
            .is_instance(
                &reset_at,
                &world.look_up("agent.account_usage_nous:datetime").await?,
            )
            .await?
        {
            let local = world.call(&reset_at, "astimezone", Args::default()).await?;
            resets = {
                let mut shown_1 = String::new();
                shown_1.push_str(" Resets ");
                shown_1 += &shown(world, &local, ' ', "%b").await?;
                shown_1.push_str(" ");
                shown_1 += &shown(world, &world.get(&local, "day").await?, ' ', "").await?;
                shown_1.push_str(".");
                Val::from(shown_1)
            };
        }
        let tail = if matches!(keep_going_on_credits.clone(), Val::Bool(false)) {
            text(" Your other included usage is still available.")
        } else {
            text(" Past this, large models use your credits.")
        };
        Ok({
            let mut shown_2 = String::new();
            shown_2 += &shown(
                world,
                &world
                    .look_up("agent.account_usage_nous:_WINDOW_TOP_TIER_USED_UP")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_2 += &shown(world, &resets, ' ', "").await?;
            shown_2 += &shown(world, &tail, ' ', "").await?;
            Val::from(shown_2)
        })
    })
}

/// `agent.account_usage_nous:_usage_window_rows`
fn usage_window_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let gauges = locals.take("gauges");
        let paused_reason = locals.take("paused_reason");
        let keep_going_on_credits = locals.take("keep_going_on_credits");
        let cta = locals.take("cta");
        let scope_top_tier = world.look_up("agent.usage_gauges:SCOPE_TOP_TIER").await?;
        let all_scope = world.look_up("agent.usage_gauges:all_scope").await?;
        let gauge_title = world.look_up("agent.usage_gauges:gauge_title").await?;
        let parse_gauges = world.look_up("agent.usage_gauges:parse_gauges").await?;
        let parsed = world
            .call(&parse_gauges, "__call__", Args::new([gauges.clone()]))
            .await?;
        if !world.is_true(&parsed).await?
            || !(world
                .is_true(
                    &world
                        .call(&all_scope, "__call__", Args::new([parsed.clone()]))
                        .await?,
                )
                .await?)
        {
            return Ok(Val::tuple([list(vec![]), list(vec![])]));
        }
        let out = list(vec![]);
        let mut top_row = Val::None;
        let mut top_full = Val::Bool(false);
        let mut each_1 = Each::of(world, &parsed).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let g = thing_2;
            let row = call(
                world,
                "agent.account_usage_nous:_bp_window",
                Args::new([
                    world
                        .call(&gauge_title, "__call__", Args::new([g.clone()]))
                        .await?,
                    world.get(&g, "used_bp").await?,
                    world.get(&g, "resets_at_ms").await?,
                ]),
            )
            .await?;
            if row.is_none() {
                continue;
            }
            world.call(&out, "append", Args::new([row.clone()])).await?;
            if equal(world, &world.get(&g, "scope").await?, &scope_top_tier).await? {
                let [part_3, part_4] = unpack(
                    world,
                    &Val::tuple([row.clone(), world.get(&g, "full").await?]),
                )
                .await?;
                top_row = part_3;
                top_full = part_4;
            }
        }
        let lines = list(vec![]);
        if world.is_true(&top_full).await? {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([call(
                        world,
                        "agent.account_usage_nous:_window_top_tier_line",
                        Args::new([
                            if world.is_true(&top_row).await? {
                                world.get(&top_row, "reset_at").await?
                            } else {
                                Val::None
                            },
                            keep_going_on_credits.clone(),
                        ]),
                    )
                    .await?]),
                )
                .await?;
        }
        if world
            .is_instance(&paused_reason, &world.name("builtins:str")?)
            .await?
            && world.is_true(&paused_reason).await?
        {
            let paused_for_payment = world
                .look_up("agent.usage_gauges:paused_for_payment")
                .await?;
            world
                .call(
                    &lines,
                    "append",
                    Args::new([
                        if world
                            .is_true(
                                &world
                                    .call(
                                        &paused_for_payment,
                                        "__call__",
                                        Args::new([paused_reason.clone()]),
                                    )
                                    .await?,
                            )
                            .await?
                        {
                            world
                                .look_up("agent.account_usage_nous:_WINDOW_PAUSED_LINE")
                                .await?
                        } else {
                            world
                                .look_up("agent.account_usage_nous:_WINDOW_PAUSED_OTHER_LINE")
                                .await?
                        },
                    ]),
                )
                .await?;
        } else if matches!(keep_going_on_credits.clone(), Val::Bool(false)) {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([if world.is_true(&cta).await? {
                        world
                            .look_up("agent.account_usage_nous:_WINDOW_KEEP_GOING_OFF_LINE")
                            .await?
                    } else {
                        world
                            .look_up("agent.account_usage_nous:_WINDOW_KEEP_GOING_OFF_STATUS")
                            .await?
                    }]),
                )
                .await?;
        } else if matches!(keep_going_on_credits.clone(), Val::Bool(true)) {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([world
                        .look_up("agent.account_usage_nous:_WINDOW_KEEP_GOING_ON_LINE")
                        .await?]),
                )
                .await?;
        }
        Ok(Val::tuple([out.clone(), lines.clone()]))
    })
}

/// `agent.account_usage_nous:build_nous_credits_snapshot`
fn build_nous_credits_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let account_info = locals.take("account_info");
        let cta = locals.take("cta");
        let accountusagewindow = world
            .look_up("agent.account_usage:AccountUsageWindow")
            .await?;
        let mut done_1 = block(async {
            let nous_portal_topup_url = world
                .look_up("hermes_cli.nous_account:nous_portal_topup_url")
                .await?;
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
                return Ok(Flow::Return(Val::None));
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
            let mut windows = list(vec![]);
            let details = list(vec![]);
            let uw = call(
                world,
                "builtins:getattr",
                Args::new([account_info.clone(), text("usage_window"), Val::None]),
            )
            .await?;
            let mut window_lines = Val::None;
            if !uw.is_none() {
                let [part_2, part_3] = unpack(
                    world,
                    &call(
                        world,
                        "agent.account_usage_nous:_usage_window_rows",
                        Args::new([call(
                            world,
                            "builtins:getattr",
                            Args::new([uw.clone(), text("gauges"), Val::None]),
                        )
                        .await?])
                        .with(
                            "paused_reason",
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([uw.clone(), text("paused_reason"), Val::None]),
                            )
                            .await?,
                        )
                        .with(
                            "keep_going_on_credits",
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([uw.clone(), text("keep_going_on_credits"), Val::None]),
                            )
                            .await?,
                        )
                        .with("cta", cta.clone()),
                    )
                    .await?,
                )
                .await?;
                windows = part_2;
                window_lines = part_3;
            }
            let mut period_end = Val::None;
            if world.is_true(&windows).await? {
                world
                    .call(&details, "extend", Args::new([window_lines.clone()]))
                    .await?;
                let topup = if !access.is_none() {
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            access.clone(),
                            text("purchased_credits_remaining"),
                            Val::None,
                        ]),
                    )
                    .await?
                } else {
                    Val::None
                };
                if world
                    .is_true(
                        &call(
                            world,
                            "agent.account_usage_nous:_is_finite_num",
                            Args::new([topup.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    world
                        .call(
                            &details,
                            "append",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4.push_str("Top-up credits: ");
                                shown_4 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "agent.account_usage_nous:_fmt_usd",
                                        Args::new([topup.clone()]),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_4)
                            }]),
                        )
                        .await?;
                }
                if matches!(
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([account_info.clone(), text("paid_service_access"), Val::None])
                    )
                    .await?,
                    Val::Bool(false)
                ) && !world.is_true(&window_lines).await?
                {
                    world
                        .call(
                            &details,
                            "append",
                            Args::new([world
                                .look_up("agent.account_usage_nous:_DEPLETED_LINE")
                                .await?]),
                        )
                        .await?;
                }
                if !sub.is_none()
                    && world
                        .is_true(&{
                            period_end = call(
                                world,
                                "builtins:getattr",
                                Args::new([sub.clone(), text("current_period_end"), Val::None]),
                            )
                            .await?;
                            period_end.clone()
                        })
                        .await?
                {
                    let format_renews = world.look_up("agent.billing_usage:format_renews").await?;
                    world
                        .call(
                            &details,
                            "append",
                            Args::new([{
                                let mut shown_5 = String::new();
                                shown_5.push_str("Renews: ");
                                shown_5 += &shown(
                                    world,
                                    &{
                                        let first_6 = world
                                            .call(
                                                &format_renews,
                                                "__call__",
                                                Args::new([period_end.clone()]),
                                            )
                                            .await?;
                                        if world.is_true(&first_6).await? {
                                            first_6
                                        } else {
                                            period_end.clone()
                                        }
                                    },
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_5)
                            }]),
                        )
                        .await?;
                }
                return Ok(Flow::Return(
                    call(
                        world,
                        "agent.account_usage_nous:_nous_snapshot",
                        Args::new([
                            windows.clone(),
                            details.clone(),
                            if world.is_true(&cta).await? {
                                list(vec![text("Top up via /billing topup")])
                            } else {
                                list(vec![])
                            },
                        ])
                        .with("source", text("portal-account"))
                        .with(
                            "plan",
                            if !sub.is_none() {
                                call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([sub.clone(), text("plan"), Val::None]),
                                )
                                .await?
                            } else {
                                Val::None
                            },
                        )
                        .with("usage_window", Val::Bool(true)),
                    )
                    .await?,
                ));
            }
            if !sub.is_none() {
                let cap = call(
                    world,
                    "builtins:getattr",
                    Args::new([sub.clone(), text("monthly_credits"), Val::None]),
                )
                .await?;
                let sub_remaining = call(
                    world,
                    "builtins:getattr",
                    Args::new([sub.clone(), text("credits_remaining"), Val::None]),
                )
                .await?;
                if world
                    .is_true(
                        &call(
                            world,
                            "agent.account_usage_nous:_is_finite_num",
                            Args::new([cap.clone()]),
                        )
                        .await?,
                    )
                    .await?
                    && (ordered(world, &cap, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
                    && world
                        .is_true(
                            &call(
                                world,
                                "agent.account_usage_nous:_is_finite_num",
                                Args::new([sub_remaining.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    && (ordered(world, &sub_remaining, &cap, std::cmp::Ordering::is_le).await?)
                {
                    world
                        .call(
                            &windows,
                            "append",
                            Args::new([world
                                .call(
                                    &accountusagewindow,
                                    "__call__",
                                    Args::default()
                                        .with("label", text("Subscription"))
                                        .with(
                                            "used_percent",
                                            call(
                                                world,
                                                "builtins:max",
                                                Args::new([
                                                    Val::Float(0.0),
                                                    call(
                                                        world,
                                                        "builtins:min",
                                                        Args::new([
                                                            Val::Float(100.0),
                                                            op(
                                                                world,
                                                                Op::Mul,
                                                                &op(
                                                                    world,
                                                                    Op::Div,
                                                                    &op(
                                                                        world,
                                                                        Op::Sub,
                                                                        &cap,
                                                                        &sub_remaining,
                                                                    )
                                                                    .await?,
                                                                    &cap,
                                                                )
                                                                .await?,
                                                                &Val::Float(100.0),
                                                            )
                                                            .await?,
                                                        ]),
                                                    )
                                                    .await?,
                                                ]),
                                            )
                                            .await?,
                                        )
                                        .with("detail", {
                                            let mut shown_7 = String::new();
                                            shown_7 += &shown(
                                                world,
                                                &call(
                                                    world,
                                                    "agent.account_usage_nous:_fmt_usd",
                                                    Args::new([sub_remaining.clone()]),
                                                )
                                                .await?,
                                                ' ',
                                                "",
                                            )
                                            .await?;
                                            shown_7.push_str(" of ");
                                            shown_7 += &shown(
                                                world,
                                                &call(
                                                    world,
                                                    "agent.account_usage_nous:_fmt_usd",
                                                    Args::new([cap.clone()]),
                                                )
                                                .await?,
                                                ' ',
                                                "",
                                            )
                                            .await?;
                                            shown_7.push_str(" left");
                                            Val::from(shown_7)
                                        }),
                                )
                                .await?]),
                        )
                        .await?;
                }
            }
            if !access.is_none() {
                let mut each_8 = Each::of(
                    world,
                    &Val::tuple([
                        Val::tuple([
                            text("subscription_credits_remaining"),
                            text("Subscription credits"),
                        ]),
                        Val::tuple([text("purchased_credits_remaining"), text("Top-up credits")]),
                        Val::tuple([text("total_usable_credits"), text("Total usable")]),
                    ]),
                )
                .await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let [part_10, part_11] = unpack(world, &thing_9).await?;
                    let attr = part_10;
                    let label = part_11;
                    let value = call(
                        world,
                        "builtins:getattr",
                        Args::new([access.clone(), attr.clone(), Val::None]),
                    )
                    .await?;
                    if world
                        .is_true(
                            &call(
                                world,
                                "agent.account_usage_nous:_is_finite_num",
                                Args::new([value.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        world
                            .call(
                                &details,
                                "append",
                                Args::new([{
                                    let mut shown_12 = String::new();
                                    shown_12 += &shown(world, &label, ' ', "").await?;
                                    shown_12.push_str(": ");
                                    shown_12 += &shown(
                                        world,
                                        &call(
                                            world,
                                            "agent.account_usage_nous:_fmt_usd",
                                            Args::new([value.clone()]),
                                        )
                                        .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_12)
                                }]),
                            )
                            .await?;
                    }
                }
            }
            if !sub.is_none() {
                let rollover = call(
                    world,
                    "builtins:getattr",
                    Args::new([sub.clone(), text("rollover_credits"), Val::None]),
                )
                .await?;
                if world
                    .is_true(
                        &call(
                            world,
                            "agent.account_usage_nous:_is_finite_num",
                            Args::new([rollover.clone()]),
                        )
                        .await?,
                    )
                    .await?
                    && (ordered(world, &rollover, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
                {
                    world
                        .call(
                            &details,
                            "append",
                            Args::new([{
                                let mut shown_13 = String::new();
                                shown_13.push_str("Rollover: ");
                                shown_13 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "agent.account_usage_nous:_fmt_usd",
                                        Args::new([rollover.clone()]),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_13)
                            }]),
                        )
                        .await?;
                }
                period_end = call(
                    world,
                    "builtins:getattr",
                    Args::new([sub.clone(), text("current_period_end"), Val::None]),
                )
                .await?;
                if world.is_true(&period_end).await? {
                    world
                        .call(
                            &details,
                            "append",
                            Args::new([{
                                let mut shown_14 = String::new();
                                shown_14.push_str("Renews: ");
                                shown_14 += &shown(world, &period_end, ' ', "").await?;
                                Val::from(shown_14)
                            }]),
                        )
                        .await?;
                }
            }
            if matches!(
                call(
                    world,
                    "builtins:getattr",
                    Args::new([account_info.clone(), text("paid_service_access"), Val::None])
                )
                .await?,
                Val::Bool(false)
            ) {
                world
                    .call(
                        &details,
                        "append",
                        Args::new([world
                            .look_up("agent.account_usage_nous:_DEPLETED_LINE")
                            .await?]),
                    )
                    .await?;
            }
            let tail = if world.is_true(&cta).await? {
                list(vec![
                    {
                        let mut shown_15 = String::new();
                        shown_15.push_str("Top up: ");
                        shown_15 += &shown(
                            world,
                            &world
                                .call(
                                    &nous_portal_topup_url,
                                    "__call__",
                                    Args::new([account_info.clone()]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_15)
                    },
                    text("(or run /billing topup)"),
                ])
            } else {
                list(vec![])
            };
            return Ok(Flow::Return(
                call(
                    world,
                    "agent.account_usage_nous:_nous_snapshot",
                    Args::new([windows.clone(), details.clone(), tail.clone()])
                        .with("source", text("portal-account"))
                        .with(
                            "plan",
                            if !sub.is_none() {
                                call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([sub.clone(), text("plan"), Val::None]),
                                )
                                .await?
                            } else {
                                Val::None
                            },
                        ),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_16) = &done_1 {
            let error_16 = error_16.clone();
            if takes(
                world,
                &error_16,
                &Val::tuple([
                    world.name("builtins:AttributeError")?,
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

/// `agent.account_usage_nous:_nous_logged_in`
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

/// `agent.account_usage_nous:_fetch_portal_account`
fn fetch_portal_account(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout = locals.take("timeout");
        let stored_token_only = locals.take("stored_token_only");
        let contextvars = world.look_up("contextvars").await?;
        let partial = world.look_up("functools:partial").await?;
        let get_nous_portal_account_info = world
            .look_up("hermes_cli.nous_account:get_nous_portal_account_info")
            .await?;
        let stored_token_account_info = world
            .look_up("hermes_cli.nous_account:stored_token_account_info")
            .await?;
        let daemonthreadpoolexecutor = world
            .look_up("agent.daemon_pool:DaemonThreadPoolExecutor")
            .await?;
        let context = world
            .call(&contextvars, "copy_context", Args::default())
            .await?;
        let pool = world
            .call(
                &daemonthreadpoolexecutor,
                "__call__",
                Args::default().with("max_workers", Val::Int(1)),
            )
            .await?;
        let read = if world.is_true(&stored_token_only).await? {
            stored_token_account_info.clone()
        } else {
            world
                .call(
                    &partial,
                    "__call__",
                    Args::new([get_nous_portal_account_info.clone()])
                        .with("force_fresh", Val::Bool(true)),
                )
                .await?
        };
        let future = world
            .call(
                &pool,
                "submit",
                Args::new([world.get(&context, "run").await?, read.clone()]),
            )
            .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &future,
                        "result",
                        Args::default().with("timeout", timeout.clone()),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:BaseException")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &future,
                            "add_done_callback",
                            Args::new([world.closure(
                                "agent.account_usage_nous:_fetch_portal_account.<locals>.<lambda>",
                                &[],
                                fetch_portal_account_lambda,
                                vec![Param {
                                    name: "f",
                                    kind: "",
                                    default: None,
                                }],
                                &[],
                            )]),
                        )
                        .await?;
                    return Err(error_2.clone());
                })
                .await;
            }
        }
        let end_3 = block(async {
            world
                .call(
                    &pool,
                    "shutdown",
                    Args::default().with("wait", Val::Bool(false)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_3 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.account_usage_nous:_fetch_portal_account.<locals>.<lambda>`
fn fetch_portal_account_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let f = locals.take("f");
        Ok(world.call(&f, "exception", Args::default()).await?)
    })
}

/// `agent.account_usage_nous:_header_gauge_percent`
fn header_gauge_percent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let bp = locals.take("bp");
        if world
            .is_instance(&bp, &world.name("builtins:bool")?)
            .await?
            || !(world.is_instance(&bp, &world.name("builtins:int")?).await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "builtins:max",
            Args::new([
                Val::Float(0.0),
                call(
                    world,
                    "builtins:min",
                    Args::new([
                        Val::Float(100.0),
                        op(
                            world,
                            Op::Mul,
                            &op(
                                world,
                                Op::Div,
                                &bp,
                                &world.look_up("agent.account_usage_nous:BP_FULL").await?,
                            )
                            .await?,
                            &Val::Float(100.0),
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

/// `agent.account_usage_nous:apply_header_gauge`
fn apply_header_gauge(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let snapshot = locals.take("snapshot");
        let credits_state = locals.take("credits_state");
        if snapshot.is_none()
            || !(world
                .is_true(&world.get(&snapshot, "usage_window").await?)
                .await?)
            || credits_state.is_none()
        {
            return Ok(snapshot.clone());
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([credits_state.clone(), text("from_header"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?)
            || !(world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            credits_state.clone(),
                            text("is_usage_window"),
                            Val::Bool(false),
                        ]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(snapshot.clone());
        }
        let gauge_title = world.look_up("agent.usage_gauges:gauge_title").await?;
        let mapping = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &{
                let first_4 = call(
                    world,
                    "builtins:getattr",
                    Args::new([credits_state.clone(), text("gauges"), Val::tuple([])]),
                )
                .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    Val::tuple([])
                }
            })
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let g = thing_3;
                new_1.put(
                    world
                        .call(&gauge_title, "__call__", Args::new([g.clone()]))
                        .await?,
                    Val::tuple([
                        world.get(&g, "used_bp").await?,
                        world.get(&g, "resets_at_ms").await?,
                    ]),
                );
            }
            new_1.done()
        };
        let now_ms = call(
            world,
            "builtins:int",
            Args::new([op(
                world,
                Op::Mul,
                &call(world, "time:time", Args::default()).await?,
                &Val::Int(1000),
            )
            .await?]),
        )
        .await?;
        let windows = list(vec![]);
        let mut changed = Val::Bool(false);
        let mut each_5 = Each::of(world, &world.get(&snapshot, "windows").await?).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let window = thing_6;
            let [part_7, part_8] = unpack(
                world,
                &world
                    .call(
                        &mapping,
                        "get",
                        Args::new([
                            world.get(&window, "label").await?,
                            Val::tuple([Val::None, Val::None]),
                        ]),
                    )
                    .await?,
            )
            .await?;
            let bp = part_7;
            let resets_at_ms = part_8;
            let stale = {
                let first_10 = Val::Bool(
                    world
                        .is_instance(&resets_at_ms, &world.name("builtins:int")?)
                        .await?,
                );
                if world.is_true(&first_10).await? {
                    {
                        let first_9 = Val::Bool(
                            !(world
                                .is_instance(&resets_at_ms, &world.name("builtins:bool")?)
                                .await?),
                        );
                        if world.is_true(&first_9).await? {
                            Val::Bool(
                                ordered(world, &now_ms, &resets_at_ms, std::cmp::Ordering::is_ge)
                                    .await?,
                            )
                        } else {
                            first_9
                        }
                    }
                } else {
                    first_10
                }
            };
            let header = if world.is_true(&stale).await? {
                Val::None
            } else {
                call(
                    world,
                    "agent.account_usage_nous:_header_gauge_percent",
                    Args::new([bp.clone()]),
                )
                .await?
            };
            let current = world.get(&window, "used_percent").await?;
            if header.is_none()
                || current.is_none()
                || (ordered(
                    world,
                    &header,
                    &call(world, "builtins:float", Args::new([current.clone()])).await?,
                    std::cmp::Ordering::is_le,
                )
                .await?)
            {
                world
                    .call(&windows, "append", Args::new([window.clone()]))
                    .await?;
                continue;
            }
            changed = Val::Bool(true);
            world
                .call(
                    &windows,
                    "append",
                    Args::new([call(
                        world,
                        "agent.account_usage_nous:replace",
                        Args::new([window.clone()]).with("used_percent", header.clone()),
                    )
                    .await?]),
                )
                .await?;
        }
        if !world.is_true(&changed).await? {
            return Ok(snapshot.clone());
        }
        let mut details = world.get(&snapshot, "details").await?;
        let top_gauge = call(
            world,
            "builtins:getattr",
            Args::new([credits_state.clone(), text("top_tier_gauge"), Val::None]),
        )
        .await?;
        let top = {
            let mut found_11 = None;
            let mut each_13 = Each::of(world, &windows).await?;
            'search_12: while let Some(thing_14) = each_13.next(world).await? {
                let w = thing_14;
                if !(!top_gauge.is_none()
                    && (equal(
                        world,
                        &world.get(&w, "label").await?,
                        &world
                            .call(&gauge_title, "__call__", Args::new([top_gauge.clone()]))
                            .await?,
                    )
                    .await?))
                {
                    continue;
                }
                found_11 = Some(w.clone());
                break 'search_12;
            }
            match found_11 {
                Some(found_11) => found_11,
                None => Val::None,
            }
        };
        if !top.is_none()
            && (ordered(
                world,
                &{
                    let first_19 = world.get(&top, "used_percent").await?;
                    if world.is_true(&first_19).await? {
                        first_19
                    } else {
                        Val::Int(0)
                    }
                },
                &Val::Int(100),
                std::cmp::Ordering::is_ge,
            )
            .await?)
        {
            if !({
                let mut found_15 = false;
                let mut each_17 = Each::of(world, &details).await?;
                'search_16: while let Some(thing_18) = each_17.next(world).await? {
                    let line = thing_18;
                    if (world
                        .is_true(
                            &world
                                .call(
                                    &line,
                                    "startswith",
                                    Args::new([world
                                        .look_up(
                                            "agent.account_usage_nous:_WINDOW_TOP_TIER_USED_UP",
                                        )
                                        .await?]),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        found_15 = true;
                        break 'search_16;
                    }
                }
                found_15
            }) {
                details = op(
                    world,
                    Op::Add,
                    &details,
                    &Val::tuple([call(
                        world,
                        "agent.account_usage_nous:_window_top_tier_line",
                        Args::new([
                            world.get(&top, "reset_at").await?,
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([
                                    credits_state.clone(),
                                    text("keep_going_on_credits"),
                                    Val::None,
                                ]),
                            )
                            .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
            }
        }
        call(
            world,
            "agent.account_usage_nous:replace",
            Args::new([snapshot.clone()])
                .with(
                    "windows",
                    call(world, "builtins:tuple", Args::new([windows.clone()])).await?,
                )
                .with("details", details.clone()),
        )
        .await
    })
}

/// `agent.account_usage_nous:nous_credits_lines`
fn nous_credits_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let markdown = locals.take("markdown");
        let timeout = locals.take("timeout");
        let credits_state = locals.take("credits_state");
        let nous_route = locals.take("nous_route");
        item(
            world,
            &call(
                world,
                "agent.account_usage_nous:nous_credits_view",
                Args::default()
                    .with("markdown", markdown.clone())
                    .with("timeout", timeout.clone())
                    .with("credits_state", credits_state.clone())
                    .with("nous_route", nous_route.clone()),
            )
            .await?,
            &Val::Int(0),
        )
        .await
    })
}

/// `agent.account_usage_nous:nous_credits_view`
fn nous_credits_view(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let markdown = locals.take("markdown");
        let timeout = locals.take("timeout");
        let credits_state = locals.take("credits_state");
        let nous_route = locals.take("nous_route");
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "agent.account_usage_nous:_nous_account_view",
                Args::default()
                    .with("markdown", markdown.clone())
                    .with("timeout", timeout.clone())
                    .with("credits_state", credits_state.clone())
                    .with("nous_route", nous_route.clone()),
            )
            .await?,
        )
        .await?;
        let lines = part_1;
        let is_window = part_2;
        let _account = part_3;
        Ok(Val::tuple([lines.clone(), is_window.clone()]))
    })
}

/// `agent.account_usage_nous:_nous_account_view`
fn nous_account_view(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let markdown = locals.take("markdown");
        let timeout = locals.take("timeout");
        let credits_state = locals.take("credits_state");
        let nous_route = locals.take("nous_route");
        let render_account_usage_lines = world
            .look_up("agent.account_usage:render_account_usage_lines")
            .await?;
        let mut fixture = Val::None;
        let mut done_1 = block(async {
            let dev_fixture_credits_state = world
                .look_up("agent.credits_tracker:dev_fixture_credits_state")
                .await?;
            fixture = world
                .call(&dev_fixture_credits_state, "__call__", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.account_usage_nous:logger").await?,
                            "debug",
                            Args::new([text("Dev credits fixture unavailable")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    fixture = Val::None;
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
        let mut snapshot = Val::None;
        if !fixture.is_none() {
            snapshot = call(
                world,
                "agent.account_usage_nous:_snapshot_from_credits_state",
                Args::new([fixture.clone()]),
            )
            .await?;
            return Ok(Val::tuple([
                world
                    .call(
                        &render_account_usage_lines,
                        "__call__",
                        Args::new([snapshot.clone()]).with("markdown", markdown.clone()),
                    )
                    .await?,
                call(
                    world,
                    "builtins:bool",
                    Args::new([{
                        let first_3 = snapshot.clone();
                        if world.is_true(&first_3).await? {
                            world.get(&snapshot, "usage_window").await?
                        } else {
                            first_3
                        }
                    }]),
                )
                .await?,
                Val::None,
            ]));
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "agent.account_usage_nous:_nous_logged_in",
                    Args::default(),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::tuple([list(vec![]), Val::Bool(false), Val::None]));
        }
        let mut done_4 = block(async {
            let account = call(
                world,
                "agent.account_usage_nous:_fetch_portal_account",
                Args::new([timeout.clone()]).with(
                    "stored_token_only",
                    Val::Bool(!world.is_true(&nous_route).await?),
                ),
            )
            .await?;
            snapshot = call(
                world,
                "agent.account_usage_nous:apply_header_gauge",
                Args::new([
                    call(
                        world,
                        "agent.account_usage_nous:build_nous_credits_snapshot",
                        Args::new([account.clone()]).with("cta", nous_route.clone()),
                    )
                    .await?,
                    credits_state.clone(),
                ]),
            )
            .await?;
            return Ok(Flow::Return(Val::tuple([
                world
                    .call(
                        &render_account_usage_lines,
                        "__call__",
                        Args::new([snapshot.clone()]).with("markdown", markdown.clone()),
                    )
                    .await?,
                call(
                    world,
                    "builtins:bool",
                    Args::new([{
                        let first_5 = snapshot.clone();
                        if world.is_true(&first_5).await? {
                            world.get(&snapshot, "usage_window").await?
                        } else {
                            first_5
                        }
                    }]),
                )
                .await?,
                account.clone(),
            ])));
        })
        .await;
        if let Err(error_6) = &done_4 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_4 = block(async {
                    world
                        .call(
                            &world.look_up("agent.account_usage_nous:logger").await?,
                            "debug",
                            Args::new([text(
                                "credits ▸ /usage portal fetch/render failed (fail-open)",
                            )])
                            .with("exc_info", error_6.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::tuple([
                        list(vec![]),
                        Val::Bool(false),
                        Val::None,
                    ])));
                })
                .await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.account_usage_nous:nous_credits_usage_fields`
fn nous_credits_usage_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let nous_route = locals.take("nous_route");
        let mut lines = Val::None;
        let mut is_window = Val::None;
        let mut done_1 = block(async {
            let [part_2, part_3] = unpack(
                world,
                &call(
                    world,
                    "agent.account_usage_nous:nous_credits_view",
                    Args::default()
                        .with(
                            "credits_state",
                            if world.is_true(&agent).await? {
                                call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([agent.clone(), text("_credits_state"), Val::None]),
                                )
                                .await?
                            } else {
                                Val::None
                            },
                        )
                        .with("nous_route", nous_route.clone()),
                )
                .await?,
            )
            .await?;
            lines = part_2;
            is_window = part_3;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.account_usage_nous:logger").await?,
                            "debug",
                            Args::new([text("credits ▸ /usage fields unavailable")])
                                .with("exc_info", error_4.clone()),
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
        lines = if world.is_true(&nous_route).await? || !world.is_true(&lines).await? {
            lines.clone()
        } else {
            list({
                let mut all_5 = Vec::new();
                all_5.push(
                    world
                        .look_up("agent.account_usage_nous:NOUS_OTHER_ROUTE_HEADING")
                        .await?,
                );
                all_5.extend(world.items(&lines).await?);
                all_5
            })
        };
        Ok(if world.is_true(&lines).await? {
            op(
                world,
                Op::Or,
                &{
                    let new_6 = NewDict::default();
                    new_6.put(text("credits_lines"), lines.clone());
                    new_6.done()
                },
                &if world.is_true(&is_window).await? {
                    {
                        let new_7 = NewDict::default();
                        new_7.put(text("credits_usage_window"), Val::Bool(true));
                        new_7.done()
                    }
                } else {
                    NewDict::default().done()
                },
            )
            .await?
        } else {
            NewDict::default().done()
        })
    })
}

/// `agent.account_usage_nous:nous_usage_lines`
fn nous_usage_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let nous_route = locals.take("nous_route");
        let markdown = locals.take("markdown");
        let credits_state = locals.take("credits_state");
        let lines = call(
            world,
            "agent.account_usage_nous:nous_credits_lines",
            Args::default()
                .with("markdown", markdown.clone())
                .with("credits_state", credits_state.clone())
                .with("nous_route", nous_route.clone()),
        )
        .await?;
        if world.is_true(&nous_route).await? || !world.is_true(&lines).await? {
            return Ok(lines.clone());
        }
        Ok(list({
            let mut all_1 = Vec::new();
            all_1.push(if world.is_true(&markdown).await? {
                {
                    let mut shown_2 = String::new();
                    shown_2.push_str("**");
                    shown_2 += &shown(
                        world,
                        &world
                            .look_up("agent.account_usage_nous:NOUS_OTHER_ROUTE_HEADING")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_2.push_str("**");
                    Val::from(shown_2)
                }
            } else {
                world
                    .look_up("agent.account_usage_nous:NOUS_OTHER_ROUTE_HEADING")
                    .await?
            });
            all_1.extend(world.items(&lines).await?);
            all_1
        }))
    })
}

/// `agent.account_usage_nous:nous_usage_view`
fn nous_usage_view(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let nous_route = locals.take("nous_route");
        let credits_state = locals.take("credits_state");
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "agent.account_usage_nous:_nous_account_view",
                Args::default()
                    .with("markdown", Val::Bool(false))
                    .with("timeout", Val::Float(10.0))
                    .with("credits_state", credits_state.clone())
                    .with("nous_route", nous_route.clone()),
            )
            .await?,
        )
        .await?;
        let lines = part_1;
        let _window = part_2;
        let account = part_3;
        if !world.is_true(&nous_route).await? {
            return Ok(Val::tuple([
                if world.is_true(&lines).await? {
                    list({
                        let mut all_4 = Vec::new();
                        all_4.push(
                            world
                                .look_up("agent.account_usage_nous:NOUS_OTHER_ROUTE_HEADING")
                                .await?,
                        );
                        all_4.extend(world.items(&lines).await?);
                        all_4
                    })
                } else {
                    list(vec![])
                },
                Val::None,
            ]));
        }
        let dev_fixture_usage_model = world
            .look_up("agent.billing_usage:_dev_fixture_usage_model")
            .await?;
        let usage_model_from_account = world
            .look_up("agent.billing_usage:usage_model_from_account")
            .await?;
        Ok(Val::tuple([lines.clone(), {
            let first_5 = world
                .call(&dev_fixture_usage_model, "__call__", Args::default())
                .await?;
            if world.is_true(&first_5).await? {
                first_5
            } else {
                world
                    .call(
                        &usage_model_from_account,
                        "__call__",
                        Args::new([account.clone()]),
                    )
                    .await?
            }
        }]))
    })
}

/// `agent.account_usage_nous:_snapshot_from_credits_state`
fn snapshot_from_credits_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state = locals.take("state");
        let accountusagewindow = world
            .look_up("agent.account_usage:AccountUsageWindow")
            .await?;
        let mut done_1 = block(async {
            if state.is_none() {
                return Ok(Flow::Return(Val::None));
            }
            let mut windows = list(vec![]);
            let details = list(vec![]);
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([state.clone(), text("is_usage_window"), Val::Bool(false)]),
                    )
                    .await?,
                )
                .await?
            {
                let [part_2, part_3] = unpack(
                    world,
                    &call(
                        world,
                        "agent.account_usage_nous:_usage_window_rows",
                        Args::new([world.get(&state, "gauges").await?])
                            .with("paused_reason", world.get(&state, "paused_reason").await?)
                            .with(
                                "keep_going_on_credits",
                                call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([
                                        state.clone(),
                                        text("keep_going_on_credits"),
                                        Val::None,
                                    ]),
                                )
                                .await?,
                            ),
                    )
                    .await?,
                )
                .await?;
                windows = part_2;
                let window_lines = part_3;
                world
                    .call(&details, "extend", Args::new([window_lines.clone()]))
                    .await?;
                if world
                    .is_true(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([state.clone(), text("purchased_usd"), Val::None]),
                        )
                        .await?,
                    )
                    .await?
                {
                    world
                        .call(
                            &details,
                            "append",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4.push_str("Top-up credits: $");
                                shown_4 += &shown(
                                    world,
                                    &world.get(&state, "purchased_usd").await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_4)
                            }]),
                        )
                        .await?;
                }
                if matches!(
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([state.clone(), text("paid_access"), Val::Bool(true)])
                    )
                    .await?,
                    Val::Bool(false)
                ) && !world.is_true(&window_lines).await?
                {
                    world
                        .call(
                            &details,
                            "append",
                            Args::new([world
                                .look_up("agent.account_usage_nous:_DEPLETED_LINE")
                                .await?]),
                        )
                        .await?;
                }
                return Ok(Flow::Return(
                    call(
                        world,
                        "agent.account_usage_nous:_nous_snapshot",
                        Args::new([
                            windows.clone(),
                            details.clone(),
                            list(vec![text("(dev fixture — HERMES_DEV_CREDITS_FIXTURE)")]),
                        ])
                        .with("source", text("dev-fixture"))
                        .with("usage_window", Val::Bool(true)),
                    )
                    .await?,
                ));
            }
            let uf = call(
                world,
                "builtins:getattr",
                Args::new([state.clone(), text("used_fraction"), Val::None]),
            )
            .await?;
            let sub_usd = call(
                world,
                "builtins:getattr",
                Args::new([state.clone(), text("subscription_usd"), Val::None]),
            )
            .await?;
            let cap_usd = call(
                world,
                "builtins:getattr",
                Args::new([state.clone(), text("subscription_limit_usd"), Val::None]),
            )
            .await?;
            if world
                .is_instance(
                    &uf,
                    &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                )
                .await?
                && world
                    .is_true(&call(world, "math:isfinite", Args::new([uf.clone()])).await?)
                    .await?
            {
                world
                    .call(
                        &windows,
                        "append",
                        Args::new([world
                            .call(
                                &accountusagewindow,
                                "__call__",
                                Args::default()
                                    .with("label", text("Subscription"))
                                    .with(
                                        "used_percent",
                                        call(
                                            world,
                                            "builtins:max",
                                            Args::new([
                                                Val::Float(0.0),
                                                call(
                                                    world,
                                                    "builtins:min",
                                                    Args::new([
                                                        Val::Float(100.0),
                                                        op(world, Op::Mul, &uf, &Val::Float(100.0))
                                                            .await?,
                                                    ]),
                                                )
                                                .await?,
                                            ]),
                                        )
                                        .await?,
                                    )
                                    .with(
                                        "detail",
                                        if world.is_true(&sub_usd).await?
                                            && world.is_true(&cap_usd).await?
                                        {
                                            {
                                                let mut shown_5 = String::new();
                                                shown_5.push_str("$");
                                                shown_5 += &shown(world, &sub_usd, ' ', "").await?;
                                                shown_5.push_str(" of $");
                                                shown_5 += &shown(world, &cap_usd, ' ', "").await?;
                                                shown_5.push_str(" left");
                                                Val::from(shown_5)
                                            }
                                        } else {
                                            Val::None
                                        },
                                    ),
                            )
                            .await?]),
                    )
                    .await?;
            }
            let mut each_6 = Each::of(
                world,
                &Val::tuple([
                    Val::tuple([sub_usd.clone(), text("Subscription credits")]),
                    Val::tuple([
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([state.clone(), text("purchased_usd"), Val::None]),
                        )
                        .await?,
                        text("Top-up credits"),
                    ]),
                    Val::tuple([
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([state.clone(), text("remaining_usd"), Val::None]),
                        )
                        .await?,
                        text("Total usable"),
                    ]),
                ]),
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9] = unpack(world, &thing_7).await?;
                let value = part_8;
                let label = part_9;
                if world.is_true(&value).await? {
                    world
                        .call(
                            &details,
                            "append",
                            Args::new([{
                                let mut shown_10 = String::new();
                                shown_10 += &shown(world, &label, ' ', "").await?;
                                shown_10.push_str(": $");
                                shown_10 += &shown(world, &value, ' ', "").await?;
                                Val::from(shown_10)
                            }]),
                        )
                        .await?;
                }
            }
            if matches!(
                call(
                    world,
                    "builtins:getattr",
                    Args::new([state.clone(), text("paid_access"), Val::Bool(true)])
                )
                .await?,
                Val::Bool(false)
            ) {
                world
                    .call(
                        &details,
                        "append",
                        Args::new([world
                            .look_up("agent.account_usage_nous:_DEPLETED_LINE")
                            .await?]),
                    )
                    .await?;
            }
            return Ok(Flow::Return(
                call(
                    world,
                    "agent.account_usage_nous:_nous_snapshot",
                    Args::new([
                        windows.clone(),
                        details.clone(),
                        list(vec![text("(dev fixture — HERMES_DEV_CREDITS_FIXTURE)")]),
                    ])
                    .with("source", text("dev-fixture")),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_11) = &done_1 {
            let error_11 = error_11.clone();
            if takes(
                world,
                &error_11,
                &Val::tuple([
                    world.name("builtins:AttributeError")?,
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

/// `agent.account_usage_nous:build_credits_view`
fn build_credits_view(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let markdown = locals.take("markdown");
        let timeout = locals.take("timeout");
        let render_account_usage_lines = world
            .look_up("agent.account_usage:render_account_usage_lines")
            .await?;
        let not_logged_in = call(
            world,
            "agent.account_usage_nous:CreditsView",
            Args::default().with("logged_in", Val::Bool(false)),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "agent.account_usage_nous:_nous_logged_in",
                    Args::default(),
                )
                .await?,
            )
            .await?)
        {
            return Ok(not_logged_in.clone());
        }
        let mut account = Val::None;
        let mut done_1 = block(async {
            account = call(
                world,
                "agent.account_usage_nous:_fetch_portal_account",
                Args::new([timeout.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.account_usage_nous:logger").await?,
                            "debug",
                            Args::new([text(
                                "credits ▸ /billing topup portal fetch failed (fail-open)",
                            )])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    let classify_billing_lookup_failure = world
                        .look_up("hermes_cli.nous_billing:classify_billing_lookup_failure")
                        .await?;
                    return Ok(Flow::Return(
                        call(
                            world,
                            "agent.account_usage_nous:CreditsView",
                            Args::default().with("logged_in", Val::Bool(false)).with(
                                "failure",
                                world
                                    .call(
                                        &classify_billing_lookup_failure,
                                        "__call__",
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
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if account.is_none()
            || !(world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([account.clone(), text("logged_in"), Val::Bool(false)]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(not_logged_in.clone());
        }
        if equal(world, &world.get(&account, "source").await?, &text("error")).await? {
            return call(
                world,
                "agent.account_usage_nous:CreditsView",
                Args::default()
                    .with("logged_in", Val::Bool(false))
                    .with("failure", world.get(&account, "failure").await?),
            )
            .await;
        }
        let nous_portal_topup_url = world
            .look_up("hermes_cli.nous_account:nous_portal_topup_url")
            .await?;
        let balance_lines = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &world
                    .call(
                        &render_account_usage_lines,
                        "__call__",
                        Args::new([call(
                            world,
                            "agent.account_usage_nous:build_nous_credits_snapshot",
                            Args::new([account.clone()]),
                        )
                        .await?])
                        .with("markdown", markdown.clone()),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let line = thing_5;
                if !(!(world
                    .is_true(
                        &world
                            .call(
                                &world.call(&line, "lstrip", Args::default()).await?,
                                "startswith",
                                Args::new([Val::tuple([
                                    text("Top up:"),
                                    text("Top up via"),
                                    text("(or run"),
                                ])]),
                            )
                            .await?,
                    )
                    .await?))
                {
                    continue;
                }
                all_3.push(line.clone());
            }
            all_3
        });
        let who = list({
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(
                world,
                &Val::tuple([call(
                    world,
                    "builtins:getattr",
                    Args::new([account.clone(), text("email"), Val::None]),
                )
                .await?]),
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let v = thing_8;
                if !world.is_true(&v).await? {
                    continue;
                }
                all_6.push(call(world, "builtins:str", Args::new([v.clone()])).await?);
            }
            all_6
        });
        let org_name = call(
            world,
            "builtins:getattr",
            Args::new([account.clone(), text("org_name"), Val::None]),
        )
        .await?;
        if world.is_true(&org_name).await? {
            world
                .call(
                    &who,
                    "append",
                    Args::new([{
                        let mut shown_9 = String::new();
                        shown_9.push_str("org ");
                        shown_9 += &shown(world, &org_name, ' ', "").await?;
                        Val::from(shown_9)
                    }]),
                )
                .await?;
        }
        call(
            world,
            "agent.account_usage_nous:CreditsView",
            Args::default()
                .with("logged_in", Val::Bool(true))
                .with(
                    "balance_lines",
                    call(world, "builtins:tuple", Args::new([balance_lines.clone()])).await?,
                )
                .with(
                    "identity_line",
                    if world.is_true(&who).await? {
                        op(
                            world,
                            Op::Add,
                            &text("Topping up as "),
                            &world
                                .call(&text(" / "), "join", Args::new([who.clone()]))
                                .await?,
                        )
                        .await?
                    } else {
                        Val::None
                    },
                )
                .with(
                    "topup_url",
                    world
                        .call(
                            &nous_portal_topup_url,
                            "__call__",
                            Args::new([account.clone()]),
                        )
                        .await?,
                )
                .with(
                    "depleted",
                    Val::Bool(matches!(
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([account.clone(), text("paid_service_access"), Val::None])
                        )
                        .await?,
                        Val::Bool(false)
                    )),
                ),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.account_usage_nous:_fmt_usd", fmt_usd),
    code!("agent.account_usage_nous:_is_finite_num", is_finite_num),
    code!("agent.account_usage_nous:_nous_snapshot", nous_snapshot),
    code!("agent.account_usage_nous:_bp_window", bp_window),
    code!(
        "agent.account_usage_nous:_window_top_tier_line",
        window_top_tier_line
    ),
    code!(
        "agent.account_usage_nous:_usage_window_rows",
        usage_window_rows
    ),
    code!(
        "agent.account_usage_nous:build_nous_credits_snapshot",
        build_nous_credits_snapshot
    ),
    code!("agent.account_usage_nous:_nous_logged_in", nous_logged_in),
    code!(
        "agent.account_usage_nous:_fetch_portal_account",
        fetch_portal_account
    ),
    code!(
        "agent.account_usage_nous:_header_gauge_percent",
        header_gauge_percent
    ),
    code!(
        "agent.account_usage_nous:apply_header_gauge",
        apply_header_gauge
    ),
    code!(
        "agent.account_usage_nous:nous_credits_lines",
        nous_credits_lines
    ),
    code!(
        "agent.account_usage_nous:nous_credits_view",
        nous_credits_view
    ),
    code!(
        "agent.account_usage_nous:_nous_account_view",
        nous_account_view
    ),
    code!(
        "agent.account_usage_nous:nous_credits_usage_fields",
        nous_credits_usage_fields
    ),
    code!(
        "agent.account_usage_nous:nous_usage_lines",
        nous_usage_lines
    ),
    code!("agent.account_usage_nous:nous_usage_view", nous_usage_view),
    code!(
        "agent.account_usage_nous:_snapshot_from_credits_state",
        snapshot_from_credits_state
    ),
    code!(
        "agent.account_usage_nous:build_credits_view",
        build_credits_view
    ),
];
