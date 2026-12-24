//! `agent.retry_utils` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.retry_utils:parse_retry_after_seconds`
fn parse_retry_after_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value_or_headers = locals.take("value_or_headers");
        let mut raw = value_or_headers.clone();
        if !raw.is_none()
            && !(world
                .is_instance(
                    &raw,
                    &Val::tuple([
                        world.name("builtins:str")?,
                        world.name("builtins:int")?,
                        world.name("builtins:float")?,
                    ]),
                )
                .await?)
        {
            let getter = call(
                world,
                "builtins:getattr",
                Args::new([raw.clone(), text("get"), Val::None]),
            )
            .await?;
            if !(world
                .is_true(&call(world, "builtins:callable", Args::new([getter.clone()])).await?)
                .await?)
            {
                return Ok(Val::None);
            }
            let mut done_1 = block(async {
                raw = world
                    .call(&getter, "__call__", Args::new([text("Retry-After")]))
                    .await?;
                if raw.is_none() {
                    raw = world
                        .call(&getter, "__call__", Args::new([text("retry-after")]))
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        }
        if raw.is_none()
            || world
                .is_instance(&raw, &world.name("builtins:bool")?)
                .await?
        {
            return Ok(Val::None);
        }
        let mut seconds = Val::None;
        let mut done_3 = block(async {
            seconds = call(world, "builtins:float", Args::new([raw.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:OverflowError")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            } else if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_3 = block(async {
                    let instant = if world
                        .is_instance(&raw, &world.name("builtins:str")?)
                        .await?
                    {
                        call(
                            world,
                            "agent.retry_utils:http_date_timestamp",
                            Args::new([raw.clone()]),
                        )
                        .await?
                    } else {
                        Val::None
                    };
                    return Ok(Flow::Return(if !instant.is_none() {
                        call(
                            world,
                            "builtins:max",
                            Args::new([
                                Val::Float(0.0),
                                op(
                                    world,
                                    Op::Sub,
                                    &instant,
                                    &call(world, "time:time", Args::default()).await?,
                                )
                                .await?,
                            ]),
                        )
                        .await?
                    } else {
                        Val::None
                    }));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(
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
                Val::None
            },
        )
    })
}

/// `agent.retry_utils:http_date_timestamp`
fn http_date_timestamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let mut when = Val::None;
        let mut done_1 = block(async {
            when = call(
                world,
                "agent.retry_utils:parsedate_to_datetime",
                Args::new([world.call(&text_, "strip", Args::default()).await?]),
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
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:OverflowError")?,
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
        if when.is_none() {
            return Ok(Val::None);
        }
        if world.get(&when, "tzinfo").await?.is_none() {
            when = world
                .call(
                    &when,
                    "replace",
                    Args::default().with("tzinfo", world.look_up("agent.retry_utils:UTC").await?),
                )
                .await?;
        }
        world
            .call(
                &op(
                    world,
                    Op::Sub,
                    &when,
                    &call(
                        world,
                        "agent.retry_utils:datetime",
                        Args::new([Val::Int(1970), Val::Int(1), Val::Int(1)])
                            .with("tzinfo", world.look_up("agent.retry_utils:UTC").await?),
                    )
                    .await?,
                )
                .await?,
                "total_seconds",
                Args::default(),
            )
            .await
    })
}

/// `agent.retry_utils:_quota_reset_seconds`
fn quota_reset_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        let value = call(
            world,
            "builtins:float",
            Args::new([world.call(&m, "group", Args::new([Val::Int(1)])).await?]),
        )
        .await?;
        Ok(
            if equal(
                world,
                &world
                    .call(
                        &world.call(&m, "group", Args::new([Val::Int(2)])).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &text("ms"),
            )
            .await?
            {
                op(world, Op::Div, &value, &Val::Float(1000.0)).await?
            } else {
                value.clone()
            },
        )
    })
}

/// `agent.retry_utils:_resets_in_seconds`
fn resets_in_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:any",
                    Args::new([world.call(&m, "groups", Args::default()).await?]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let [part_5, part_6, part_7, part_8, part_9] = unpack(
            world,
            &world
                .iterator(&list({
                    let mut all_1 = Vec::new();
                    let mut each_2 =
                        Each::of(world, &world.call(&m, "groups", Args::default()).await?).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let g = thing_3;
                        all_1.push(
                            call(
                                world,
                                "builtins:float",
                                Args::new([{
                                    let first_4 = g.clone();
                                    if world.is_true(&first_4).await? {
                                        first_4
                                    } else {
                                        Val::Int(0)
                                    }
                                }]),
                            )
                            .await?,
                        );
                    }
                    all_1
                }))
                .await?,
        )
        .await?;
        let days = part_5;
        let hours = part_6;
        let minutes = part_7;
        let seconds = part_8;
        let millis = part_9;
        op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &op(world, Op::Mul, &days, &Val::Int(86_400)).await?,
                        &op(world, Op::Mul, &hours, &Val::Int(3600)).await?,
                    )
                    .await?,
                    &op(world, Op::Mul, &minutes, &Val::Int(60)).await?,
                )
                .await?,
                &seconds,
            )
            .await?,
            &op(world, Op::Div, &millis, &Val::Float(1000.0)).await?,
        )
        .await
    })
}

/// `agent.retry_utils:_resets_at_seconds`
fn resets_at_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        let [part_1, part_2, part_3, part_4, part_5] =
            unpack(world, &world.call(&m, "groups", Args::default()).await?).await?;
        let iso = part_1;
        let hour = part_2;
        let minute = part_3;
        let meridiem = part_4;
        let utc = part_5;
        let now = world
            .call(
                &world.look_up("agent.retry_utils:datetime").await?,
                "now",
                Args::new([world.look_up("agent.retry_utils:UTC").await?]),
            )
            .await?;
        let mut when = Val::None;
        if world.is_true(&iso).await? {
            let mut done_6 = block(async {
                when = world
                    .call(
                        &world.look_up("agent.retry_utils:datetime").await?,
                        "fromisoformat",
                        Args::new([world
                            .call(
                                &world.call(&iso, "upper", Args::default()).await?,
                                "replace",
                                Args::new([text(" "), text("T")]),
                            )
                            .await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:ValueError")?).await? {
                    done_6 = block(async {
                        return Ok(Flow::Return(Val::None));
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            when = if world.is_true(&world.get(&when, "tzinfo").await?).await? {
                when.clone()
            } else {
                world.call(&when, "astimezone", Args::default()).await?
            };
            return call(
                world,
                "builtins:max",
                Args::new([
                    Val::Float(0.0),
                    world
                        .call(
                            &op(world, Op::Sub, &when, &now).await?,
                            "total_seconds",
                            Args::default(),
                        )
                        .await?,
                ]),
            )
            .await;
        }
        if minute.is_none() && meridiem.is_none() {
            return Ok(Val::None);
        }
        let mut hour_value = call(world, "builtins:int", Args::new([hour.clone()])).await?;
        if world.is_true(&meridiem).await? {
            if !('compare: {
                let side_10 = Val::Int(1);
                let side_8 = hour_value.clone();
                if !(ordered(world, &side_10, &side_8, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_9 = Val::Int(12);
                if !(ordered(world, &side_8, &side_9, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            }) {
                return Ok(Val::None);
            }
            hour_value = op(
                world,
                Op::Add,
                &op(world, Op::Mod, &hour_value, &Val::Int(12)).await?,
                &if world
                    .is_true(
                        &world
                            .call(
                                &world.call(&meridiem, "lower", Args::default()).await?,
                                "startswith",
                                Args::new([text("p")]),
                            )
                            .await?,
                    )
                    .await?
                {
                    Val::Int(12)
                } else {
                    Val::Int(0)
                },
            )
            .await?;
        }
        if (ordered(world, &hour_value, &Val::Int(23), std::cmp::Ordering::is_gt).await?)
            || (ordered(
                world,
                &call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_11 = minute.clone();
                        if world.is_true(&first_11).await? {
                            first_11
                        } else {
                            Val::Int(0)
                        }
                    }]),
                )
                .await?,
                &Val::Int(59),
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let local_now = if world.is_true(&utc).await? {
            now.clone()
        } else {
            world.call(&now, "astimezone", Args::default()).await?
        };
        when = world
            .call(
                &local_now,
                "replace",
                Args::default()
                    .with("hour", hour_value.clone())
                    .with(
                        "minute",
                        call(
                            world,
                            "builtins:int",
                            Args::new([{
                                let first_12 = minute.clone();
                                if world.is_true(&first_12).await? {
                                    first_12
                                } else {
                                    Val::Int(0)
                                }
                            }]),
                        )
                        .await?,
                    )
                    .with("second", Val::Int(0))
                    .with("microsecond", Val::Int(0)),
            )
            .await?;
        if ordered(world, &when, &local_now, std::cmp::Ordering::is_le).await? {
            when = change(
                world,
                Op::Add,
                &when,
                &call(
                    world,
                    "agent.retry_utils:timedelta",
                    Args::default().with("days", Val::Int(1)),
                )
                .await?,
            )
            .await?;
        }
        world
            .call(
                &op(world, Op::Sub, &when, &local_now).await?,
                "total_seconds",
                Args::default(),
            )
            .await
    })
}

/// `agent.retry_utils:<lambda>:149`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        Ok(call(
            world,
            "builtins:float",
            Args::new([world.call(&m, "group", Args::new([Val::Int(1)])).await?]),
        )
        .await?)
    })
}

/// `agent.retry_utils:<lambda>:150`
fn lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        Ok(call(
            world,
            "builtins:float",
            Args::new([world.call(&m, "group", Args::new([Val::Int(2)])).await?]),
        )
        .await?)
    })
}

/// `agent.retry_utils:format_reset_window`
fn format_reset_window(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut seconds = locals.take("seconds");
        seconds = call(world, "builtins:int", Args::new([seconds.clone()])).await?;
        Ok(
            if ordered(world, &seconds, &Val::Int(3600), std::cmp::Ordering::is_ge).await? {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("~");
                    shown_1 += &shown(
                        world,
                        &negative(
                            world,
                            &op(
                                world,
                                Op::Floor,
                                &negative(world, &seconds).await?,
                                &Val::Int(3600),
                            )
                            .await?,
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str("h");
                    Val::from(shown_1)
                }
            } else {
                {
                    let mut shown_2 = String::new();
                    shown_2.push_str("~");
                    shown_2 += &shown(
                        world,
                        &negative(
                            world,
                            &op(
                                world,
                                Op::Floor,
                                &negative(world, &seconds).await?,
                                &Val::Int(60),
                            )
                            .await?,
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_2.push_str(" min");
                    Val::from(shown_2)
                }
            },
        )
    })
}

/// `agent.retry_utils:reset_delay_from_message`
fn reset_delay_from_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        if !world.is_true(&message).await? {
            return Ok(Val::None);
        }
        let mut m = Val::None;
        let mut seconds = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("agent.retry_utils:RETRY_DELAY_PATTERNS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let pattern = part_3;
            let to_seconds = part_4;
            let mut each_5 = Each::of(
                world,
                &world
                    .call(&pattern, "finditer", Args::new([message.clone()]))
                    .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                m = thing_6;
                if (!{
                    seconds = world
                        .call(&to_seconds, "__call__", Args::new([m.clone()]))
                        .await?;
                    seconds.clone()
                }
                .is_none())
                    && world
                        .is_true(&call(world, "math:isfinite", Args::new([seconds.clone()])).await?)
                        .await?
                {
                    return Ok(seconds.clone());
                }
            }
        }
        Ok(Val::None)
    })
}

/// `agent.retry_utils:jittered_backoff`
fn jittered_backoff(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let attempt = locals.take("attempt");
        let base_delay = locals.take("base_delay");
        let max_delay = locals.take("max_delay");
        let jitter_ratio = locals.take("jitter_ratio");
        let mut tick = Val::None;
        let scope_1 = world.look_up("agent.retry_utils:_jitter_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            put_global(
                world,
                "agent.retry_utils",
                "_jitter_counter",
                change(
                    world,
                    Op::Add,
                    &world.look_up("agent.retry_utils:_jitter_counter").await?,
                    &Val::Int(1),
                )
                .await?,
            )
            .await?;
            tick = world.look_up("agent.retry_utils:_jitter_counter").await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let exponent = call(
            world,
            "builtins:max",
            Args::new([
                Val::Int(0),
                op(world, Op::Sub, &attempt, &Val::Int(1)).await?,
            ]),
        )
        .await?;
        let delay = if (ordered(world, &exponent, &Val::Int(63), std::cmp::Ordering::is_ge).await?)
            || (ordered(world, &base_delay, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            max_delay.clone()
        } else {
            call(
                world,
                "builtins:min",
                Args::new([
                    op(
                        world,
                        Op::Mul,
                        &base_delay,
                        &op(world, Op::Pow, &Val::Int(2), &exponent).await?,
                    )
                    .await?,
                    max_delay.clone(),
                ]),
            )
            .await?
        };
        let seed = op(
            world,
            Op::And,
            &op(
                world,
                Op::Xor,
                &call(world, "time:time_ns", Args::default()).await?,
                &op(world, Op::Mul, &tick, &Val::Int(2_654_435_769)).await?,
            )
            .await?,
            &Val::Int(4_294_967_295),
        )
        .await?;
        op(
            world,
            Op::Add,
            &delay,
            &world
                .call(
                    &call(world, "random:Random", Args::new([seed.clone()])).await?,
                    "uniform",
                    Args::new([
                        Val::Int(0),
                        op(world, Op::Mul, &jitter_ratio, &delay).await?,
                    ]),
                )
                .await?,
        )
        .await
    })
}

/// `agent.retry_utils:_error_text`
fn error_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        let parts = list(vec![
            error.clone(),
            call(
                world,
                "builtins:getattr",
                Args::new([error.clone(), text("message"), Val::None]),
            )
            .await?,
            call(
                world,
                "builtins:getattr",
                Args::new([error.clone(), text("body"), Val::None]),
            )
            .await?,
            call(
                world,
                "builtins:getattr",
                Args::new([error.clone(), text("response"), Val::None]),
            )
            .await?,
        ]);
        world
            .call(
                &world
                    .call(
                        &text(" "),
                        "join",
                        Args::new([list({
                            let mut all_1 = Vec::new();
                            let mut each_2 = Each::of(world, &parts).await?;
                            while let Some(thing_3) = each_2.next(world).await? {
                                let part = thing_3;
                                if !!part.is_none() {
                                    continue;
                                }
                                all_1.push(
                                    call(world, "builtins:str", Args::new([part.clone()])).await?,
                                );
                            }
                            all_1
                        })]),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await
    })
}

/// `agent.retry_utils:is_zai_coding_overload_error`
fn is_zai_coding_overload_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let model = locals.take("model");
        let error = locals.take("error");
        let text_ = call(
            world,
            "agent.retry_utils:_error_text",
            Args::new([error.clone()]),
        )
        .await?;
        Ok({
            let first_5 = Val::Bool(
                equal(
                    world,
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([error.clone(), text("status_code"), Val::None]),
                    )
                    .await?,
                    &Val::Int(429),
                )
                .await?,
            );
            if world.is_true(&first_5).await? {
                {
                    let first_3 = Val::Bool(
                        contains(
                            world,
                            &world
                                .call(
                                    &{
                                        let first_4 = base_url.clone();
                                        if world.is_true(&first_4).await? {
                                            first_4
                                        } else {
                                            text("")
                                        }
                                    },
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                            &text("api.z.ai/api/coding/paas/v4"),
                        )
                        .await?,
                    );
                    if world.is_true(&first_3).await? {
                        {
                            let first_1 = Val::Bool(
                                contains(
                                    world,
                                    &world
                                        .call(
                                            &{
                                                let first_2 = model.clone();
                                                if world.is_true(&first_2).await? {
                                                    first_2
                                                } else {
                                                    text("")
                                                }
                                            },
                                            "lower",
                                            Args::default(),
                                        )
                                        .await?,
                                    &text("glm-5.2"),
                                )
                                .await?,
                            );
                            if world.is_true(&first_1).await? {
                                Val::Bool(
                                    (contains(world, &text_, &text("1305")).await?)
                                        || (contains(
                                            world,
                                            &text_,
                                            &text("temporarily overloaded"),
                                        )
                                        .await?),
                                )
                            } else {
                                first_1
                            }
                        }
                    } else {
                        first_3
                    }
                }
            } else {
                first_5
            }
        })
    })
}

/// `agent.retry_utils:adaptive_rate_limit_backoff`
fn adaptive_rate_limit_backoff(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let attempt = locals.take("attempt");
        let base_url = locals.take("base_url");
        let model = locals.take("model");
        let error = locals.take("error");
        let default_wait = locals.take("default_wait");
        let short_attempts = locals.take("short_attempts");
        if !(world
            .is_true(
                &call(
                    world,
                    "agent.retry_utils:is_zai_coding_overload_error",
                    Args::default()
                        .with("base_url", base_url.clone())
                        .with("model", model.clone())
                        .with("error", error.clone()),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::tuple([default_wait.clone(), Val::None]));
        }
        if ordered(world, &attempt, &short_attempts, std::cmp::Ordering::is_le).await? {
            return Ok(Val::tuple([
                default_wait.clone(),
                text("zai_coding_overload_short"),
            ]));
        }
        let idx = call(
            world,
            "builtins:min",
            Args::new([
                op(
                    world,
                    Op::Sub,
                    &op(world, Op::Sub, &attempt, &short_attempts).await?,
                    &Val::Int(1),
                )
                .await?,
                op(
                    world,
                    Op::Sub,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world
                            .look_up("agent.retry_utils:_ZAI_CODING_OVERLOAD_LONG_BACKOFF")
                            .await?]),
                    )
                    .await?,
                    &Val::Int(1),
                )
                .await?,
            ]),
        )
        .await?;
        let base_delay = item(
            world,
            &world
                .look_up("agent.retry_utils:_ZAI_CODING_OVERLOAD_LONG_BACKOFF")
                .await?,
            &idx,
        )
        .await?;
        Ok(Val::tuple([
            call(
                world,
                "agent.retry_utils:jittered_backoff",
                Args::new([Val::Int(1)])
                    .with("base_delay", base_delay.clone())
                    .with("max_delay", base_delay.clone())
                    .with("jitter_ratio", Val::Float(0.2)),
            )
            .await?,
            text("zai_coding_overload_long"),
        ]))
    })
}

/// `agent.retry_utils:zai_coding_overload_retry_ceiling`
fn zai_coding_overload_retry_ceiling(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let short_attempts = locals.take("short_attempts");
        op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &short_attempts,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world
                        .look_up("agent.retry_utils:_ZAI_CODING_OVERLOAD_LONG_BACKOFF")
                        .await?]),
                )
                .await?,
            )
            .await?,
            &Val::Int(1),
        )
        .await
    })
}

/// `agent.retry_utils:_from_cause_chain`
fn from_cause_chain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        let pick = locals.take("pick");
        let default = locals.take("default");
        let mut current = error.clone();
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([Val::Int(5)])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _unused = thing_2;
            let found = world
                .call(&pick, "__call__", Args::new([current.clone()]))
                .await?;
            if !found.is_none() {
                return Ok(found.clone());
            }
            let cause = {
                let first_3 = call(
                    world,
                    "builtins:getattr",
                    Args::new([current.clone(), text("__cause__"), Val::None]),
                )
                .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([current.clone(), text("__context__"), Val::None]),
                    )
                    .await?
                }
            };
            if cause.is_none() || (is_same(&cause, &current)) {
                break;
            }
            current = cause.clone();
        }
        Ok(default.clone())
    })
}

/// `agent.retry_utils:_status_of`
fn status_of(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let mut code_ = call(
            world,
            "builtins:getattr",
            Args::new([exc.clone(), text("status_code"), Val::None]),
        )
        .await?;
        if world
            .is_instance(&code_, &world.name("builtins:int")?)
            .await?
        {
            return Ok(code_.clone());
        }
        code_ = call(
            world,
            "builtins:getattr",
            Args::new([exc.clone(), text("status"), Val::None]),
        )
        .await?;
        if world
            .is_instance(&code_, &world.name("builtins:int")?)
            .await?
            && ('compare: {
                let side_3 = Val::Int(100);
                let side_1 = code_.clone();
                if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_2 = Val::Int(600);
                if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_lt).await?) {
                    break 'compare false;
                }
                true
            })
        {
            return Ok(code_.clone());
        }
        let response = call(
            world,
            "builtins:getattr",
            Args::new([exc.clone(), text("response"), Val::None]),
        )
        .await?;
        let meta = if world
            .is_instance(&response, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&response, "get", Args::new([text("ResponseMetadata")]))
                .await?
        } else {
            Val::None
        };
        code_ = if world
            .is_instance(&meta, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&meta, "get", Args::new([text("HTTPStatusCode")]))
                .await?
        } else {
            call(
                world,
                "builtins:getattr",
                Args::new([response.clone(), text("status_code"), Val::None]),
            )
            .await?
        };
        Ok(
            if world
                .is_instance(&code_, &world.name("builtins:int")?)
                .await?
                && !(world
                    .is_instance(&code_, &world.name("builtins:bool")?)
                    .await?)
                && ('compare: {
                    let side_6 = Val::Int(100);
                    let side_4 = code_.clone();
                    if !(ordered(world, &side_6, &side_4, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    let side_5 = Val::Int(600);
                    if !(ordered(world, &side_4, &side_5, std::cmp::Ordering::is_lt).await?) {
                        break 'compare false;
                    }
                    true
                })
            {
                code_.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `agent.retry_utils:provider_error_source`
fn provider_error_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.shared("error");
        let explicit_only = locals.shared("explicit_only");
        let pick = world.closure(
            "agent.retry_utils:provider_error_source.<locals>.pick",
            &[],
            provider_error_source_pick,
            vec![Param {
                name: "exc",
                kind: "",
                default: None,
            }],
            &[("error", &error), ("explicit_only", &explicit_only)],
        );
        call(
            world,
            "agent.retry_utils:_from_cause_chain",
            Args::new([error.get(), pick.clone(), error.get()]),
        )
        .await
    })
}

/// `agent.retry_utils:provider_error_source.<locals>.pick`
fn provider_error_source_pick(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let error = locals.shared("error");
        let explicit_only = locals.shared("explicit_only");
        if (!call(
            world,
            "agent.retry_utils:_status_of",
            Args::new([exc.clone()]),
        )
        .await?
        .is_none())
            || (!call(
                world,
                "builtins:getattr",
                Args::new([exc.clone(), text("response"), Val::None]),
            )
            .await?
            .is_none())
            || (!call(
                world,
                "builtins:getattr",
                Args::new([exc.clone(), text("body"), Val::None]),
            )
            .await?
            .is_none())
        {
            return Ok(exc.clone());
        }
        if (world.is_true(&explicit_only.get()).await?
            || world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([exc.clone(), text("__suppress_context__"), Val::Bool(false)]),
                    )
                    .await?,
                )
                .await?)
            && (call(
                world,
                "builtins:getattr",
                Args::new([exc.clone(), text("__cause__"), Val::None]),
            )
            .await?
            .is_none())
        {
            return Ok(error.get());
        }
        Ok(Val::None)
    })
}

/// `agent.retry_utils:retry_error_source`
fn retry_error_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        let source = call(
            world,
            "agent.retry_utils:provider_error_source",
            Args::new([error.clone()]).with("explicit_only", Val::Bool(true)),
        )
        .await?;
        Ok(
            if equal(
                world,
                &call(
                    world,
                    "agent.retry_utils:_status_of",
                    Args::new([source.clone()]),
                )
                .await?,
                &Val::Int(429),
            )
            .await?
            {
                source.clone()
            } else {
                error.clone()
            },
        )
    })
}

/// `agent.retry_utils:reset_envelope`
fn reset_envelope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        let body = locals.take("body");
        if !(world
            .is_instance(
                &body,
                &Val::tuple([world.name("builtins:dict")?, world.name("builtins:str")?]),
            )
            .await?)
            || (!equal(
                world,
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([error.clone(), text("status_code"), Val::None]),
                )
                .await?,
                &Val::Int(429),
            )
            .await?)
        {
            return Ok(body.clone());
        }
        let response = call(
            world,
            "builtins:getattr",
            Args::new([error.clone(), text("response"), Val::None]),
        )
        .await?;
        if !equal(
            world,
            &call(
                world,
                "builtins:getattr",
                Args::new([response.clone(), text("status_code"), Val::None]),
            )
            .await?,
            &Val::Int(429),
        )
        .await?
        {
            return Ok(body.clone());
        }
        let mut done_1 = block(async {
            let content = call(
                world,
                "builtins:getattr",
                Args::new([response.clone(), text("content"), Val::None]),
            )
            .await?;
            if !(world
                .is_instance(
                    &content,
                    &Val::tuple([world.name("builtins:bytes")?, world.name("builtins:str")?]),
                )
                .await?)
                || (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([content.clone()])).await?,
                    &Val::Int(65_536),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                return Ok(Flow::Return(body.clone()));
            }
            let envelope = call(world, "json:loads", Args::new([content.clone()])).await?;
            let keys = Val::tuple([
                text("retry_after"),
                text("reset_at"),
                text("resets_at"),
                text("resets_in_seconds"),
            ]);
            if world
                .is_instance(&envelope, &world.name("builtins:dict")?)
                .await?
                && (equal(
                    world,
                    &world
                        .call(&envelope, "get", Args::new([text("error")]))
                        .await?,
                    &body,
                )
                .await?)
            {
                let siblings = {
                    let new_2 = NewDict::default();
                    let mut each_3 = Each::of(world, &keys).await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let k = thing_4;
                        if !(contains(world, &envelope, &k).await?) {
                            continue;
                        }
                        new_2.put(k.clone(), item(world, &envelope, &k).await?);
                    }
                    new_2.done()
                };
                if world.is_true(&siblings).await? {
                    return Ok(Flow::Return({
                        let new_5 = NewDict::default();
                        new_5.put(text("error"), body.clone());
                        new_5.all(&siblings, world).await?;
                        new_5.done()
                    }));
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:RecursionError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(body.clone()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(body.clone())
    })
}

/// `agent.retry_utils:provider_retry_after_seconds`
fn provider_retry_after_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut error = locals.take("error");
        error = call(
            world,
            "agent.retry_utils:retry_error_source",
            Args::new([error.clone()]),
        )
        .await?;
        let mut value = call(
            world,
            "agent.retry_utils:parse_retry_after_seconds",
            Args::new([call(
                world,
                "builtins:getattr",
                Args::new([
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([error.clone(), text("response"), Val::None]),
                    )
                    .await?,
                    text("headers"),
                    Val::None,
                ]),
            )
            .await?]),
        )
        .await?;
        if !world.is_true(&value).await? {
            let body = call(
                world,
                "agent.retry_utils:reset_envelope",
                Args::new([
                    error.clone(),
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([error.clone(), text("body"), Val::None]),
                    )
                    .await?,
                ]),
            )
            .await?;
            if world
                .is_instance(&body, &world.name("builtins:dict")?)
                .await?
            {
                let nested = world.call(&body, "get", Args::new([text("error")])).await?;
                value = call(
                    world,
                    "agent.retry_utils:parse_retry_after_seconds",
                    Args::new([world
                        .call(
                            &if world
                                .is_instance(&nested, &world.name("builtins:dict")?)
                                .await?
                            {
                                nested.clone()
                            } else {
                                body.clone()
                            },
                            "get",
                            Args::new([text("retry_after")]),
                        )
                        .await?]),
                )
                .await?;
                if !world.is_true(&value).await?
                    && world
                        .is_instance(&nested, &world.name("builtins:dict")?)
                        .await?
                {
                    value = call(
                        world,
                        "agent.retry_utils:parse_retry_after_seconds",
                        Args::new([world
                            .call(&body, "get", Args::new([text("retry_after")]))
                            .await?]),
                    )
                    .await?;
                }
            }
        }
        Ok(
            if !value.is_none()
                && (ordered(world, &value, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            {
                value.clone()
            } else {
                Val::None
            },
        )
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.retry_utils:parse_retry_after_seconds",
        parse_retry_after_seconds
    ),
    code!("agent.retry_utils:http_date_timestamp", http_date_timestamp),
    code!(
        "agent.retry_utils:_quota_reset_seconds",
        quota_reset_seconds
    ),
    code!("agent.retry_utils:_resets_in_seconds", resets_in_seconds),
    code!("agent.retry_utils:_resets_at_seconds", resets_at_seconds),
    code!("agent.retry_utils:<lambda>:149", lambda),
    code!("agent.retry_utils:<lambda>:150", lambda_2),
    code!("agent.retry_utils:format_reset_window", format_reset_window),
    code!(
        "agent.retry_utils:reset_delay_from_message",
        reset_delay_from_message
    ),
    code!("agent.retry_utils:jittered_backoff", jittered_backoff),
    code!("agent.retry_utils:_error_text", error_text),
    code!(
        "agent.retry_utils:is_zai_coding_overload_error",
        is_zai_coding_overload_error
    ),
    code!(
        "agent.retry_utils:adaptive_rate_limit_backoff",
        adaptive_rate_limit_backoff
    ),
    code!(
        "agent.retry_utils:zai_coding_overload_retry_ceiling",
        zai_coding_overload_retry_ceiling
    ),
    code!("agent.retry_utils:_from_cause_chain", from_cause_chain),
    code!("agent.retry_utils:_status_of", status_of),
    code!(
        "agent.retry_utils:provider_error_source",
        provider_error_source
    ),
    code!("agent.retry_utils:retry_error_source", retry_error_source),
    code!("agent.retry_utils:reset_envelope", reset_envelope),
    code!(
        "agent.retry_utils:provider_retry_after_seconds",
        provider_retry_after_seconds
    ),
];
