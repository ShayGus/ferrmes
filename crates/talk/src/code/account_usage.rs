//! `agent.account_usage` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.account_usage:_utc_now`
fn utc_now(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world.look_up("agent.account_usage:datetime").await?,
                "now",
                Args::new([world.look_up("agent.account_usage:UTC").await?]),
            )
            .await
    })
}

/// `agent.account_usage:AccountUsageRateLimited.__init__`
fn account_usage_rate_limited_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let retry_after_s = locals.take("retry_after_s");
        let now = call(world, "agent.account_usage:_utc_now", Args::default()).await?;
        let mut done_1 = block(async {
            let seconds = call(world, "builtins:float", Args::new([retry_after_s.clone()])).await?;
            world
                .set(
                    &this,
                    "retry_after_s",
                    if world
                        .is_true(&call(world, "math:isfinite", Args::new([seconds.clone()])).await?)
                        .await?
                    {
                        call(
                            world,
                            "builtins:max",
                            Args::new([Val::Float(0.0), seconds.clone()]),
                        )
                        .await?
                    } else {
                        world
                            .look_up("agent.account_usage:DEFAULT_RATE_LIMIT_S")
                            .await?
                    },
                )
                .await?;
            world
                .set(
                    &this,
                    "reset_at",
                    op(
                        world,
                        Op::Add,
                        &now,
                        &call(
                            world,
                            "agent.account_usage:timedelta",
                            Args::default()
                                .with("seconds", world.get(&this, "retry_after_s").await?),
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OverflowError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    world
                        .set(
                            &this,
                            "retry_after_s",
                            world
                                .look_up("agent.account_usage:DEFAULT_RATE_LIMIT_S")
                                .await?,
                        )
                        .await?;
                    world
                        .set(
                            &this,
                            "reset_at",
                            op(
                                world,
                                Op::Add,
                                &now,
                                &call(
                                    world,
                                    "agent.account_usage:timedelta",
                                    Args::default()
                                        .with("seconds", world.get(&this, "retry_after_s").await?),
                                )
                                .await?,
                            )
                            .await?,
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
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("agent.account_usage:AccountUsageRateLimited"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("usage endpoint rate-limited; retry after ");
                    shown_3 +=
                        &shown(world, &world.get(&this, "retry_after_s").await?, ' ', "g").await?;
                    shown_3.push_str("s");
                    Val::from(shown_3)
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `agent.account_usage:_as_rate_limited`
fn as_rate_limited(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        if world
            .is_instance(
                &exc,
                &world
                    .look_up("agent.account_usage:AccountUsageRateLimited")
                    .await?,
            )
            .await?
        {
            return Ok(exc.clone());
        }
        if world
            .is_instance(
                &exc,
                &world
                    .get(
                        &world.look_up("agent.account_usage:httpx").await?,
                        "HTTPStatusError",
                    )
                    .await?,
            )
            .await?
            && (equal(
                world,
                &world.get(&exc, "response.status_code").await?,
                &Val::Int(429),
            )
            .await?)
        {
            let retry_after = call(
                world,
                "agent.account_usage:parse_retry_after_seconds",
                Args::new([world.get(&exc, "response.headers").await?]),
            )
            .await?;
            return call(
                world,
                "agent.account_usage:AccountUsageRateLimited",
                Args::new([if retry_after.is_none() {
                    world
                        .look_up("agent.account_usage:DEFAULT_RATE_LIMIT_S")
                        .await?
                } else {
                    retry_after.clone()
                }]),
            )
            .await;
        }
        Ok(Val::None)
    })
}

/// `agent.account_usage:AccountUsageSnapshot.available`
fn account_usage_snapshot_available(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let first_1 = call(
                world,
                "builtins:bool",
                Args::new([{
                    let first_2 = world.get(&this, "windows").await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        world.get(&this, "details").await?
                    }
                }]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    !(world
                        .is_true(&world.get(&this, "unavailable_reason").await?)
                        .await?),
                )
            } else {
                first_1
            }
        })
    })
}

/// `agent.account_usage:_snapshot`
fn snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let source = locals.take("source");
        let windows = locals.take("windows");
        let details = locals.take("details");
        let kw = locals.take("kw");
        call(
            world,
            "agent.account_usage:AccountUsageSnapshot",
            Args::default()
                .with("provider", provider.clone())
                .with("source", source.clone())
                .with(
                    "fetched_at",
                    call(world, "agent.account_usage:_utc_now", Args::default()).await?,
                )
                .with(
                    "windows",
                    call(world, "builtins:tuple", Args::new([windows.clone()])).await?,
                )
                .with(
                    "details",
                    call(world, "builtins:tuple", Args::new([details.clone()])).await?,
                )
                .all_named(&kw, world)
                .await?,
        )
        .await
    })
}

/// `agent.account_usage:_title_case_slug`
fn title_case_slug(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let cleaned = world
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
        Ok(if world.is_true(&cleaned).await? {
            world
                .call(
                    &world
                        .call(
                            &world
                                .call(&cleaned, "replace", Args::new([text("_"), text(" ")]))
                                .await?,
                            "replace",
                            Args::new([text("-"), text(" ")]),
                        )
                        .await?,
                    "title",
                    Args::default(),
                )
                .await?
        } else {
            Val::None
        })
    })
}

/// `agent.account_usage:_parse_dt`
fn parse_dt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if contains(world, &set(world, vec![Val::None, text("")]).await?, &value).await? {
            return Ok(Val::None);
        }
        if world
            .is_instance(
                &value,
                &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
            )
            .await?
        {
            return world
                .call(
                    &world.look_up("agent.account_usage:datetime").await?,
                    "fromtimestamp",
                    Args::new([call(world, "builtins:float", Args::new([value.clone()])).await?])
                        .with("tz", world.look_up("agent.account_usage:UTC").await?),
                )
                .await;
        }
        let mut text_ = Val::None;
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(&{
                    text_ = world.call(&value, "strip", Args::default()).await?;
                    text_.clone()
                })
                .await?)
        {
            return Ok(Val::None);
        }
        text_ = if world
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
        let mut done_1 = block(async {
            let dt = world
                .call(
                    &world.look_up("agent.account_usage:datetime").await?,
                    "fromisoformat",
                    Args::new([text_.clone()]),
                )
                .await?;
            return Ok(Flow::Return(
                if world.is_true(&world.get(&dt, "tzinfo").await?).await? {
                    dt.clone()
                } else {
                    world
                        .call(
                            &dt,
                            "replace",
                            Args::default()
                                .with("tzinfo", world.look_up("agent.account_usage:UTC").await?),
                        )
                        .await?
                },
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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

/// `agent.account_usage:_format_reset`
fn format_reset(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dt = locals.take("dt");
        if !world.is_true(&dt).await? {
            return Ok(text("unknown"));
        }
        let stamp = call(
            world,
            "agent.account_usage:safe_strftime",
            Args::new([
                world.call(&dt, "astimezone", Args::default()).await?,
                text("%Y-%m-%d %H:%M %Z"),
            ]),
        )
        .await?;
        let total_seconds = call(
            world,
            "builtins:int",
            Args::new([world
                .call(
                    &op(
                        world,
                        Op::Sub,
                        &dt,
                        &call(world, "agent.account_usage:_utc_now", Args::default()).await?,
                    )
                    .await?,
                    "total_seconds",
                    Args::default(),
                )
                .await?]),
        )
        .await?;
        if ordered(
            world,
            &total_seconds,
            &Val::Int(0),
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("now (");
                shown_1 += &shown(world, &stamp, ' ', "").await?;
                shown_1.push_str(")");
                Val::from(shown_1)
            });
        }
        let [part_2, part_3] = unpack(
            world,
            &call(
                world,
                "builtins:divmod",
                Args::new([total_seconds.clone(), Val::Int(3600)]),
            )
            .await?,
        )
        .await?;
        let mut hours = part_2;
        let rem = part_3;
        let minutes = op(world, Op::Floor, &rem, &Val::Int(60)).await?;
        if ordered(world, &hours, &Val::Int(24), std::cmp::Ordering::is_ge).await? {
            let [part_4, part_5] = unpack(
                world,
                &call(
                    world,
                    "builtins:divmod",
                    Args::new([hours.clone(), Val::Int(24)]),
                )
                .await?,
            )
            .await?;
            let days = part_4;
            hours = part_5;
            return Ok({
                let mut shown_6 = String::new();
                shown_6.push_str("in ");
                shown_6 += &shown(world, &days, ' ', "").await?;
                shown_6.push_str("d ");
                shown_6 += &shown(world, &hours, ' ', "").await?;
                shown_6.push_str("h (");
                shown_6 += &shown(world, &stamp, ' ', "").await?;
                shown_6.push_str(")");
                Val::from(shown_6)
            });
        }
        Ok(if world.is_true(&hours).await? {
            {
                let mut shown_7 = String::new();
                shown_7.push_str("in ");
                shown_7 += &shown(world, &hours, ' ', "").await?;
                shown_7.push_str("h ");
                shown_7 += &shown(world, &minutes, ' ', "").await?;
                shown_7.push_str("m (");
                shown_7 += &shown(world, &stamp, ' ', "").await?;
                shown_7.push_str(")");
                Val::from(shown_7)
            }
        } else {
            {
                let mut shown_8 = String::new();
                shown_8.push_str("in ");
                shown_8 += &shown(world, &minutes, ' ', "").await?;
                shown_8.push_str("m (");
                shown_8 += &shown(world, &stamp, ' ', "").await?;
                shown_8.push_str(")");
                Val::from(shown_8)
            }
        })
    })
}

/// `agent.account_usage:_reset_phrase`
fn reset_phrase(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dt = locals.take("dt");
        if !world.is_true(&dt).await? {
            return Ok(text("resets soon"));
        }
        let mut done_1 = block(async {
            let format_resets_in = world
                .look_up("hermes_cli.model_picker_usage:format_resets_in")
                .await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &format_resets_in,
                        "__call__",
                        Args::new([call(
                            world,
                            "builtins:int",
                            Args::new([op(
                                world,
                                Op::Mul,
                                &world.call(&dt, "timestamp", Args::default()).await?,
                                &Val::Int(1000),
                            )
                            .await?]),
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
                            &world.look_up("agent.account_usage:logger").await?,
                            "debug",
                            Args::new([text("Reset phrase formatting failed")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return({
                        let mut shown_3 = String::new();
                        shown_3.push_str("resets ");
                        shown_3 += &shown(
                            world,
                            &call(
                                world,
                                "agent.account_usage:_format_reset",
                                Args::new([dt.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_3)
                    }));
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

/// `agent.account_usage:_policy_percent`
fn policy_percent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let default = locals.take("default");
        if (!contains(
            world,
            &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
            &call(world, "builtins:type", Args::new([value.clone()])).await?,
        )
        .await?)
            || !('compare: {
                let side_3 = Val::Int(0);
                let side_1 = value.clone();
                if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_2 = Val::Int(100);
                if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            })
            || !(world
                .is_true(&call(world, "math:isfinite", Args::new([value.clone()])).await?)
                .await?)
        {
            return Ok(default.clone());
        }
        call(world, "builtins:float", Args::new([value.clone()])).await
    })
}

/// `agent.account_usage:normalize_account_usage_policy`
fn normalize_account_usage_policy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.shared("raw");
        raw.set(
            if world
                .is_instance(
                    &raw.get(),
                    &world.look_up("agent.account_usage:Mapping").await?,
                )
                .await?
            {
                raw.get()
            } else {
                NewDict::default().done()
            },
        );
        let pick = world.closure(
            "agent.account_usage:normalize_account_usage_policy.<locals>.pick",
            &[],
            normalize_account_usage_policy_pick,
            vec![
                Param {
                    name: "key",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "allowed",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "default",
                    kind: "",
                    default: None,
                },
            ],
            &[("raw", &raw)],
        );
        let display = world
            .call(
                &pick,
                "__call__",
                Args::new([
                    text("display_mode"),
                    world
                        .look_up("agent.account_usage:_POLICY_DISPLAY_MODES")
                        .await?,
                    text("low_only"),
                ]),
            )
            .await?;
        let persistent = Val::Bool(equal(world, &display, &text("persistent")).await?);
        let precision = world
            .call(&raw.get(), "get", Args::new([text("precision")]))
            .await?;
        let mut warn = call(
            world,
            "agent.account_usage:_policy_percent",
            Args::new([
                world
                    .call(&raw.get(), "get", Args::new([text("warn_used_percent")]))
                    .await?,
                Val::Float(80.0),
            ]),
        )
        .await?;
        let mut danger = call(
            world,
            "agent.account_usage:_policy_percent",
            Args::new([
                world
                    .call(&raw.get(), "get", Args::new([text("danger_used_percent")]))
                    .await?,
                Val::Float(95.0),
            ]),
        )
        .await?;
        if ordered(world, &danger, &warn, std::cmp::Ordering::is_lt).await? {
            let [part_1, part_2] =
                unpack(world, &Val::tuple([Val::Float(80.0), Val::Float(95.0)])).await?;
            warn = part_1;
            danger = part_2;
        }
        let mut label = world
            .call(&raw.get(), "get", Args::new([text("summary_label")]))
            .await?;
        label = if world
            .is_instance(&label, &world.name("builtins:str")?)
            .await?
            && world
                .is_true(&world.call(&label, "strip", Args::default()).await?)
                .await?
        {
            item(
                world,
                &world.call(&label, "strip", Args::default()).await?,
                &slice(world, Val::None, Val::Int(120), Val::None).await?,
            )
            .await?
        } else {
            Val::None
        };
        Ok({
            let new_3 = NewDict::default();
            new_3.put(
                text("fetch_mode"),
                world
                    .call(
                        &pick,
                        "__call__",
                        Args::new([
                            text("fetch_mode"),
                            world
                                .look_up("agent.account_usage:_POLICY_FETCH_MODES")
                                .await?,
                            text("background"),
                        ]),
                    )
                    .await?,
            );
            new_3.put(text("display_mode"), display.clone());
            new_3.put(
                text("precision"),
                if (is_same(
                    &call(world, "builtins:type", Args::new([precision.clone()])).await?,
                    &world.name("builtins:int")?,
                )) && (contains(world, &Val::tuple([Val::Int(0), Val::Int(1)]), &precision)
                    .await?)
                {
                    precision.clone()
                } else {
                    if world.is_true(&persistent).await? {
                        Val::Int(1)
                    } else {
                        Val::Int(0)
                    }
                },
            );
            new_3.put(text("warn_used_percent"), warn.clone());
            new_3.put(text("danger_used_percent"), danger.clone());
            new_3.put(
                text("show_in_status"),
                Val::Bool(matches!(
                    world
                        .call(&raw.get(), "get", Args::new([text("show_in_status")]))
                        .await?,
                    Val::Bool(true)
                )),
            );
            new_3.put(
                text("show_unavailable"),
                if is_same(
                    &call(
                        world,
                        "builtins:type",
                        Args::new([world
                            .call(&raw.get(), "get", Args::new([text("show_unavailable")]))
                            .await?]),
                    )
                    .await?,
                    &world.name("builtins:bool")?,
                ) {
                    world
                        .call(&raw.get(), "get", Args::new([text("show_unavailable")]))
                        .await?
                } else {
                    persistent.clone()
                },
            );
            new_3.put(text("summary_label"), label.clone());
            new_3.done()
        })
    })
}

/// `agent.account_usage:normalize_account_usage_policy.<locals>.pick`
fn normalize_account_usage_policy_pick(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let allowed = locals.take("allowed");
        let default = locals.take("default");
        let raw = locals.shared("raw");
        let value = world
            .call(&raw.get(), "get", Args::new([key.clone()]))
            .await?;
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
                && (contains(world, &allowed, &value).await?)
            {
                value.clone()
            } else {
                default.clone()
            },
        )
    })
}

/// `agent.account_usage:declared_account_usage_policy`
fn declared_account_usage_policy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let slug = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = provider.clone();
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
        if !world.is_true(&slug).await? {
            return Ok(Val::None);
        }
        let mut done_2 = block(async {
            let get_provider_profile = world.look_up("providers:get_provider_profile").await?;
            let profile = world
                .call(&get_provider_profile, "__call__", Args::new([slug.clone()]))
                .await?;
            let hook = if !profile.is_none() {
                call(
                    world,
                    "builtins:getattr",
                    Args::new([profile.clone(), text("account_usage_policy"), Val::None]),
                )
                .await?
            } else {
                Val::None
            };
            let raw = if world
                .is_true(&call(world, "builtins:callable", Args::new([hook.clone()])).await?)
                .await?
            {
                world.call(&hook, "__call__", Args::default()).await?
            } else {
                Val::None
            };
            return Ok(Flow::Return(
                if world
                    .is_instance(&raw, &world.look_up("agent.account_usage:Mapping").await?)
                    .await?
                {
                    call(
                        world,
                        "agent.account_usage:normalize_account_usage_policy",
                        Args::new([raw.clone()]),
                    )
                    .await?
                } else {
                    Val::None
                },
            ));
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_2 = block(async {
                    world
                        .call(
                            &world.look_up("agent.account_usage:logger").await?,
                            "debug",
                            Args::new([text("account_usage_policy failed for %r"), slug.clone()])
                                .with("exc_info", error_3.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.account_usage:account_usage_policy`
fn account_usage_policy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        Ok({
            let first_1 = call(
                world,
                "agent.account_usage:declared_account_usage_policy",
                Args::new([provider.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "agent.account_usage:normalize_account_usage_policy",
                    Args::new([Val::None]),
                )
                .await?
            }
        })
    })
}

/// `agent.account_usage:render_account_usage_lines`
fn render_account_usage_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let snapshot = locals.take("snapshot");
        let markdown = locals.take("markdown");
        if !world.is_true(&snapshot).await? {
            return Ok(list(vec![]));
        }
        let policy = call(
            world,
            "agent.account_usage:declared_account_usage_policy",
            Args::new([world.get(&snapshot, "provider").await?]),
        )
        .await?;
        if world.is_true(&policy).await?
            && (equal(
                world,
                &item(world, &policy, &text("display_mode")).await?,
                &text("persistent"),
            )
            .await?)
        {
            return call(
                world,
                "agent.account_usage:_render_persistent_usage_lines",
                Args::new([snapshot.clone(), policy.clone()]),
            )
            .await;
        }
        if world
            .is_true(&world.get(&snapshot, "usage_window").await?)
            .await?
        {
            return call(
                world,
                "agent.account_usage:_render_usage_window_lines",
                Args::new([snapshot.clone()]),
            )
            .await;
        }
        let bold = if world.is_true(&markdown).await? {
            text("**")
        } else {
            text("")
        };
        let plan = if world.is_true(&world.get(&snapshot, "plan").await?).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str(" (");
                shown_1 += &shown(world, &world.get(&snapshot, "plan").await?, ' ', "").await?;
                shown_1.push_str(")");
                Val::from(shown_1)
            }
        } else {
            text("")
        };
        let lines = list(vec![
            {
                let mut shown_2 = String::new();
                shown_2.push_str("📈 ");
                shown_2 += &shown(world, &bold, ' ', "").await?;
                shown_2 += &shown(world, &world.get(&snapshot, "title").await?, ' ', "").await?;
                shown_2 += &shown(world, &bold, ' ', "").await?;
                Val::from(shown_2)
            },
            {
                let mut shown_3 = String::new();
                shown_3.push_str("Provider: ");
                shown_3 += &shown(world, &world.get(&snapshot, "provider").await?, ' ', "").await?;
                shown_3 += &shown(world, &plan, ' ', "").await?;
                Val::from(shown_3)
            },
        ]);
        let mut base = Val::None;
        let mut used = Val::None;
        let mut each_4 = Each::of(world, &world.get(&snapshot, "windows").await?).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let window = thing_5;
            if world.get(&window, "used_percent").await?.is_none() {
                base = {
                    let mut shown_6 = String::new();
                    shown_6 += &shown(world, &world.get(&window, "label").await?, ' ', "").await?;
                    shown_6.push_str(": unavailable");
                    Val::from(shown_6)
                };
            } else {
                used = call(
                    world,
                    "builtins:float",
                    Args::new([world.get(&window, "used_percent").await?]),
                )
                .await?;
                base = {
                    let mut shown_7 = String::new();
                    shown_7 += &shown(world, &world.get(&window, "label").await?, ' ', "").await?;
                    shown_7.push_str(": ");
                    shown_7 += &shown(
                        world,
                        &call(
                            world,
                            "builtins:max",
                            Args::new([
                                Val::Int(0),
                                call(
                                    world,
                                    "builtins:round",
                                    Args::new([op(world, Op::Sub, &Val::Int(100), &used).await?]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_7.push_str("% remaining (");
                    shown_7 += &shown(
                        world,
                        &call(
                            world,
                            "builtins:max",
                            Args::new([
                                Val::Int(0),
                                call(world, "builtins:round", Args::new([used.clone()])).await?,
                            ]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_7.push_str("% used)");
                    Val::from(shown_7)
                };
            }
            if world
                .is_true(&world.get(&window, "reset_at").await?)
                .await?
            {
                base = change(world, Op::Add, &base, &{
                    let mut shown_8 = String::new();
                    shown_8.push_str(" • resets ");
                    shown_8 += &shown(
                        world,
                        &call(
                            world,
                            "agent.account_usage:_format_reset",
                            Args::new([world.get(&window, "reset_at").await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_8)
                })
                .await?;
            } else if world.is_true(&world.get(&window, "detail").await?).await? {
                base = change(world, Op::Add, &base, &{
                    let mut shown_9 = String::new();
                    shown_9.push_str(" • ");
                    shown_9 += &shown(world, &world.get(&window, "detail").await?, ' ', "").await?;
                    Val::from(shown_9)
                })
                .await?;
            }
            world
                .call(&lines, "append", Args::new([base.clone()]))
                .await?;
        }
        world
            .call(
                &lines,
                "extend",
                Args::new([world.get(&snapshot, "details").await?]),
            )
            .await?;
        if world
            .is_true(&world.get(&snapshot, "unavailable_reason").await?)
            .await?
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_10 = String::new();
                        shown_10.push_str("Unavailable: ");
                        shown_10 += &shown(
                            world,
                            &world.get(&snapshot, "unavailable_reason").await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_10)
                    }]),
                )
                .await?;
        }
        Ok(lines.clone())
    })
}

/// `agent.account_usage:_persistent_number`
fn persistent_number(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let precision = locals.take("precision");
        Ok(if world.is_true(&precision).await? {
            {
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &value,
                    ' ',
                    &{
                        let mut shown_2 = String::new();
                        shown_2.push_str(".");
                        shown_2 += &shown(world, &precision, ' ', "").await?;
                        shown_2.push_str("f");
                        Val::from(shown_2)
                    }
                    .to_text(),
                )
                .await?;
                Val::from(shown_1)
            }
        } else {
            call(
                world,
                "builtins:str",
                Args::new([call(world, "builtins:round", Args::new([value.clone()])).await?]),
            )
            .await?
        })
    })
}

/// `agent.account_usage:_render_persistent_usage_lines`
fn render_persistent_usage_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let snapshot = locals.take("snapshot");
        let policy = locals.take("policy");
        let t = world.look_up("agent.i18n:t").await?;
        let window = if world
            .is_true(&world.get(&snapshot, "available").await?)
            .await?
            && world
                .is_true(&world.get(&snapshot, "windows").await?)
                .await?
        {
            item(world, &world.get(&snapshot, "windows").await?, &Val::Int(0)).await?
        } else {
            Val::None
        };
        let mut used = if world.is_true(&window).await? {
            world.get(&window, "used_percent").await?
        } else {
            Val::None
        };
        if window.is_none()
            || !(world
                .is_instance(
                    &used,
                    &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                )
                .await?)
            || !(world
                .is_true(&call(world, "math:isfinite", Args::new([used.clone()])).await?)
                .await?)
            || (world
                .is_true(&world.get(&window, "reset_at").await?)
                .await?
                && (ordered(
                    world,
                    &world.get(&window, "reset_at").await?,
                    &call(world, "agent.account_usage:_utc_now", Args::default()).await?,
                    std::cmp::Ordering::is_le,
                )
                .await?))
        {
            return Ok(
                if world
                    .is_true(&item(world, &policy, &text("show_unavailable")).await?)
                    .await?
                {
                    list(vec![
                        world
                            .call(
                                &t,
                                "__call__",
                                Args::new([text("account_usage.persistent.unavailable")]),
                            )
                            .await?,
                    ])
                } else {
                    list(vec![])
                },
            );
        }
        used = call(
            world,
            "builtins:min",
            Args::new([
                Val::Float(100.0),
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Float(0.0),
                        call(world, "builtins:float", Args::new([used.clone()])).await?,
                    ]),
                )
                .await?,
            ]),
        )
        .await?;
        let precision = item(world, &policy, &text("precision")).await?;
        let label = {
            let first_2 = item(world, &policy, &text("summary_label")).await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = world.get(&snapshot, "title").await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world.get(&snapshot, "provider").await?
                    }
                }
            }
        };
        let filled = call(
            world,
            "builtins:round",
            Args::new([op(world, Op::Div, &used, &Val::Int(5)).await?]),
        )
        .await?;
        let lines = list(vec![
            world
                .call(
                    &t,
                    "__call__",
                    Args::new([text("account_usage.persistent.summary")])
                        .with("label", label.clone())
                        .with(
                            "used",
                            call(
                                world,
                                "agent.account_usage:_persistent_number",
                                Args::new([used.clone(), precision.clone()]),
                            )
                            .await?,
                        )
                        .with(
                            "remaining",
                            call(
                                world,
                                "agent.account_usage:_persistent_number",
                                Args::new([
                                    op(world, Op::Sub, &Val::Int(100), &used).await?,
                                    precision.clone(),
                                ]),
                            )
                            .await?,
                        ),
                )
                .await?,
            {
                let mut shown_3 = String::new();
                shown_3.push_str("[");
                shown_3 += &shown(
                    world,
                    &op(world, Op::Mul, &text("#"), &filled).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_3 += &shown(
                    world,
                    &op(
                        world,
                        Op::Mul,
                        &text("-"),
                        &op(world, Op::Sub, &Val::Int(20), &filled).await?,
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_3.push_str("]");
                Val::from(shown_3)
            },
        ]);
        if world
            .is_true(&world.get(&window, "reset_at").await?)
            .await?
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([world
                        .call(
                            &t,
                            "__call__",
                            Args::new([text("account_usage.persistent.reset")]).with(
                                "time",
                                call(
                                    world,
                                    "agent.account_usage:_format_reset",
                                    Args::new([world.get(&window, "reset_at").await?]),
                                )
                                .await?,
                            ),
                        )
                        .await?]),
                )
                .await?;
        }
        let shares = if world.is_true(&used).await? {
            call(
                world,
                "agent.account_usage:valid_model_shares",
                Args::new([snapshot.clone()]),
            )
            .await?
        } else {
            list(vec![])
        };
        if world.is_true(&shares).await? {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([world
                        .call(
                            &t,
                            "__call__",
                            Args::new([text("account_usage.persistent.shares")]),
                        )
                        .await?]),
                )
                .await?;
            world
                .call(
                    &lines,
                    "extend",
                    Args::new([list({
                        let mut all_4 = Vec::new();
                        let mut each_5 = Each::of(world, &shares).await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let [part_7, part_8] = unpack(world, &thing_6).await?;
                            let model = part_7;
                            let share = part_8;
                            all_4.push({
                                let mut shown_9 = String::new();
                                shown_9.push_str("  ");
                                shown_9 += &shown(world, &model, ' ', "").await?;
                                shown_9.push_str(": ");
                                shown_9 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "agent.account_usage:_persistent_number",
                                        Args::new([share.clone(), precision.clone()]),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_9.push_str("%");
                                Val::from(shown_9)
                            });
                        }
                        all_4
                    })]),
                )
                .await?;
        }
        Ok(lines.clone())
    })
}

/// `agent.account_usage:valid_model_shares`
fn valid_model_shares(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let snapshot = locals.take("snapshot");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &{
                let first_4 = call(
                    world,
                    "builtins:getattr",
                    Args::new([snapshot.clone(), text("model_shares"), Val::None]),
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
                let [part_5, part_6] = unpack(world, &thing_3).await?;
                let model = part_5;
                let share = part_6;
                if !((contains(
                    world,
                    &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                    &call(world, "builtins:type", Args::new([share.clone()])).await?,
                )
                .await?)
                    && ('compare: {
                        let side_9 = Val::Int(0);
                        let side_7 = share.clone();
                        if !(ordered(world, &side_9, &side_7, std::cmp::Ordering::is_lt).await?) {
                            break 'compare false;
                        }
                        let side_8 = Val::Int(100);
                        if !(ordered(world, &side_7, &side_8, std::cmp::Ordering::is_le).await?) {
                            break 'compare false;
                        }
                        true
                    })
                    && world
                        .is_true(&call(world, "math:isfinite", Args::new([share.clone()])).await?)
                        .await?)
                {
                    continue;
                }
                all_1.push(Val::tuple([
                    call(world, "builtins:str", Args::new([model.clone()])).await?,
                    call(world, "builtins:float", Args::new([share.clone()])).await?,
                ]));
            }
            all_1
        }))
    })
}

/// `agent.account_usage:account_limit_lines`
fn account_limit_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let base_url = locals.take("base_url");
        let api_key = locals.take("api_key");
        let markdown = locals.take("markdown");
        if !world.is_true(&provider).await? {
            return Ok(list(vec![]));
        }
        call(
            world,
            "agent.account_usage:render_account_usage_lines",
            Args::new([call(
                world,
                "agent.account_usage:fetch_account_usage",
                Args::new([provider.clone()])
                    .with("base_url", base_url.clone())
                    .with("api_key", api_key.clone()),
            )
            .await?])
            .with("markdown", markdown.clone()),
        )
        .await
    })
}

/// `agent.account_usage:_render_usage_window_lines`
fn render_usage_window_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let snapshot = locals.take("snapshot");
        let mut lines = Val::None;
        if world.is_true(&world.get(&snapshot, "plan").await?).await? {
            lines = list(vec![world.get(&snapshot, "plan").await?]);
        } else {
            lines = list(vec![world.get(&snapshot, "title").await?, {
                let mut shown_1 = String::new();
                shown_1.push_str("Provider: ");
                shown_1 += &shown(world, &world.get(&snapshot, "provider").await?, ' ', "").await?;
                Val::from(shown_1)
            }]);
        }
        let label_w = call(
            world,
            "builtins:max",
            Args::new([list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(world, &world.get(&snapshot, "windows").await?).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let window_2 = thing_4;
                    all_2.push(
                        call(
                            world,
                            "builtins:len",
                            Args::new([world.get(&window_2, "label").await?]),
                        )
                        .await?,
                    );
                }
                all_2
            })])
            .with("default", Val::Int(0)),
        )
        .await?;
        let mut base = Val::None;
        let mut used = Val::None;
        let mut format_percent_used = Val::None;
        let mut render_bar = Val::None;
        let mut bar = Val::None;
        let mut pct = Val::None;
        let mut each_5 = Each::of(world, &world.get(&snapshot, "windows").await?).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let window = thing_6;
            let label = if world.is_true(&label_w).await? {
                {
                    let mut shown_7 = String::new();
                    shown_7 += &shown(
                        world,
                        &world.get(&window, "label").await?,
                        ' ',
                        &{
                            let mut shown_8 = String::new();
                            shown_8.push_str("<");
                            shown_8 += &shown(world, &label_w, ' ', "").await?;
                            Val::from(shown_8)
                        }
                        .to_text(),
                    )
                    .await?;
                    Val::from(shown_7)
                }
            } else {
                world.get(&window, "label").await?
            };
            if world.get(&window, "used_percent").await?.is_none() {
                base = {
                    let mut shown_9 = String::new();
                    shown_9 += &shown(world, &label, ' ', "").await?;
                    shown_9.push_str("  unavailable");
                    Val::from(shown_9)
                };
            } else {
                used = op(
                    world,
                    Op::Div,
                    &call(
                        world,
                        "builtins:max",
                        Args::new([
                            Val::Float(0.0),
                            call(
                                world,
                                "builtins:min",
                                Args::new([
                                    Val::Float(100.0),
                                    call(
                                        world,
                                        "builtins:float",
                                        Args::new([world.get(&window, "used_percent").await?]),
                                    )
                                    .await?,
                                ]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                    &Val::Float(100.0),
                )
                .await?;
                let mut done_10 = block(async {
                    format_percent_used = world
                        .look_up("hermes_cli.model_picker_usage:format_percent_used")
                        .await?;
                    render_bar = world
                        .look_up("hermes_cli.model_picker_usage:render_bar")
                        .await?;
                    let [part_11, part_12] = unpack(
                        world,
                        &Val::tuple([
                            world
                                .call(&render_bar, "__call__", Args::new([used.clone()]))
                                .await?,
                            world
                                .call(&format_percent_used, "__call__", Args::new([used.clone()]))
                                .await?,
                        ]),
                    )
                    .await?;
                    bar = part_11;
                    pct = part_12;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_13) = &done_10 {
                    let error_13 = error_13.clone();
                    if takes(world, &error_13, &world.name("builtins:Exception")?).await? {
                        done_10 = block(async {
                            world
                                .call(
                                    &world.look_up("agent.account_usage:logger").await?,
                                    "debug",
                                    Args::new([text("Usage bar rendering failed")])
                                        .with("exc_info", error_13.clone()),
                                )
                                .await?;
                            let [part_15, part_16] = unpack(
                                world,
                                &Val::tuple([text(""), {
                                    let mut shown_14 = String::new();
                                    shown_14 += &shown(
                                        world,
                                        &call(
                                            world,
                                            "builtins:int",
                                            Args::new([
                                                op(world, Op::Mul, &used, &Val::Int(100)).await?
                                            ]),
                                        )
                                        .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_14.push_str("%");
                                    Val::from(shown_14)
                                }]),
                            )
                            .await?;
                            bar = part_15;
                            pct = part_16;
                            Ok(Flow::Next)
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
                base = if world.is_true(&bar).await? {
                    {
                        let mut shown_17 = String::new();
                        shown_17 += &shown(world, &label, ' ', "").await?;
                        shown_17.push_str("  ");
                        shown_17 += &shown(world, &bar, ' ', "").await?;
                        shown_17.push_str("  ");
                        shown_17 += &shown(world, &pct, ' ', "").await?;
                        shown_17.push_str(" used");
                        Val::from(shown_17)
                    }
                } else {
                    {
                        let mut shown_18 = String::new();
                        shown_18 += &shown(world, &label, ' ', "").await?;
                        shown_18.push_str("  ");
                        shown_18 += &shown(world, &pct, ' ', "").await?;
                        shown_18.push_str(" used");
                        Val::from(shown_18)
                    }
                };
            }
            if world
                .is_true(&world.get(&window, "reset_at").await?)
                .await?
            {
                base = change(world, Op::Add, &base, &{
                    let mut shown_19 = String::new();
                    shown_19.push_str("  ·  ");
                    shown_19 += &shown(
                        world,
                        &call(
                            world,
                            "agent.account_usage:_reset_phrase",
                            Args::new([world.get(&window, "reset_at").await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_19)
                })
                .await?;
            } else if world.is_true(&world.get(&window, "detail").await?).await? {
                base = change(world, Op::Add, &base, &{
                    let mut shown_20 = String::new();
                    shown_20.push_str("  ·  ");
                    shown_20 +=
                        &shown(world, &world.get(&window, "detail").await?, ' ', "").await?;
                    Val::from(shown_20)
                })
                .await?;
            }
            world
                .call(&lines, "append", Args::new([base.clone()]))
                .await?;
        }
        world
            .call(
                &lines,
                "extend",
                Args::new([world.get(&snapshot, "details").await?]),
            )
            .await?;
        if world
            .is_true(&world.get(&snapshot, "unavailable_reason").await?)
            .await?
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_21 = String::new();
                        shown_21.push_str("Unavailable: ");
                        shown_21 += &shown(
                            world,
                            &world.get(&snapshot, "unavailable_reason").await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_21)
                    }]),
                )
                .await?;
        }
        Ok(lines.clone())
    })
}

/// `agent.account_usage:_is_num`
fn is_num(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let v = locals.take("v");
        Ok(Val::Bool(
            world
                .is_instance(
                    &v,
                    &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                )
                .await?,
        ))
    })
}

/// `agent.account_usage:_codex_backend_urls`
fn codex_backend_urls(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let mut normalized = {
            let first_1 = world
                .call(
                    &world
                        .call(
                            &{
                                let first_2 = base_url.clone();
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    text("")
                                }
                            },
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "rstrip",
                    Args::new([text("/")]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("https://chatgpt.com/backend-api/codex")
            }
        };
        normalized = world
            .call(&normalized, "removesuffix", Args::new([text("/codex")]))
            .await?;
        let prefix = op(
            world,
            Op::Add,
            &normalized,
            &if contains(world, &normalized, &text("/backend-api")).await? {
                text("/wham")
            } else {
                text("/api/codex")
            },
        )
        .await?;
        Ok(Val::tuple([
            op(world, Op::Add, &prefix, &text("/usage")).await?,
            op(world, Op::Add, &prefix, &text("/rate-limit-reset-credits")).await?,
            op(
                world,
                Op::Add,
                &prefix,
                &text("/rate-limit-reset-credits/consume"),
            )
            .await?,
        ]))
    })
}

/// `agent.account_usage:UsageCredentialUnavailable.__init__`
fn usage_credential_unavailable_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("agent.account_usage:UsageCredentialUnavailable"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([text(
                    "every configured credential is cooling down or disabled",
                )]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `agent.account_usage:_resolve_codex_usage_credentials`
fn resolve_codex_usage_credentials(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let api_key = locals.take("api_key");
        let force_refresh = locals.take("force_refresh");
        let explicit_key = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = api_key.clone();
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
        if world.is_true(&explicit_key).await? && !world.is_true(&force_refresh).await? {
            return Ok(Val::tuple([
                explicit_key.clone(),
                world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_2 = base_url.clone();
                                if world.is_true(&first_2).await? {
                                    first_2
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
                Val::None,
            ]));
        }
        let mut load_pool = Val::None;
        let mut entry = Val::None;
        if world.is_true(&explicit_key).await? {
            let mut singleton_key = Val::None;
            let mut done_3 = block(async {
                singleton_key = world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_4 = world
                                    .call(
                                        &{
                                            let first_5 = world
                                                .call(
                                                    &call(
                                                        world,
                                                        "agent.account_usage:_read_codex_tokens",
                                                        Args::default(),
                                                    )
                                                    .await?,
                                                    "get",
                                                    Args::new([text("tokens")]),
                                                )
                                                .await?;
                                            if world.is_true(&first_5).await? {
                                                first_5
                                            } else {
                                                NewDict::default().done()
                                            }
                                        },
                                        "get",
                                        Args::new([text("access_token"), text("")]),
                                    )
                                    .await?;
                                if world.is_true(&first_4).await? {
                                    first_4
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
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_3 {
                let error_6 = error_6.clone();
                if takes(
                    world,
                    &error_6,
                    &world.look_up("agent.account_usage:AuthError").await?,
                )
                .await?
                {
                    done_3 = block(async {
                        singleton_key = text("");
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if !equal(world, &singleton_key, &explicit_key).await? {
                load_pool = world.look_up("agent.credential_pool:load_pool").await?;
                entry = world
                    .call(
                        &world
                            .call(&load_pool, "__call__", Args::new([text("openai-codex")]))
                            .await?,
                        "try_refresh_matching",
                        Args::default().with("api_key_hint", explicit_key.clone()),
                    )
                    .await?;
                if entry.is_none() {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:RuntimeError",
                            Args::new([text(
                                "Could not refresh the Codex credential this session runs on",
                            )]),
                        )
                        .await?,
                    )
                    .await);
                }
                return Ok(Val::tuple([
                    world.get(&entry, "runtime_api_key").await?,
                    call(
                        world,
                        "agent.account_usage:_codex_pool_route_base_url",
                        Args::new([{
                            let first_7 = world.get(&entry, "runtime_base_url").await?;
                            if world.is_true(&first_7).await? {
                                first_7
                            } else {
                                base_url.clone()
                            }
                        }]),
                    )
                    .await?,
                    Val::None,
                ]));
            }
        }
        let mut done_8 = block(async {
            let resolve_kwargs = {
                let new_9 = NewDict::default();
                new_9.put(text("refresh_if_expiring"), Val::Bool(true));
                new_9.done()
            };
            if world.is_true(&force_refresh).await? {
                put_item(
                    world,
                    &resolve_kwargs,
                    &text("force_refresh"),
                    Val::Bool(true),
                )
                .await?;
            }
            let creds = call(
                world,
                "agent.account_usage:resolve_codex_runtime_credentials",
                Args::default().all_named(&resolve_kwargs, world).await?,
            )
            .await?;
            let mut account_id = Val::None;
            let mut done_10 = block(async {
                let tokens = {
                    let first_11 = world
                        .call(
                            &call(
                                world,
                                "agent.account_usage:_read_codex_tokens",
                                Args::default(),
                            )
                            .await?,
                            "get",
                            Args::new([text("tokens")]),
                        )
                        .await?;
                    if world.is_true(&first_11).await? {
                        first_11
                    } else {
                        NewDict::default().done()
                    }
                };
                account_id = {
                    let first_12 = world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_13 = world
                                        .call(
                                            &tokens,
                                            "get",
                                            Args::new([text("account_id"), text("")]),
                                        )
                                        .await?;
                                    if world.is_true(&first_13).await? {
                                        first_13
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
                    if world.is_true(&first_12).await? {
                        first_12
                    } else {
                        Val::None
                    }
                };
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_14) = &done_10 {
                let error_14 = error_14.clone();
                if takes(
                    world,
                    &error_14,
                    &world.look_up("agent.account_usage:AuthError").await?,
                )
                .await?
                {
                    done_10 = block(async {
                        world
                            .call(
                                &world.look_up("agent.account_usage:logger").await?,
                                "debug",
                                Args::new([text(
                                    "codex ▸ /usage account_id read failed (best-effort)",
                                )])
                                .with("exc_info", error_14.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_10? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            return Ok(Flow::Return(Val::tuple([
                item(world, &creds, &text("api_key")).await?,
                world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_15 = world
                                    .call(&creds, "get", Args::new([text("base_url"), text("")]))
                                    .await?;
                                if world.is_true(&first_15).await? {
                                    first_15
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
                account_id.clone(),
            ])));
        })
        .await;
        if let Err(error_16) = &done_8 {
            let error_16 = error_16.clone();
            if takes(
                world,
                &error_16,
                &world.look_up("agent.account_usage:AuthError").await?,
            )
            .await?
            {
                done_8 = block(async {
                    world
                        .call(
                            &world.look_up("agent.account_usage:logger").await?,
                            "debug",
                            Args::new([text(
                                "codex ▸ /usage runtime resolver returned no creds; trying pool",
                            )])
                            .with("exc_info", error_16.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_8? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        load_pool = world.look_up("agent.credential_pool:load_pool").await?;
        let pool = world
            .call(&load_pool, "__call__", Args::new([text("openai-codex")]))
            .await?;
        entry = world.call(&pool, "select", Args::default()).await?;
        if entry.is_none() {
            if world
                .is_true(&world.call(&pool, "entries", Args::default()).await?)
                .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "agent.account_usage:UsageCredentialUnavailable",
                        Args::default(),
                    )
                    .await?,
                )
                .await);
            }
            return Err(raised(
                world,
                &call(
                    world,
                    "agent.account_usage:NoCodexUsageCredential",
                    Args::new([text(
                        "No available openai-codex credential in credential pool",
                    )]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::tuple([
            world.get(&entry, "runtime_api_key").await?,
            call(
                world,
                "agent.account_usage:_codex_pool_route_base_url",
                Args::new([{
                    let first_17 = world.get(&entry, "runtime_base_url").await?;
                    if world.is_true(&first_17).await? {
                        first_17
                    } else {
                        base_url.clone()
                    }
                }]),
            )
            .await?,
            Val::None,
        ]))
    })
}

/// `agent.account_usage:_codex_banked_resets`
fn codex_banked_resets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let raw = world
            .call(
                &{
                    let first_1 = world
                        .call(
                            &payload,
                            "get",
                            Args::new([text("rate_limit_reset_credits")]),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                },
                "get",
                Args::new([text("available_count")]),
            )
            .await?;
        Ok(
            if world
                .is_true(
                    &call(
                        world,
                        "agent.account_usage:_is_num",
                        Args::new([raw.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                call(world, "builtins:int", Args::new([raw.clone()])).await?
            } else {
                Val::Int(0)
            },
        )
    })
}

/// `agent.account_usage:_codex_headers`
fn codex_headers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        let account_id = locals.take("account_id");
        let codex_account_headers = world
            .look_up("agent.codex_headers:codex_account_headers")
            .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("Authorization"), {
                let mut shown_2 = String::new();
                shown_2.push_str("Bearer ");
                shown_2 += &shown(world, &token, ' ', "").await?;
                Val::from(shown_2)
            });
            new_1.put(text("Accept"), text("application/json"));
            new_1.put(text("User-Agent"), text("codex-cli"));
            new_1
                .all(
                    &world
                        .call(
                            &codex_account_headers,
                            "__call__",
                            Args::new([token.clone()]),
                        )
                        .await?,
                    world,
                )
                .await?;
            new_1
                .all(
                    &if world.is_true(&account_id).await? {
                        {
                            let new_3 = NewDict::default();
                            new_3.put(text("ChatGPT-Account-ID"), account_id.clone());
                            new_3.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_1.done()
        })
    })
}

/// `agent.account_usage:_get_json`
fn get_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let url = locals.take("url");
        let headers = locals.take("headers");
        let timeout = locals.take("timeout");
        let mut response = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("agent.account_usage:httpx").await?,
                "Client",
                Args::default().with("timeout", timeout.clone()),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let client = entered_3;
            response = world
                .call(
                    &client,
                    "get",
                    Args::new([url.clone()]).with("headers", headers.clone()),
                )
                .await?;
            world
                .call(&response, "raise_for_status", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok({
            let first_4 = world.call(&response, "json", Args::default()).await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                NewDict::default().done()
            }
        })
    })
}

/// `agent.account_usage:_usage_windows`
fn usage_windows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let mapping = locals.take("mapping");
        let used_key = locals.take("used_key");
        let reset_key = locals.take("reset_key");
        let fraction = locals.take("fraction");
        let model_scoped = locals.take("model_scoped");
        let windows = list(vec![]);
        let mut each_1 = Each::of(world, &mapping).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let key = part_3;
            let label = part_4;
            let window = {
                let first_5 = world.call(&source, "get", Args::new([key.clone()])).await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    NewDict::default().done()
                }
            };
            let mut used = world
                .call(&window, "get", Args::new([used_key.clone()]))
                .await?;
            if used.is_none() {
                continue;
            }
            used = call(world, "builtins:float", Args::new([used.clone()])).await?;
            if world.is_true(&fraction).await?
                && (ordered(world, &used, &Val::Int(1), std::cmp::Ordering::is_le).await?)
            {
                used = change(world, Op::Mul, &used, &Val::Int(100)).await?;
            }
            world
                .call(
                    &windows,
                    "append",
                    Args::new([call(
                        world,
                        "agent.account_usage:AccountUsageWindow",
                        Args::default()
                            .with("label", label.clone())
                            .with("used_percent", used.clone())
                            .with(
                                "reset_at",
                                call(
                                    world,
                                    "agent.account_usage:_parse_dt",
                                    Args::new([world
                                        .call(&window, "get", Args::new([reset_key.clone()]))
                                        .await?]),
                                )
                                .await?,
                            )
                            .with(
                                "scope",
                                if contains(world, &model_scoped, &key).await? {
                                    text("model")
                                } else {
                                    text("account")
                                },
                            ),
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(windows.clone())
    })
}

/// `agent.account_usage:_codex_window_labels`
fn codex_window_labels(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rate_limit = locals.take("rate_limit");
        let labels = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("agent.account_usage:_CODEX_WINDOW_POSITIONAL_LABELS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let key = part_3;
            let fallback = part_4;
            let window = {
                let first_5 = world
                    .call(&rate_limit, "get", Args::new([key.clone()]))
                    .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    NewDict::default().done()
                }
            };
            let seconds = if world
                .is_instance(&window, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&window, "get", Args::new([text("limit_window_seconds")]))
                    .await?
            } else {
                Val::None
            };
            let label = if world
                .is_true(
                    &call(
                        world,
                        "agent.account_usage:_is_num",
                        Args::new([seconds.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world
                            .look_up("agent.account_usage:_CODEX_WINDOW_LABELS_BY_SECONDS")
                            .await?,
                        "get",
                        Args::new([
                            call(world, "builtins:int", Args::new([seconds.clone()])).await?,
                            fallback.clone(),
                        ]),
                    )
                    .await?
            } else {
                fallback.clone()
            };
            world
                .call(
                    &labels,
                    "append",
                    Args::new([Val::tuple([key.clone(), label.clone()])]),
                )
                .await?;
        }
        call(world, "builtins:tuple", Args::new([labels.clone()])).await
    })
}

/// `agent.account_usage:_plural`
fn plural(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let count = locals.take("count");
        Ok(if !equal(world, &count, &Val::Int(1)).await? {
            text("s")
        } else {
            text("")
        })
    })
}

/// `agent.account_usage:_fetch_codex_account_usage`
fn fetch_codex_account_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let api_key = locals.take("api_key");
        let attempt = locals.take("attempt");
        call(
            world,
            "agent.account_usage:_fetch_codex_account_usage_impl",
            Args::new([base_url.clone(), api_key.clone()])
                .with("read_only", Val::Bool(false))
                .with("attempt", attempt.clone()),
        )
        .await
    })
}

/// `agent.account_usage:_fetch_codex_account_usage_read_only`
fn fetch_codex_account_usage_read_only(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let api_key = locals.take("api_key");
        let attempt = locals.take("attempt");
        call(
            world,
            "agent.account_usage:_fetch_codex_account_usage_impl",
            Args::new([base_url.clone(), api_key.clone()])
                .with("read_only", Val::Bool(true))
                .with("attempt", attempt.clone()),
        )
        .await
    })
}

/// `agent.account_usage:_fetch_codex_account_usage_impl`
fn fetch_codex_account_usage_impl(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let api_key = locals.take("api_key");
        let read_only = locals.take("read_only");
        let attempt = locals.take("attempt");
        let mut token = Val::None;
        let mut resolved_base_url = Val::None;
        let mut account_id = Val::None;
        let mut done_1 = block(async {
            let [part_2, part_3, part_4] = unpack(
                world,
                &call(
                    world,
                    "agent.account_usage:_resolve_codex_usage_credentials",
                    Args::new([base_url.clone(), api_key.clone()]),
                )
                .await?,
            )
            .await?;
            token = part_2;
            resolved_base_url = part_3;
            account_id = part_4;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &world
                    .look_up("agent.account_usage:NoCodexUsageCredential")
                    .await?,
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
        let mut payload = Val::None;
        let mut done_6 = block(async {
            if !attempt.is_none() {
                world
                    .call(
                        &attempt,
                        "bind",
                        Args::new([
                            text("openai-codex"),
                            token.clone(),
                            resolved_base_url.clone(),
                        ]),
                    )
                    .await?;
            }
            payload = call(
                world,
                "agent.account_usage:_get_json",
                Args::new([
                    item(
                        world,
                        &call(
                            world,
                            "agent.account_usage:_codex_backend_urls",
                            Args::new([resolved_base_url.clone()]),
                        )
                        .await?,
                        &Val::Int(0),
                    )
                    .await?,
                    call(
                        world,
                        "agent.account_usage:_codex_headers",
                        Args::new([token.clone(), account_id.clone()]),
                    )
                    .await?,
                ])
                .with("timeout", Val::Float(15.0)),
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
                &world
                    .get(
                        &world.look_up("agent.account_usage:httpx").await?,
                        "HTTPStatusError",
                    )
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_7.clone());
                done_6 = block(async {
                    if !equal(
                        world,
                        &world.get(&exc, "response.status_code").await?,
                        &Val::Int(401),
                    )
                    .await?
                    {
                        return Err(error_7.clone());
                    }
                    if world.is_true(&read_only).await? {
                        return Err(error_7.clone());
                    }
                    let [part_8, part_9, part_10] = unpack(
                        world,
                        &call(
                            world,
                            "agent.account_usage:_resolve_codex_usage_credentials",
                            Args::new([base_url.clone(), api_key.clone()])
                                .with("force_refresh", Val::Bool(true)),
                        )
                        .await?,
                    )
                    .await?;
                    token = part_8;
                    resolved_base_url = part_9;
                    account_id = part_10;
                    if !attempt.is_none() {
                        world
                            .call(
                                &attempt,
                                "bind",
                                Args::new([
                                    text("openai-codex"),
                                    token.clone(),
                                    resolved_base_url.clone(),
                                ]),
                            )
                            .await?;
                    }
                    payload = call(
                        world,
                        "agent.account_usage:_get_json",
                        Args::new([
                            item(
                                world,
                                &call(
                                    world,
                                    "agent.account_usage:_codex_backend_urls",
                                    Args::new([resolved_base_url.clone()]),
                                )
                                .await?,
                                &Val::Int(0),
                            )
                            .await?,
                            call(
                                world,
                                "agent.account_usage:_codex_headers",
                                Args::new([token.clone(), account_id.clone()]),
                            )
                            .await?,
                        ])
                        .with("timeout", Val::Float(15.0)),
                    )
                    .await?;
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
        let rate_limit = {
            let first_11 = world
                .call(&payload, "get", Args::new([text("rate_limit")]))
                .await?;
            if world.is_true(&first_11).await? {
                first_11
            } else {
                NewDict::default().done()
            }
        };
        let windows = call(
            world,
            "agent.account_usage:_usage_windows",
            Args::new([
                rate_limit.clone(),
                call(
                    world,
                    "agent.account_usage:_codex_window_labels",
                    Args::new([rate_limit.clone()]),
                )
                .await?,
                text("used_percent"),
                text("reset_at"),
            ]),
        )
        .await?;
        let details = list(vec![]);
        let count = call(
            world,
            "agent.account_usage:_codex_banked_resets",
            Args::new([payload.clone()]),
        )
        .await?;
        if ordered(world, &count, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
            world
                .call(
                    &details,
                    "append",
                    Args::new([{
                        let mut shown_12 = String::new();
                        shown_12.push_str("You have ");
                        shown_12 += &shown(world, &count, ' ', "").await?;
                        shown_12.push_str(" reset");
                        shown_12 += &shown(
                            world,
                            &call(
                                world,
                                "agent.account_usage:_plural",
                                Args::new([count.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_12.push_str(" banked - use /usage reset to activate");
                        Val::from(shown_12)
                    }]),
                )
                .await?;
        }
        let [part_15, part_16] = unpack(
            world,
            &Val::tuple([
                {
                    let first_13 = world
                        .call(&payload, "get", Args::new([text("credits")]))
                        .await?;
                    if world.is_true(&first_13).await? {
                        first_13
                    } else {
                        NewDict::default().done()
                    }
                },
                world
                    .call(
                        &{
                            let first_14 = world
                                .call(&payload, "get", Args::new([text("credits")]))
                                .await?;
                            if world.is_true(&first_14).await? {
                                first_14
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("balance")]),
                    )
                    .await?,
            ]),
        )
        .await?;
        let credits = part_15;
        let balance = part_16;
        if world
            .is_true(
                &world
                    .call(&credits, "get", Args::new([text("has_credits")]))
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "agent.account_usage:_is_num",
                        Args::new([balance.clone()]),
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
                        let mut shown_17 = String::new();
                        shown_17.push_str("Credits balance: $");
                        shown_17 += &shown(
                            world,
                            &call(world, "builtins:float", Args::new([balance.clone()])).await?,
                            ' ',
                            ".2f",
                        )
                        .await?;
                        Val::from(shown_17)
                    }]),
                )
                .await?;
        } else if world
            .is_true(
                &world
                    .call(&credits, "get", Args::new([text("has_credits")]))
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(&credits, "get", Args::new([text("unlimited")]))
                        .await?,
                )
                .await?
        {
            world
                .call(
                    &details,
                    "append",
                    Args::new([text("Credits balance: unlimited")]),
                )
                .await?;
        }
        call(
            world,
            "agent.account_usage:_snapshot",
            Args::new([
                text("openai-codex"),
                text("usage_api"),
                windows.clone(),
                details.clone(),
            ])
            .with(
                "plan",
                call(
                    world,
                    "agent.account_usage:_title_case_slug",
                    Args::new([world
                        .call(&payload, "get", Args::new([text("plan_type")]))
                        .await?]),
                )
                .await?,
            )
            .with(
                "identity",
                call(
                    world,
                    "agent.account_usage:_codex_snapshot_identity",
                    Args::new([token.clone()]),
                )
                .await?,
            )
            .with("raw", payload.clone()),
        )
        .await
    })
}

/// `agent.account_usage:_codex_snapshot_identity`
fn codex_snapshot_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        let codex_principal_identity = world
            .look_up("agent.credential_pool:_codex_principal_identity")
            .await?;
        let principal = world
            .call(
                &codex_principal_identity,
                "__call__",
                Args::new([token.clone()]),
            )
            .await?;
        Ok(if world.is_true(&principal).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("codex:");
                shown_1 += &shown(
                    world,
                    &item(world, &principal, &Val::Int(0)).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(":");
                shown_1 += &shown(
                    world,
                    &item(world, &principal, &Val::Int(1)).await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            }
        } else {
            Val::None
        })
    })
}

/// `agent.account_usage:CodexResetRedeemResult.redeemed`
fn codex_reset_redeem_result_redeemed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::Bool(
            equal(world, &world.get(&this, "status").await?, &text("reset")).await?,
        ))
    })
}

/// `agent.account_usage:_unavailable`
fn unavailable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        call(
            world,
            "agent.account_usage:CodexResetRedeemResult",
            Args::default()
                .with("status", text("unavailable"))
                .with("message", message.clone()),
        )
        .await
    })
}

/// `agent.account_usage:_codex_reset_guard`
fn codex_reset_guard(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let available = locals.take("available");
        let force = locals.take("force");
        if ordered(world, &available, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return call(
                world,
                "agent.account_usage:CodexResetRedeemResult",
                Args::default()
                    .with("status", text("no_credits_banked"))
                    .with(
                        "message",
                        text("No banked reset credits on this account — nothing to redeem."),
                    ),
            )
            .await;
        }
        let rate_limit = {
            let first_1 = world
                .call(&payload, "get", Args::new([text("rate_limit")]))
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let used_pcts = list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(
                world,
                &world
                    .iterator(&list({
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(
                            world,
                            &Val::tuple([text("primary_window"), text("secondary_window")]),
                        )
                        .await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let k = thing_7;
                            all_5.push(
                                world
                                    .call(
                                        &{
                                            let first_8 = world
                                                .call(&rate_limit, "get", Args::new([k.clone()]))
                                                .await?;
                                            if world.is_true(&first_8).await? {
                                                first_8
                                            } else {
                                                NewDict::default().done()
                                            }
                                        },
                                        "get",
                                        Args::new([text("used_percent")]),
                                    )
                                    .await?,
                            );
                        }
                        all_5
                    }))
                    .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let u = thing_4;
                if !(world
                    .is_true(
                        &call(world, "agent.account_usage:_is_num", Args::new([u.clone()])).await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_2.push(call(world, "builtins:float", Args::new([u.clone()])).await?);
            }
            all_2
        });
        let worst_used = if world.is_true(&used_pcts).await? {
            call(
                world,
                "builtins:max",
                Args::new([Val::Float(0.0)]).all(&used_pcts, world).await?,
            )
            .await?
        } else {
            Val::None
        };
        if world.is_true(&force).await?
            || (!worst_used.is_none()
                && (ordered(
                    world,
                    &worst_used,
                    &world
                        .look_up("agent.account_usage:_CODEX_WINDOW_EXHAUSTED_PERCENT")
                        .await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?))
        {
            return Ok(Val::None);
        }
        let usage_note = if !worst_used.is_none() {
            {
                let mut shown_9 = String::new();
                shown_9.push_str("your busiest window is only ");
                shown_9 += &shown(world, &worst_used, ' ', ".0f").await?;
                shown_9.push_str("% used");
                Val::from(shown_9)
            }
        } else {
            text("your current usage could not be confirmed as exhausted")
        };
        call(world, "agent.account_usage:CodexResetRedeemResult", Args::default().with("status", text("not_exhausted")).with("available_count", available.clone()).with("message", { let mut shown_10 = String::new();
shown_10.push_str("⚠️ Not redeeming: ");
shown_10 += &shown(world, &usage_note, ' ', "").await?;
shown_10.push_str(". A banked reset restores your FULL 5h + weekly limits, so spending it now would waste most of it. You have ");
shown_10 += &shown(world, &available, ' ', "").await?;
shown_10.push_str(" reset");
shown_10 += &shown(world, &call(world, "agent.account_usage:_plural", Args::new([available.clone()])).await?, ' ', "").await?;
shown_10.push_str(" banked. Use `/usage reset --force` to redeem anyway.");
Val::from(shown_10) })).await
    })
}

/// `agent.account_usage:_codex_reset_outcome`
fn codex_reset_outcome(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let body = locals.take("body");
        let available = locals.take("available");
        let access_token = locals.take("access_token");
        let code_ = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = world
                                    .call(&body, "get", Args::new([text("code"), text("")]))
                                    .await?;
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
        let remaining = call(
            world,
            "builtins:max",
            Args::new([
                Val::Int(0),
                op(world, Op::Sub, &available, &Val::Int(1)).await?,
            ]),
        )
        .await?;
        let outcomes = {
            let new_2 = NewDict::default();
            new_2.put(
                text("reset"),
                Val::tuple([
                    {
                        let mut shown_3 = String::new();
                        shown_3.push_str("✅ Reset redeemed — your usage limits have been reset. ");
                        shown_3 += &shown(world, &remaining, ' ', "").await?;
                        shown_3.push_str(" banked reset");
                        shown_3 += &shown(
                            world,
                            &call(
                                world,
                                "agent.account_usage:_plural",
                                Args::new([remaining.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_3.push_str(" remaining.");
                        Val::from(shown_3)
                    },
                    remaining.clone(),
                ]),
            );
            new_2.put(text("nothing_to_reset"), Val::tuple([text("Backend reports nothing to reset — your limits aren't exhausted. The credit was NOT spent."), available.clone()]));
            new_2.put(
                text("no_credit"),
                Val::tuple([
                    text("Backend reports no available reset credit on this account."),
                    Val::Int(0),
                ]),
            );
            new_2.put(
                text("already_redeemed"),
                Val::tuple([
                    text("This redemption was already processed — no additional credit was spent."),
                    remaining.clone(),
                ]),
            );
            new_2.done()
        };
        if !contains(world, &outcomes, &code_).await? {
            return call(
                world,
                "agent.account_usage:_unavailable",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("Unexpected response from the Codex backend: ");
                    shown_4 += &shown(world, &body, 'r', "").await?;
                    Val::from(shown_4)
                }]),
            )
            .await;
        }
        let mut windows_reset = Val::Int(0);
        if equal(world, &code_, &text("reset")).await? {
            let mut done_5 = block(async {
                let clear_codex_pool_quota_cooldowns = world
                    .look_up("hermes_cli.auth:clear_codex_pool_quota_cooldowns")
                    .await?;
                world
                    .call(
                        &clear_codex_pool_quota_cooldowns,
                        "__call__",
                        Args::new([access_token.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    done_5 = block(async {
                        world
                            .call(
                                &world.look_up("agent.account_usage:logger").await?,
                                "debug",
                                Args::new([text(
                                    "Failed to clear Codex pool cooldowns after reset redemption",
                                )])
                                .with("exc_info", error_6.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            let raw = world
                .call(&body, "get", Args::new([text("windows_reset")]))
                .await?;
            windows_reset = if world
                .is_true(
                    &call(
                        world,
                        "agent.account_usage:_is_num",
                        Args::new([raw.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                call(world, "builtins:int", Args::new([raw.clone()])).await?
            } else {
                Val::Int(0)
            };
        }
        let [part_7, part_8] = unpack(world, &item(world, &outcomes, &code_).await?).await?;
        let message = part_7;
        let count = part_8;
        call(
            world,
            "agent.account_usage:CodexResetRedeemResult",
            Args::default()
                .with("status", code_.clone())
                .with("message", message.clone())
                .with("available_count", count.clone())
                .with("windows_reset", windows_reset.clone()),
        )
        .await
    })
}

/// `agent.account_usage:redeem_codex_reset_credit`
fn redeem_codex_reset_credit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let api_key = locals.take("api_key");
        let force = locals.take("force");
        let uuid = world.look_up("uuid").await?;
        let mut token = Val::None;
        let mut resolved_base_url = Val::None;
        let mut account_id = Val::None;
        let mut done_1 = block(async {
            let [part_2, part_3, part_4] = unpack(
                world,
                &call(
                    world,
                    "agent.account_usage:_resolve_codex_usage_credentials",
                    Args::new([base_url.clone(), api_key.clone()]),
                )
                .await?,
            )
            .await?;
            token = part_2;
            resolved_base_url = part_3;
            account_id = part_4;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
return Ok(Flow::Return(call(world, "agent.account_usage:_unavailable", Args::new([text("No Codex credentials available. Run `hermes auth` to sign in with your ChatGPT account.")])).await?));
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let redeem_request_id = call(
            world,
            "builtins:str",
            Args::new([world.call(&uuid, "uuid4", Args::default()).await?]),
        )
        .await?;
        let mut available = Val::None;
        let mut body = Val::None;
        let mut exc = Val::None;
        let mut done_6 = block(async {
            let mut client = Val::None;
            let mut usage_resp = Val::None;
            let mut payload = Val::None;
            let mut refused = Val::None;
            let mut consume_resp = Val::None;
            let mut each_7 = Each::of(
                world,
                &call(world, "builtins:range", Args::new([Val::Int(2)])).await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let attempt = thing_8;
                let [part_9, part_10, part_11] = unpack(
                    world,
                    &call(
                        world,
                        "agent.account_usage:_codex_backend_urls",
                        Args::new([resolved_base_url.clone()]),
                    )
                    .await?,
                )
                .await?;
                let usage_url = part_9;
                let _credits_url = part_10;
                let consume_url = part_11;
                let headers = call(
                    world,
                    "agent.account_usage:_codex_headers",
                    Args::new([token.clone(), account_id.clone()]),
                )
                .await?;
                let mut done_12 = block(async {
                    let scope_13 = world
                        .call(
                            &world.look_up("agent.account_usage:httpx").await?,
                            "Client",
                            Args::default().with("timeout", Val::Float(15.0)),
                        )
                        .await?;
                    let entered_15 = enter(world, &scope_13).await?;
                    let done_14 = block(async {
                        client = entered_15;
                        usage_resp = world
                            .call(
                                &client,
                                "get",
                                Args::new([usage_url.clone()]).with("headers", headers.clone()),
                            )
                            .await?;
                        world
                            .call(&usage_resp, "raise_for_status", Args::default())
                            .await?;
                        payload = {
                            let first_16 = world.call(&usage_resp, "json", Args::default()).await?;
                            if world.is_true(&first_16).await? {
                                first_16
                            } else {
                                NewDict::default().done()
                            }
                        };
                        available = call(
                            world,
                            "agent.account_usage:_codex_banked_resets",
                            Args::new([payload.clone()]),
                        )
                        .await?;
                        refused = call(
                            world,
                            "agent.account_usage:_codex_reset_guard",
                            Args::new([payload.clone(), available.clone(), force.clone()]),
                        )
                        .await?;
                        if !refused.is_none() {
                            return Ok(Flow::Return(refused.clone()));
                        }
                        consume_resp = world
                            .call(
                                &client,
                                "post",
                                Args::new([consume_url.clone()])
                                    .with("headers", {
                                        let new_17 = NewDict::default();
                                        new_17.all(&headers, world).await?;
                                        new_17.put(text("Content-Type"), text("application/json"));
                                        new_17.done()
                                    })
                                    .with("json", {
                                        let new_18 = NewDict::default();
                                        new_18.put(
                                            text("redeem_request_id"),
                                            redeem_request_id.clone(),
                                        );
                                        new_18.done()
                                    }),
                            )
                            .await?;
                        world
                            .call(&consume_resp, "raise_for_status", Args::default())
                            .await?;
                        body = {
                            let first_19 =
                                world.call(&consume_resp, "json", Args::default()).await?;
                            if world.is_true(&first_19).await? {
                                first_19
                            } else {
                                NewDict::default().done()
                            }
                        };
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_13, done_14).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    return Ok(Flow::Break);
                })
                .await;
                if let Err(error_20) = &done_12 {
                    let error_20 = error_20.clone();
                    if takes(
                        world,
                        &error_20,
                        &world
                            .get(
                                &world.look_up("agent.account_usage:httpx").await?,
                                "HTTPStatusError",
                            )
                            .await?,
                    )
                    .await?
                    {
                        exc = Val::from(error_20.clone());
                        done_12 = block(async {
                            if (!equal(
                                world,
                                &world.get(&exc, "response.status_code").await?,
                                &Val::Int(401),
                            )
                            .await?)
                                || (ordered(
                                    world,
                                    &attempt,
                                    &Val::Int(0),
                                    std::cmp::Ordering::is_gt,
                                )
                                .await?)
                            {
                                return Err(error_20.clone());
                            }
                            let mut done_21 = block(async {
                                let [part_22, part_23, part_24] = unpack(
                                    world,
                                    &call(
                                        world,
                                        "agent.account_usage:_resolve_codex_usage_credentials",
                                        Args::new([base_url.clone(), api_key.clone()])
                                            .with("force_refresh", Val::Bool(true)),
                                    )
                                    .await?,
                                )
                                .await?;
                                token = part_22;
                                resolved_base_url = part_23;
                                account_id = part_24;
                                Ok(Flow::Next)
                            })
                            .await;
                            if let Err(error_25) = &done_21 {
                                let error_25 = error_25.clone();
                                if takes(world, &error_25, &world.name("builtins:Exception")?)
                                    .await?
                                {
                                    done_21 = block(async {
                                        return Err(raised_from(world, &exc, &Val::None).await);
                                    })
                                    .await;
                                }
                            }
                            match done_21? {
                                Flow::Next => {}
                                flow @ Flow::Return(_) => return Ok(flow),
                                flow => return Ok(flow),
                            }
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_12? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_26) = &done_6 {
            let error_26 = error_26.clone();
            if takes(
                world,
                &error_26,
                &world
                    .get(
                        &world.look_up("agent.account_usage:httpx").await?,
                        "HTTPStatusError",
                    )
                    .await?,
            )
            .await?
            {
                exc = Val::from(error_26.clone());
                done_6 = block(async {
let code_ = world.get(&exc, "response.status_code").await?;
if contains(world, &Val::tuple([Val::Int(401), Val::Int(403)]), &code_).await? {
return Ok(Flow::Return(call(world, "agent.account_usage:_unavailable", Args::new([{ let mut shown_27 = String::new();
shown_27.push_str("Codex backend rejected the request (HTTP ");
shown_27 += &shown(world, &code_, ' ', "").await?;
shown_27.push_str("). Reset credits require ChatGPT-account (OAuth) auth — run `hermes auth` and sign in with your ChatGPT account.");
Val::from(shown_27) }])).await?));
}
return Ok(Flow::Return(call(world, "agent.account_usage:_unavailable", Args::new([{ let mut shown_28 = String::new();
shown_28.push_str("Codex backend error (HTTP ");
shown_28 += &shown(world, &code_, ' ', "").await?;
shown_28.push_str(") — try again shortly.");
Val::from(shown_28) }])).await?));
}).await;
            } else if takes(world, &error_26, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_26.clone());
                done_6 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "agent.account_usage:_unavailable",
                            Args::new([{
                                let mut shown_29 = String::new();
                                shown_29.push_str("Could not reach the Codex backend: ");
                                shown_29 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_29)
                            }]),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "agent.account_usage:_codex_reset_outcome",
            Args::new([body.clone(), available.clone(), token.clone()]),
        )
        .await
    })
}

/// `agent.account_usage:_get_anthropic_usage_payload`
fn get_anthropic_usage_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        let headers = {
            let new_1 = NewDict::default();
            new_1.put(text("Authorization"), {
                let mut shown_2 = String::new();
                shown_2.push_str("Bearer ");
                shown_2 += &shown(world, &token, ' ', "").await?;
                Val::from(shown_2)
            });
            new_1.put(text("Accept"), text("application/json"));
            new_1.put(text("Content-Type"), text("application/json"));
            new_1.put(text("anthropic-beta"), text("oauth-2025-04-20"));
            new_1.put(text("User-Agent"), text("claude-code/2.1.0"));
            new_1.done()
        };
        call(
            world,
            "agent.account_usage:_get_json",
            Args::new([
                text("https://api.anthropic.com/api/oauth/usage"),
                headers.clone(),
            ])
            .with("timeout", Val::Float(15.0)),
        )
        .await
    })
}

/// `agent.account_usage:_load_anthropic_pool`
fn load_anthropic_pool(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let load_pool = world.look_up("agent.credential_pool:load_pool").await?;
        world
            .call(&load_pool, "__call__", Args::new([text("anthropic")]))
            .await
    })
}

/// `agent.account_usage:_refresh_anthropic_usage_token`
fn refresh_anthropic_usage_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stale_token = locals.take("stale_token");
        let auth_type_oauth = world
            .look_up("agent.credential_pool:AUTH_TYPE_OAUTH")
            .await?;
        let mut entry = Val::None;
        let mut done_1 = block(async {
            let pool = call(
                world,
                "agent.account_usage:_load_anthropic_pool",
                Args::default(),
            )
            .await?;
            let issuer = {
                let mut found_2 = None;
                let mut each_4 =
                    Each::of(world, &world.call(&pool, "entries", Args::default()).await?).await?;
                'search_3: while let Some(thing_5) = each_4.next(world).await? {
                    let e = thing_5;
                    if !(equal(
                        world,
                        &world.get(&e, "runtime_api_key").await?,
                        &stale_token,
                    )
                    .await?)
                    {
                        continue;
                    }
                    found_2 = Some(e.clone());
                    break 'search_3;
                }
                match found_2 {
                    Some(found_2) => found_2,
                    None => Val::None,
                }
            };
            if issuer.is_none() {
                let current = world
                    .call(
                        &{
                            let first_6 = call(
                                world,
                                "agent.account_usage:resolve_anthropic_token",
                                Args::default(),
                            )
                            .await?;
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?;
                return Ok(Flow::Return(
                    if (!equal(world, &current, &stale_token).await?)
                        && world
                            .is_true(
                                &call(
                                    world,
                                    "agent.account_usage:_is_oauth_token",
                                    Args::new([current.clone()]),
                                )
                                .await?,
                            )
                            .await?
                    {
                        current.clone()
                    } else {
                        Val::None
                    },
                ));
            }
            if (!equal(
                world,
                &world.get(&issuer, "auth_type").await?,
                &auth_type_oauth,
            )
            .await?)
                || !(world
                    .is_true(&world.get(&issuer, "refresh_token").await?)
                    .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            entry = world
                .call(
                    &pool,
                    "try_refresh_matching",
                    Args::default()
                        .with("api_key_hint", stale_token.clone())
                        .with("credential_id", world.get(&issuer, "id").await?),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.account_usage:logger").await?,
                            "debug",
                            Args::new([text("Anthropic usage: pool refresh after 401 failed")])
                                .with("exc_info", error_7.clone()),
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
        let token = if world.is_true(&entry).await? {
            world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_9 = call(
                                world,
                                "builtins:getattr",
                                Args::new([entry.clone(), text("runtime_api_key"), text("")]),
                            )
                            .await?;
                            if world.is_true(&first_9).await? {
                                first_9
                            } else {
                                {
                                    let first_8 = call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([entry.clone(), text("access_token"), text("")]),
                                    )
                                    .await?;
                                    if world.is_true(&first_8).await? {
                                        first_8
                                    } else {
                                        text("")
                                    }
                                }
                            }
                        }]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?
        } else {
            text("")
        };
        Ok(
            if world.is_true(&token).await? && (!equal(world, &token, &stale_token).await?) {
                token.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `agent.account_usage:_UsageAttempt.bind`
fn usage_attempt_bind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let provider = locals.take("provider");
        let token = locals.take("token");
        let base_url = locals.take("base_url");
        let token_identity = world
            .look_up("agent.account_usage_cache:_token_identity")
            .await?;
        let destination_bound = world
            .look_up("agent.allowance.route:destination_bound")
            .await?;
        if world.is_true(&world.get(&this, "automatic").await?).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &destination_bound,
                            "__call__",
                            Args::new([provider.clone(), base_url.clone(), token.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("Unconfirmed usage destination")]),
                )
                .await?,
            )
            .await);
        }
        world
            .set(
                &this,
                "identity",
                world
                    .call(
                        &token_identity,
                        "__call__",
                        Args::new([provider.clone(), token.clone()]),
                    )
                    .await?,
            )
            .await?;
        world.set(&this, "base_url", base_url.clone()).await?;
        Ok(Val::None)
    })
}

/// `agent.account_usage:_UsageAttempt.anthropic_payload`
fn usage_attempt_anthropic_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let token = locals.take("token");
        let token_identity = world
            .look_up("agent.account_usage_cache:_token_identity")
            .await?;
        world
            .set(
                &this,
                "identity",
                world
                    .call(
                        &token_identity,
                        "__call__",
                        Args::new([text("anthropic"), token.clone()]),
                    )
                    .await?,
            )
            .await?;
        call(
            world,
            "agent.account_usage:_get_anthropic_usage_payload",
            Args::new([token.clone()]),
        )
        .await
    })
}

/// `agent.account_usage:_fetch_anthropic_account_usage`
fn fetch_anthropic_account_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let api_key = locals.take("api_key");
        let mut attempt = locals.take("attempt");
        let explicit = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = api_key.clone();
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
        let mut token = {
            let first_3 = explicit.clone();
            if world.is_true(&first_3).await? {
                first_3
            } else {
                world
                    .call(
                        &{
                            let first_2 = call(
                                world,
                                "agent.account_usage:resolve_anthropic_token",
                                Args::default(),
                            )
                            .await?;
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?
            }
        };
        if !world.is_true(&token).await? {
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "agent.account_usage:_is_oauth_token",
                    Args::new([token.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return call(world, "agent.account_usage:_snapshot", Args::new([text("anthropic"), text("oauth_usage_api"), list(vec![]), list(vec![])]).with("unavailable_reason", text("Anthropic account limits are only available for OAuth-backed Claude accounts."))).await;
        }
        attempt = {
            let first_4 = attempt.clone();
            if world.is_true(&first_4).await? {
                first_4
            } else {
                call(world, "agent.account_usage:_UsageAttempt", Args::default()).await?
            }
        };
        let mut payload = Val::None;
        let mut done_5 = block(async {
            payload = world
                .call(&attempt, "anthropic_payload", Args::new([token.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &world
                    .get(
                        &world.look_up("agent.account_usage:httpx").await?,
                        "HTTPStatusError",
                    )
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_6.clone());
                done_5 = block(async {
                    if (!equal(
                        world,
                        &world.get(&exc, "response.status_code").await?,
                        &Val::Int(401),
                    )
                    .await?)
                        || world.is_true(&explicit).await?
                    {
                        return Err(error_6.clone());
                    }
                    let refreshed = call(
                        world,
                        "agent.account_usage:_refresh_anthropic_usage_token",
                        Args::new([token.clone()]),
                    )
                    .await?;
                    if !world.is_true(&refreshed).await? {
                        return Err(error_6.clone());
                    }
                    token = refreshed.clone();
                    payload = world
                        .call(&attempt, "anthropic_payload", Args::new([token.clone()]))
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let windows = call(
            world,
            "agent.account_usage:_usage_windows",
            Args::new([
                payload.clone(),
                Val::tuple([
                    Val::tuple([text("five_hour"), text("Current session")]),
                    Val::tuple([text("seven_day"), text("Current week")]),
                    Val::tuple([text("seven_day_opus"), text("Opus week")]),
                    Val::tuple([text("seven_day_sonnet"), text("Sonnet week")]),
                ]),
                text("utilization"),
                text("resets_at"),
            ])
            .with("fraction", Val::Bool(true))
            .with(
                "model_scoped",
                set(
                    world,
                    vec![text("seven_day_opus"), text("seven_day_sonnet")],
                )
                .await?,
            ),
        )
        .await?;
        let details = list(vec![]);
        let extra = {
            let first_7 = world
                .call(&payload, "get", Args::new([text("extra_usage")]))
                .await?;
            if world.is_true(&first_7).await? {
                first_7
            } else {
                NewDict::default().done()
            }
        };
        let [part_8, part_9] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&extra, "get", Args::new([text("used_credits")]))
                    .await?,
                world
                    .call(&extra, "get", Args::new([text("monthly_limit")]))
                    .await?,
            ]),
        )
        .await?;
        let used_credits = part_8;
        let monthly_limit = part_9;
        if world
            .is_true(
                &world
                    .call(&extra, "get", Args::new([text("is_enabled")]))
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "agent.account_usage:_is_num",
                        Args::new([used_credits.clone()]),
                    )
                    .await?,
                )
                .await?
            && world
                .is_true(
                    &call(
                        world,
                        "agent.account_usage:_is_num",
                        Args::new([monthly_limit.clone()]),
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
                        let mut shown_10 = String::new();
                        shown_10.push_str("Extra usage: ");
                        shown_10 += &shown(world, &used_credits, ' ', ".2f").await?;
                        shown_10.push_str(" / ");
                        shown_10 += &shown(world, &monthly_limit, ' ', ".2f").await?;
                        shown_10.push_str(" ");
                        shown_10 += &shown(
                            world,
                            &{
                                let first_11 = world
                                    .call(&extra, "get", Args::new([text("currency")]))
                                    .await?;
                                if world.is_true(&first_11).await? {
                                    first_11
                                } else {
                                    text("USD")
                                }
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_10)
                    }]),
                )
                .await?;
        }
        call(
            world,
            "agent.account_usage:_snapshot",
            Args::new([
                text("anthropic"),
                text("oauth_usage_api"),
                windows.clone(),
                details.clone(),
            ])
            .with("identity", world.get(&attempt, "identity").await?),
        )
        .await
    })
}

/// `agent.account_usage:_fetch_openrouter_account_usage`
fn fetch_openrouter_account_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let api_key = locals.take("api_key");
        let attempt = locals.take("attempt");
        let runtime = if world.is_true(&api_key).await? && world.is_true(&base_url).await? {
            {
                let new_1 = NewDict::default();
                new_1.put(text("api_key"), api_key.clone());
                new_1.put(text("base_url"), base_url.clone());
                new_1.done()
            }
        } else {
            call(
                world,
                "agent.account_usage:resolve_runtime_provider",
                Args::default()
                    .with("requested", text("openrouter"))
                    .with("explicit_base_url", base_url.clone())
                    .with("explicit_api_key", api_key.clone()),
            )
            .await?
        };
        let resolved = world
            .call(&runtime, "get", Args::new([text("api_key")]))
            .await?;
        let token = if world
            .is_instance(&resolved, &world.name("builtins:str")?)
            .await?
        {
            world.call(&resolved, "strip", Args::default()).await?
        } else {
            text("")
        };
        if !world.is_true(&token).await? {
            return Ok(Val::None);
        }
        let normalized = Shared::of(
            world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_2 = world
                                .call(&runtime, "get", Args::new([text("base_url"), text("")]))
                                .await?;
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    "rstrip",
                    Args::new([text("/")]),
                )
                .await?,
        );
        if !attempt.is_none() {
            world
                .call(
                    &attempt,
                    "bind",
                    Args::new([text("openrouter"), token.clone(), normalized.get()]),
                )
                .await?;
        }
        let headers = Shared::of({
            let new_3 = NewDict::default();
            new_3.put(text("Authorization"), {
                let mut shown_4 = String::new();
                shown_4.push_str("Bearer ");
                shown_4 += &shown(world, &token, ' ', "").await?;
                Val::from(shown_4)
            });
            new_3.put(text("Accept"), text("application/json"));
            new_3.done()
        });
        let mut credits = Val::None;
        let mut key_data = Val::None;
        let scope_5 = world
            .call(
                &world.look_up("agent.account_usage:httpx").await?,
                "Client",
                Args::default().with("timeout", Val::Float(10.0)),
            )
            .await?;
        let entered_7 = enter(world, &scope_5).await?;
        let done_6 = block(async {
            let client = Shared::of(entered_7);
            let data = world.closure(
                "agent.account_usage:_fetch_openrouter_account_usage.<locals>._data",
                &[],
                fetch_openrouter_account_usage_data,
                vec![Param {
                    name: "path",
                    kind: "",
                    default: None,
                }],
                &[
                    ("client", &client),
                    ("headers", &headers),
                    ("normalized", &normalized),
                ],
            );
            credits = world
                .call(&data, "__call__", Args::new([text("credits")]))
                .await?;
            let mut done_8 = block(async {
                key_data = world
                    .call(&data, "__call__", Args::new([text("key")]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_8 {
                let error_9 = error_9.clone();
                if takes(
                    world,
                    &error_9,
                    &world
                        .get(
                            &world.look_up("agent.account_usage:httpx").await?,
                            "HTTPStatusError",
                        )
                        .await?,
                )
                .await?
                {
                    let exc = Val::from(error_9.clone());
                    done_8 = block(async {
                        if equal(
                            world,
                            &world.get(&exc, "response.status_code").await?,
                            &Val::Int(429),
                        )
                        .await?
                        {
                            return Err(error_9.clone());
                        }
                        key_data = NewDict::default().done();
                        Ok(Flow::Next)
                    })
                    .await;
                } else if takes(
                    world,
                    &error_9,
                    &Val::tuple([
                        world
                            .get(
                                &world.look_up("agent.account_usage:httpx").await?,
                                "RequestError",
                            )
                            .await?,
                        world.name("builtins:ValueError")?,
                        world.name("builtins:AttributeError")?,
                    ]),
                )
                .await?
                {
                    done_8 = block(async {
                        key_data = NewDict::default().done();
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_8? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let balance = op(
            world,
            Op::Sub,
            &call(
                world,
                "builtins:float",
                Args::new([{
                    let first_10 = world
                        .call(&credits, "get", Args::new([text("total_credits")]))
                        .await?;
                    if world.is_true(&first_10).await? {
                        first_10
                    } else {
                        Val::Float(0.0)
                    }
                }]),
            )
            .await?,
            &call(
                world,
                "builtins:float",
                Args::new([{
                    let first_11 = world
                        .call(&credits, "get", Args::new([text("total_usage")]))
                        .await?;
                    if world.is_true(&first_11).await? {
                        first_11
                    } else {
                        Val::Float(0.0)
                    }
                }]),
            )
            .await?,
        )
        .await?;
        let details = list(vec![{
            let mut shown_12 = String::new();
            shown_12.push_str("Credits balance: $");
            shown_12 += &shown(
                world,
                &call(
                    world,
                    "builtins:max",
                    Args::new([Val::Float(0.0), balance.clone()]),
                )
                .await?,
                ' ',
                ".2f",
            )
            .await?;
            Val::from(shown_12)
        }]);
        let windows = list(vec![]);
        let [part_13, part_14, part_15] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&key_data, "get", Args::new([text("limit")]))
                    .await?,
                world
                    .call(&key_data, "get", Args::new([text("limit_remaining")]))
                    .await?,
                world
                    .call(&key_data, "get", Args::new([text("usage")]))
                    .await?,
            ]),
        )
        .await?;
        let limit = part_13;
        let limit_remaining = part_14;
        let usage = part_15;
        let limit_reset = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_16 = world
                            .call(&key_data, "get", Args::new([text("limit_reset")]))
                            .await?;
                        if world.is_true(&first_16).await? {
                            first_16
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
        if world
            .is_true(
                &call(
                    world,
                    "agent.account_usage:_is_num",
                    Args::new([limit.clone()]),
                )
                .await?,
            )
            .await?
            && (ordered(
                world,
                &call(world, "builtins:float", Args::new([limit.clone()])).await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "agent.account_usage:_is_num",
                        Args::new([limit_remaining.clone()]),
                    )
                    .await?,
                )
                .await?
            && ('compare: {
                let side_24 = Val::Int(0);
                let side_22 = call(
                    world,
                    "builtins:float",
                    Args::new([limit_remaining.clone()]),
                )
                .await?;
                if !(ordered(world, &side_24, &side_22, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_23 = call(world, "builtins:float", Args::new([limit.clone()])).await?;
                if !(ordered(world, &side_22, &side_23, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            })
        {
            let [part_17, part_18] = unpack(
                world,
                &Val::tuple([
                    call(world, "builtins:float", Args::new([limit.clone()])).await?,
                    call(
                        world,
                        "builtins:float",
                        Args::new([limit_remaining.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?;
            let limit_value = part_17;
            let remaining_value = part_18;
            let detail_parts = list({
                let mut all_19 = Vec::new();
                all_19.push({
                    let mut shown_20 = String::new();
                    shown_20.push_str("$");
                    shown_20 += &shown(world, &remaining_value, ' ', ".2f").await?;
                    shown_20.push_str(" of $");
                    shown_20 += &shown(world, &limit_value, ' ', ".2f").await?;
                    shown_20.push_str(" remaining");
                    Val::from(shown_20)
                });
                all_19.extend(
                    world
                        .items(&if world.is_true(&limit_reset).await? {
                            list(vec![{
                                let mut shown_21 = String::new();
                                shown_21.push_str("resets ");
                                shown_21 += &shown(world, &limit_reset, ' ', "").await?;
                                Val::from(shown_21)
                            }])
                        } else {
                            list(vec![])
                        })
                        .await?,
                );
                all_19
            });
            world
                .call(
                    &windows,
                    "append",
                    Args::new([call(
                        world,
                        "agent.account_usage:AccountUsageWindow",
                        Args::default()
                            .with("label", text("API key quota"))
                            .with(
                                "used_percent",
                                op(
                                    world,
                                    Op::Mul,
                                    &op(
                                        world,
                                        Op::Div,
                                        &op(world, Op::Sub, &limit_value, &remaining_value).await?,
                                        &limit_value,
                                    )
                                    .await?,
                                    &Val::Int(100),
                                )
                                .await?,
                            )
                            .with(
                                "detail",
                                world
                                    .call(&text(" • "), "join", Args::new([detail_parts.clone()]))
                                    .await?,
                            ),
                    )
                    .await?]),
                )
                .await?;
        }
        if world
            .is_true(
                &call(
                    world,
                    "agent.account_usage:_is_num",
                    Args::new([usage.clone()]),
                )
                .await?,
            )
            .await?
        {
            let usage_parts = list(vec![{
                let mut shown_25 = String::new();
                shown_25.push_str("API key usage: $");
                shown_25 += &shown(
                    world,
                    &call(world, "builtins:float", Args::new([usage.clone()])).await?,
                    ' ',
                    ".2f",
                )
                .await?;
                shown_25.push_str(" total");
                Val::from(shown_25)
            }]);
            let mut each_26 = Each::of(
                world,
                &Val::tuple([
                    Val::tuple([text("usage_daily"), text("today")]),
                    Val::tuple([text("usage_weekly"), text("this week")]),
                    Val::tuple([text("usage_monthly"), text("this month")]),
                ]),
            )
            .await?;
            while let Some(thing_27) = each_26.next(world).await? {
                let [part_28, part_29] = unpack(world, &thing_27).await?;
                let key = part_28;
                let label = part_29;
                let value = world
                    .call(&key_data, "get", Args::new([key.clone()]))
                    .await?;
                if world
                    .is_true(
                        &call(
                            world,
                            "agent.account_usage:_is_num",
                            Args::new([value.clone()]),
                        )
                        .await?,
                    )
                    .await?
                    && (ordered(
                        world,
                        &call(world, "builtins:float", Args::new([value.clone()])).await?,
                        &Val::Int(0),
                        std::cmp::Ordering::is_gt,
                    )
                    .await?)
                {
                    world
                        .call(
                            &usage_parts,
                            "append",
                            Args::new([{
                                let mut shown_30 = String::new();
                                shown_30.push_str("$");
                                shown_30 += &shown(
                                    world,
                                    &call(world, "builtins:float", Args::new([value.clone()]))
                                        .await?,
                                    ' ',
                                    ".2f",
                                )
                                .await?;
                                shown_30.push_str(" ");
                                shown_30 += &shown(world, &label, ' ', "").await?;
                                Val::from(shown_30)
                            }]),
                        )
                        .await?;
                }
            }
            world
                .call(
                    &details,
                    "append",
                    Args::new([world
                        .call(&text(" • "), "join", Args::new([usage_parts.clone()]))
                        .await?]),
                )
                .await?;
        }
        let token_identity = world
            .look_up("agent.account_usage_cache:_token_identity")
            .await?;
        call(
            world,
            "agent.account_usage:_snapshot",
            Args::new([
                text("openrouter"),
                text("credits_api"),
                windows.clone(),
                details.clone(),
            ])
            .with(
                "identity",
                world
                    .call(
                        &token_identity,
                        "__call__",
                        Args::new([text("openrouter"), token.clone()]),
                    )
                    .await?,
            ),
        )
        .await
    })
}

/// `agent.account_usage:_fetch_openrouter_account_usage.<locals>._data`
fn fetch_openrouter_account_usage_data(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let client = locals.shared("client");
        let headers = locals.shared("headers");
        let normalized = locals.shared("normalized");
        let resp = world
            .call(
                &client.get(),
                "get",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &normalized.get(), ' ', "").await?;
                    shown_1.push_str("/");
                    shown_1 += &shown(world, &path, ' ', "").await?;
                    Val::from(shown_1)
                }])
                .with("headers", headers.get()),
            )
            .await?;
        world
            .call(&resp, "raise_for_status", Args::default())
            .await?;
        Ok({
            let first_2 = world
                .call(
                    &{
                        let first_3 = world.call(&resp, "json", Args::default()).await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([text("data")]),
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                NewDict::default().done()
            }
        })
    })
}

/// `agent.account_usage:_call_plugin_usage_hook`
fn call_plugin_usage_hook(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.shared("profile");
        let base_url = locals.shared("base_url");
        let api_key = locals.shared("api_key");
        let run_bounded_sync = world.look_up("agent.deadline:run_bounded_sync").await?;
        let providerprofile = world.look_up("providers.base:ProviderProfile").await?;
        if !api_key.get().is_none()
            && !(world
                .is_instance(&api_key.get(), &world.name("builtins:str")?)
                .await?)
        {
            if !(world
                .is_true(&call(world, "builtins:callable", Args::new([api_key.get()])).await?)
                .await?)
                || (!matches!(
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            call(world, "builtins:type", Args::new([profile.get()])).await?,
                            text("supports_callable_usage_key"),
                            Val::Bool(false)
                        ])
                    )
                    .await?,
                    Val::Bool(true)
                ))
            {
                return Ok(Val::None);
            }
        }
        if is_same(
            &world
                .get(
                    &call(world, "builtins:type", Args::new([profile.get()])).await?,
                    "fetch_account_usage",
                )
                .await?,
            &world.get(&providerprofile, "fetch_account_usage").await?,
        ) {
            return Ok(Val::None);
        }
        let bounded = world
            .call(
                &run_bounded_sync,
                "__call__",
                Args::new([
                    world.closure(
                        "agent.account_usage:_call_plugin_usage_hook.<locals>.<lambda>",
                        &[],
                        call_plugin_usage_hook_lambda,
                        vec![],
                        &[
                            ("api_key", &api_key),
                            ("base_url", &base_url),
                            ("profile", &profile),
                        ],
                    ),
                    world
                        .look_up("agent.account_usage:PLUGIN_USAGE_HOOK_DEADLINE_S")
                        .await?,
                ])
                .with("label", text("plugin-account-usage")),
            )
            .await?;
        if world
            .is_true(&world.get(&bounded, "timed_out").await?)
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:TimeoutError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("provider usage hook exceeded ");
                        shown_1 += &shown(
                            world,
                            &world
                                .look_up("agent.account_usage:PLUGIN_USAGE_HOOK_DEADLINE_S")
                                .await?,
                            ' ',
                            "g",
                        )
                        .await?;
                        shown_1.push_str("s");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        world.get(&bounded, "value").await
    })
}

/// `agent.account_usage:_call_plugin_usage_hook.<locals>.<lambda>`
fn call_plugin_usage_hook_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let api_key = locals.shared("api_key");
        let base_url = locals.shared("base_url");
        let profile = locals.shared("profile");
        Ok(world
            .call(
                &profile.get(),
                "fetch_account_usage",
                Args::default()
                    .with("base_url", base_url.get())
                    .with("api_key", api_key.get()),
            )
            .await?)
    })
}

/// `agent.account_usage:describe_fetch_error`
fn describe_fetch_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let name = world
            .get(
                &call(world, "builtins:type", Args::new([exc.clone()])).await?,
                "__name__",
            )
            .await?;
        if world
            .is_instance(
                &exc,
                &world
                    .get(
                        &world.look_up("agent.account_usage:httpx").await?,
                        "HTTPStatusError",
                    )
                    .await?,
            )
            .await?
        {
            let code_ = world.get(&exc, "response.status_code").await?;
            return world
                .call(
                    &{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &name, ' ', "").await?;
                        shown_1.push_str(": HTTP ");
                        shown_1 += &shown(world, &code_, ' ', "").await?;
                        shown_1.push_str(" ");
                        shown_1 += &shown(
                            world,
                            &world
                                .call(
                                    &world
                                        .get(
                                            &world.look_up("agent.account_usage:httpx").await?,
                                            "codes",
                                        )
                                        .await?,
                                    "get_reason_phrase",
                                    Args::new([code_.clone()]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_1)
                    },
                    "rstrip",
                    Args::default(),
                )
                .await;
        }
        if world
            .is_instance(
                &exc,
                &world
                    .look_up("agent.account_usage:UsageCredentialUnavailable")
                    .await?,
            )
            .await?
        {
            return call(world, "builtins:str", Args::new([exc.clone()])).await;
        }
        Ok(name.clone())
    })
}

/// `agent.account_usage:fetch_account_usage`
fn fetch_account_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let base_url = locals.take("base_url");
        let api_key = locals.take("api_key");
        let read_only = locals.take("read_only");
        let identity_id = locals.take("identity_id");
        let on_error = locals.take("on_error");
        let attempt = locals.take("_attempt");
        let remember_account_usage = world
            .look_up("agent.account_usage_cache:remember_account_usage")
            .await?;
        let slug = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = provider.clone();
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
        let mut fetcher = if world.is_true(&read_only).await? {
            world
                .call(
                    &world
                        .look_up("agent.account_usage:_READ_ONLY_USAGE_FETCHERS")
                        .await?,
                    "get",
                    Args::new([slug.clone()]),
                )
                .await?
        } else {
            Val::None
        };
        if fetcher.is_none() {
            fetcher = world
                .call(
                    &world.look_up("agent.account_usage:_USAGE_FETCHERS").await?,
                    "get",
                    Args::new([slug.clone()]),
                )
                .await?;
        }
        let time = world.look_up("time").await?;
        let login_id = world.look_up("agent.account_usage_cache:_login_id").await?;
        let token_identity = world
            .look_up("agent.account_usage_cache:_token_identity")
            .await?;
        let started = world.call(&time, "monotonic", Args::default()).await?;
        let mut login_id_2 = Val::None;
        let opaque = Val::Bool(
            !api_key.is_none()
                && !(world
                    .is_instance(&api_key, &world.name("builtins:str")?)
                    .await?),
        );
        if identity_id.is_none() && !world.is_true(&opaque).await? {
            login_id_2 = if world.is_true(&api_key).await? {
                world
                    .call(
                        &token_identity,
                        "__call__",
                        Args::new([
                            slug.clone(),
                            world.call(&api_key, "strip", Args::default()).await?,
                        ]),
                    )
                    .await?
            } else {
                world
                    .call(&login_id, "__call__", Args::new([slug.clone()]))
                    .await?
            };
        }
        let attempt_2 = {
            let first_2 = attempt.clone();
            if world.is_true(&first_2).await? {
                first_2
            } else {
                call(world, "agent.account_usage:_UsageAttempt", Args::default()).await?
            }
        };
        let mut snapshot = Val::None;
        let mut done_3 = block(async {
            if world.is_true(&fetcher).await? {
                if world.is_true(&opaque).await? {
                    return Ok(Flow::Return(Val::None));
                }
                snapshot = world
                    .call(
                        &fetcher,
                        "__call__",
                        Args::new([base_url.clone(), api_key.clone(), attempt_2.clone()]),
                    )
                    .await?;
            } else {
                let get_provider_profile = world.look_up("providers:get_provider_profile").await?;
                let profile = world
                    .call(&get_provider_profile, "__call__", Args::new([slug.clone()]))
                    .await?;
                snapshot = if world.is_true(&profile).await? {
                    call(
                        world,
                        "agent.account_usage:_call_plugin_usage_hook",
                        Args::new([profile.clone(), base_url.clone(), api_key.clone()]),
                    )
                    .await?
                } else {
                    Val::None
                };
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_4.clone());
                done_3 = block(async {
let limited = call(world, "agent.account_usage:_as_rate_limited", Args::new([exc.clone()])).await?;
if !limited.is_none() {
let note_rate_limited = world.look_up("agent.account_usage_cache:note_rate_limited").await?;
if !world.is_true(&opaque).await? {
world.call(&note_rate_limited, "__call__", Args::new([slug.clone(), world.get(&limited, "retry_after_s").await?]).with("identity_id", { let first_6 = identity_id.clone();
if world.is_true(&first_6).await? { first_6 } else { { let first_5 = world.get(&attempt_2, "identity").await?;
if world.is_true(&first_5).await? { first_5 } else { login_id_2.clone() } } } }).with("started_monotonic", started.clone()).with("base_url", { let first_7 = world.get(&attempt_2, "base_url").await?;
if world.is_true(&first_7).await? { first_7 } else { base_url.clone() } })).await?;
}
return Ok(Flow::Return(call(world, "agent.account_usage:_snapshot", Args::new([slug.clone(), slug.clone(), list(vec![]), list(vec![])]).with("unavailable_reason", { let mut shown_8 = String::new();
shown_8.push_str("Rate limited; retry after ");
shown_8 += &shown(world, &call(world, "agent.account_usage:_format_reset", Args::new([world.get(&limited, "reset_at").await?])).await?, ' ', "").await?;
Val::from(shown_8) })).await?));
}
if world.is_true(&world.call(&world.look_up("agent.account_usage:logger").await?, "hasHandlers", Args::default()).await?).await? {
world.call(&world.look_up("agent.account_usage:logger").await?, "log", Args::new([if world.is_instance(&exc, &world.look_up("agent.account_usage:UsageCredentialUnavailable").await?).await? { world.look_up("logging:DEBUG").await? } else { world.look_up("logging:WARNING").await? }, text("Account usage fetch failed for provider %r: %s"), { let first_9 = slug.clone();
if world.is_true(&first_9).await? { first_9 } else { text("<configured>") } }, call(world, "agent.account_usage:describe_fetch_error", Args::new([exc.clone()])).await?])).await?;
}
if !on_error.is_none() {
world.call(&on_error, "__call__", Args::new([exc.clone()])).await?;
}
let policy = call(world, "agent.account_usage:declared_account_usage_policy", Args::new([slug.clone()])).await?;
if world.is_true(&policy).await? && (equal(world, &item(world, &policy, &text("display_mode")).await?, &text("persistent")).await?) && world.is_true(&item(world, &policy, &text("show_unavailable")).await?).await? {
return Ok(Flow::Return(call(world, "agent.account_usage:_snapshot", Args::new([slug.clone(), slug.clone(), list(vec![]), list(vec![])]).with("unavailable_reason", world.look_up("agent.account_usage:UNAVAILABLE_USAGE_TEXT").await?)).await?));
}
return Ok(Flow::Return(Val::None));
}).await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&opaque).await? {
            world
                .call(
                    &remember_account_usage,
                    "__call__",
                    Args::new([provider.clone(), snapshot.clone()])
                        .with("identity_id", identity_id.clone())
                        .with("base_url", {
                            let first_10 = world.get(&attempt_2, "base_url").await?;
                            if world.is_true(&first_10).await? {
                                first_10
                            } else {
                                base_url.clone()
                            }
                        })
                        .with("started_monotonic", started.clone())
                        .with("login_id", {
                            let first_11 = world.get(&attempt_2, "identity").await?;
                            if world.is_true(&first_11).await? {
                                first_11
                            } else {
                                login_id_2.clone()
                            }
                        }),
                )
                .await?;
        }
        Ok(snapshot.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.account_usage:_utc_now", utc_now),
    code!(
        "agent.account_usage:AccountUsageRateLimited.__init__",
        account_usage_rate_limited_init
    ),
    code!("agent.account_usage:_as_rate_limited", as_rate_limited),
    code!(
        "agent.account_usage:AccountUsageSnapshot.available",
        account_usage_snapshot_available
    ),
    code!("agent.account_usage:_snapshot", snapshot),
    code!("agent.account_usage:_title_case_slug", title_case_slug),
    code!("agent.account_usage:_parse_dt", parse_dt),
    code!("agent.account_usage:_format_reset", format_reset),
    code!("agent.account_usage:_reset_phrase", reset_phrase),
    code!("agent.account_usage:_policy_percent", policy_percent),
    code!(
        "agent.account_usage:normalize_account_usage_policy",
        normalize_account_usage_policy
    ),
    code!(
        "agent.account_usage:declared_account_usage_policy",
        declared_account_usage_policy
    ),
    code!(
        "agent.account_usage:account_usage_policy",
        account_usage_policy
    ),
    code!(
        "agent.account_usage:render_account_usage_lines",
        render_account_usage_lines
    ),
    code!("agent.account_usage:_persistent_number", persistent_number),
    code!(
        "agent.account_usage:_render_persistent_usage_lines",
        render_persistent_usage_lines
    ),
    code!("agent.account_usage:valid_model_shares", valid_model_shares),
    code!(
        "agent.account_usage:account_limit_lines",
        account_limit_lines
    ),
    code!(
        "agent.account_usage:_render_usage_window_lines",
        render_usage_window_lines
    ),
    code!("agent.account_usage:_is_num", is_num),
    code!(
        "agent.account_usage:_codex_backend_urls",
        codex_backend_urls
    ),
    code!(
        "agent.account_usage:UsageCredentialUnavailable.__init__",
        usage_credential_unavailable_init
    ),
    code!(
        "agent.account_usage:_resolve_codex_usage_credentials",
        resolve_codex_usage_credentials
    ),
    code!(
        "agent.account_usage:_codex_banked_resets",
        codex_banked_resets
    ),
    code!("agent.account_usage:_codex_headers", codex_headers),
    code!("agent.account_usage:_get_json", get_json),
    code!("agent.account_usage:_usage_windows", usage_windows),
    code!(
        "agent.account_usage:_codex_window_labels",
        codex_window_labels
    ),
    code!("agent.account_usage:_plural", plural),
    code!(
        "agent.account_usage:_fetch_codex_account_usage",
        fetch_codex_account_usage
    ),
    code!(
        "agent.account_usage:_fetch_codex_account_usage_read_only",
        fetch_codex_account_usage_read_only
    ),
    code!(
        "agent.account_usage:_fetch_codex_account_usage_impl",
        fetch_codex_account_usage_impl
    ),
    code!(
        "agent.account_usage:_codex_snapshot_identity",
        codex_snapshot_identity
    ),
    code!(
        "agent.account_usage:CodexResetRedeemResult.redeemed",
        codex_reset_redeem_result_redeemed
    ),
    code!("agent.account_usage:_unavailable", unavailable),
    code!("agent.account_usage:_codex_reset_guard", codex_reset_guard),
    code!(
        "agent.account_usage:_codex_reset_outcome",
        codex_reset_outcome
    ),
    code!(
        "agent.account_usage:redeem_codex_reset_credit",
        redeem_codex_reset_credit
    ),
    code!(
        "agent.account_usage:_get_anthropic_usage_payload",
        get_anthropic_usage_payload
    ),
    code!(
        "agent.account_usage:_load_anthropic_pool",
        load_anthropic_pool
    ),
    code!(
        "agent.account_usage:_refresh_anthropic_usage_token",
        refresh_anthropic_usage_token
    ),
    code!("agent.account_usage:_UsageAttempt.bind", usage_attempt_bind),
    code!(
        "agent.account_usage:_UsageAttempt.anthropic_payload",
        usage_attempt_anthropic_payload
    ),
    code!(
        "agent.account_usage:_fetch_anthropic_account_usage",
        fetch_anthropic_account_usage
    ),
    code!(
        "agent.account_usage:_fetch_openrouter_account_usage",
        fetch_openrouter_account_usage
    ),
    code!(
        "agent.account_usage:_call_plugin_usage_hook",
        call_plugin_usage_hook
    ),
    code!(
        "agent.account_usage:describe_fetch_error",
        describe_fetch_error
    ),
    code!(
        "agent.account_usage:fetch_account_usage",
        fetch_account_usage
    ),
];
