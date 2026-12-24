//! `cron.blueprint_catalog` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.blueprint_catalog:BlueprintSlot.__post_init__`
fn blueprint_slot_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !contains(
            world,
            &world.look_up("cron.blueprint_catalog:_SLOT_TYPES").await?,
            &world.get(&this, "type").await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("unknown slot type ");
                        shown_1 += &shown(world, &world.get(&this, "type").await?, 'r', "").await?;
                        shown_1.push_str(" (slot ");
                        shown_1 += &shown(world, &world.get(&this, "name").await?, ' ', "").await?;
                        shown_1.push_str(")");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `cron.blueprint_catalog:<lambda>:94`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default = locals.take("default");
        Ok(call(
            world,
            "cron.blueprint_catalog:BlueprintSlot",
            Args::default()
                .with("name", text("time"))
                .with("type", text("time"))
                .with("label", text("What time?"))
                .with("default", default.clone())
                .with("help", text("24h local time, e.g. 08:00")),
        )
        .await?)
    })
}

/// `cron.blueprint_catalog:list_blueprints`
fn list_blueprints(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plugin_blueprints = world
            .look_up("cron.blueprint_plugins:plugin_blueprints")
            .await?;
        Ok(list({
            let mut all_1 = Vec::new();
            all_1.extend(
                world
                    .items(&world.look_up("cron.blueprint_catalog:CATALOG").await?)
                    .await?,
            );
            all_1.extend(
                world
                    .items(
                        &world
                            .call(&plugin_blueprints, "__call__", Args::default())
                            .await?,
                    )
                    .await?,
            );
            all_1
        }))
    })
}

/// `cron.blueprint_catalog:_slot`
fn slot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let blueprint = locals.take("blueprint");
        let names = locals.take("names");
        let type_ = locals.take("type");
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(world, &world.get(&blueprint, "slots").await?).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let s = thing_4;
                if !((contains(world, &names, &world.get(&s, "name").await?).await?)
                    || (world.is_true(&type_).await?
                        && (equal(world, &world.get(&s, "type").await?, &type_).await?)))
                {
                    continue;
                }
                found_1 = Some(s.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        })
    })
}

/// `cron.blueprint_catalog:_slot_default`
fn slot_default(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let blueprint = locals.take("blueprint");
        let names = locals.take("names");
        let slot = call(
            world,
            "cron.blueprint_catalog:_slot",
            Args::new([blueprint.clone()]).all(&names, world).await?,
        )
        .await?;
        Ok(if world.is_true(&slot).await? {
            world.get(&slot, "default").await?
        } else {
            Val::None
        })
    })
}

/// `cron.blueprint_catalog:_humanize_schedule`
fn humanize_schedule(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let blueprint = locals.take("blueprint");
        let sched = world.get(&blueprint, "schedule_template").await?;
        let mut every = Val::None;
        if world
            .is_true(
                &world
                    .call(&sched, "startswith", Args::new([text("*/")]))
                    .await?,
            )
            .await?
        {
            every = {
                let first_1 = call(
                    world,
                    "cron.blueprint_catalog:_slot_default",
                    Args::new([blueprint.clone(), text("interval_min")]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    item(
                        world,
                        &world
                            .call(
                                &item(
                                    world,
                                    &world.call(&sched, "split", Args::new([text("/")])).await?,
                                    &Val::Int(1),
                                )
                                .await?,
                                "split",
                                Args::default(),
                            )
                            .await?,
                        &Val::Int(0),
                    )
                    .await?
                }
            };
            return Ok({
                let mut shown_2 = String::new();
                shown_2.push_str("every ");
                shown_2 += &shown(world, &every, ' ', "").await?;
                shown_2.push_str(" minutes");
                Val::from(shown_2)
            });
        }
        let mut scope = Val::None;
        if contains(world, &sched, &text("{interval_hours}")).await? {
            every = call(
                world,
                "builtins:str",
                Args::new([{
                    let first_3 = call(
                        world,
                        "cron.blueprint_catalog:_slot_default",
                        Args::new([blueprint.clone(), text("interval_hours")]),
                    )
                    .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        text("1")
                    }
                }]),
            )
            .await?;
            scope = if contains(world, &sched, &text("* * 1-5")).await? {
                text("weekdays, ")
            } else {
                text("")
            };
            return Ok(if equal(world, &every, &text("1")).await? {
                {
                    let mut shown_4 = String::new();
                    shown_4 += &shown(world, &scope, ' ', "").await?;
                    shown_4.push_str("every hour");
                    Val::from(shown_4)
                }
            } else {
                {
                    let mut shown_5 = String::new();
                    shown_5 += &shown(world, &scope, ' ', "").await?;
                    shown_5.push_str("every ");
                    shown_5 += &shown(world, &every, ' ', "").await?;
                    shown_5.push_str(" hours");
                    Val::from(shown_5)
                }
            });
        }
        let time_slot = call(
            world,
            "cron.blueprint_catalog:_slot",
            Args::new([blueprint.clone()]).with("type", text("time")),
        )
        .await?;
        let when = if world.is_true(&time_slot).await? {
            world.get(&time_slot, "default").await?
        } else {
            Val::None
        };
        if contains(world, &sched, &text("* * 1-5")).await? {
            return Ok(if world.is_true(&when).await? {
                {
                    let mut shown_6 = String::new();
                    shown_6.push_str("weekdays at ");
                    shown_6 += &shown(world, &when, ' ', "").await?;
                    Val::from(shown_6)
                }
            } else {
                text("every weekday")
            });
        }
        if contains(world, &sched, &text("{dow}")).await? {
            scope = {
                let first_7 = call(
                    world,
                    "cron.blueprint_catalog:_slot_default",
                    Args::new([blueprint.clone(), text("day"), text("recurrence")]),
                )
                .await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    text("")
                }
            };
            if world.is_true(&scope).await? && world.is_true(&when).await? {
                return Ok({
                    let mut shown_8 = String::new();
                    shown_8 += &shown(world, &scope, ' ', "").await?;
                    shown_8.push_str(" at ");
                    shown_8 += &shown(world, &when, ' ', "").await?;
                    Val::from(shown_8)
                });
            }
            return Ok(if world.is_true(&when).await? {
                {
                    let mut shown_9 = String::new();
                    shown_9.push_str("at ");
                    shown_9 += &shown(world, &when, ' ', "").await?;
                    Val::from(shown_9)
                }
            } else {
                text("on a schedule")
            });
        }
        Ok(if world.is_true(&when).await? {
            {
                let mut shown_10 = String::new();
                shown_10.push_str("daily at ");
                shown_10 += &shown(world, &when, ' ', "").await?;
                Val::from(shown_10)
            }
        } else {
            text("on a schedule")
        })
    })
}

/// `cron.blueprint_catalog:_resolve_schedule`
fn resolve_schedule(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let blueprint = locals.take("blueprint");
        let values = locals.take("values");
        let sched = world.get(&blueprint, "schedule_template").await?;
        if world
            .is_true(
                &world
                    .call(&values, "get", Args::new([text("schedule")]))
                    .await?,
            )
            .await?
        {
            return call(
                world,
                "builtins:str",
                Args::new([item(world, &values, &text("schedule")).await?]),
            )
            .await;
        }
        let repl = NewDict::default().done();
        if (contains(world, &sched, &text("{minute}")).await?)
            || (contains(world, &sched, &text("{hour}")).await?)
        {
            let time_val = world
                .call(&values, "get", Args::new([text("time")]))
                .await?;
            if !world.is_true(&time_val).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "cron.blueprint_catalog:BlueprintFillError",
                        Args::new([text("a time is required")]),
                    )
                    .await?,
                )
                .await);
            }
            let m = world
                .call(
                    &world.look_up("cron.blueprint_catalog:_TIME_RE").await?,
                    "match",
                    Args::new([world
                        .call(
                            &call(world, "builtins:str", Args::new([time_val.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
            if !world.is_true(&m).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "cron.blueprint_catalog:BlueprintFillError",
                        Args::new([{
                            let mut shown_1 = String::new();
                            shown_1.push_str("invalid time ");
                            shown_1 += &shown(world, &time_val, 'r', "").await?;
                            shown_1.push_str(" — use HH:MM (24h)");
                            Val::from(shown_1)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            put_item(
                world,
                &repl,
                &text("hour"),
                call(
                    world,
                    "builtins:str",
                    Args::new([call(
                        world,
                        "builtins:int",
                        Args::new([world.call(&m, "group", Args::new([Val::Int(1)])).await?]),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?;
            put_item(
                world,
                &repl,
                &text("minute"),
                call(
                    world,
                    "builtins:str",
                    Args::new([call(
                        world,
                        "builtins:int",
                        Args::new([world.call(&m, "group", Args::new([Val::Int(2)])).await?]),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?;
        }
        if contains(world, &sched, &text("{dow}")).await? {
            if contains(world, &values, &text("recurrence")).await? {
                let preset = world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .call(
                                    &values,
                                    "get",
                                    Args::new([text("recurrence"), text("everyday")]),
                                )
                                .await?]),
                        )
                        .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?;
                if !contains(
                    world,
                    &world
                        .look_up("cron.blueprint_catalog:WEEKDAY_PRESETS")
                        .await?,
                    &preset,
                )
                .await?
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "cron.blueprint_catalog:BlueprintFillError",
                            Args::new([{
                                let mut shown_2 = String::new();
                                shown_2.push_str("unknown recurrence ");
                                shown_2 += &shown(world, &preset, 'r', "").await?;
                                shown_2.push_str(" — one of ");
                                shown_2 += &shown(
                                    world,
                                    &world
                                        .call(
                                            &text(", "),
                                            "join",
                                            Args::new([world
                                                .look_up("cron.blueprint_catalog:WEEKDAY_PRESETS")
                                                .await?]),
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_2)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                put_item(
                    world,
                    &repl,
                    &text("dow"),
                    item(
                        world,
                        &world
                            .look_up("cron.blueprint_catalog:WEEKDAY_PRESETS")
                            .await?,
                        &preset,
                    )
                    .await?,
                )
                .await?;
            } else if contains(world, &values, &text("day")).await? {
                let day = world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .call(&values, "get", Args::new([text("day"), text("")]))
                                .await?]),
                        )
                        .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?;
                if !contains(
                    world,
                    &world.look_up("cron.blueprint_catalog:_DAY_TO_DOW").await?,
                    &day,
                )
                .await?
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "cron.blueprint_catalog:BlueprintFillError",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("unknown day ");
                                shown_3 += &shown(world, &day, 'r', "").await?;
                                Val::from(shown_3)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                put_item(
                    world,
                    &repl,
                    &text("dow"),
                    item(
                        world,
                        &world.look_up("cron.blueprint_catalog:_DAY_TO_DOW").await?,
                        &day,
                    )
                    .await?,
                )
                .await?;
            } else {
                put_item(world, &repl, &text("dow"), text("*")).await?;
            }
        }
        if contains(world, &sched, &text("{interval_min}")).await? {
            let iv = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([world
                            .call(&values, "get", Args::new([text("interval_min"), text("")]))
                            .await?]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if !(world
                .is_true(&world.call(&iv, "isdigit", Args::default()).await?)
                .await?)
                || (ordered(
                    world,
                    &call(world, "builtins:int", Args::new([iv.clone()])).await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_le,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "cron.blueprint_catalog:BlueprintFillError",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("invalid interval ");
                            shown_4 += &shown(world, &iv, 'r', "").await?;
                            shown_4.push_str(" — minutes as a positive integer");
                            Val::from(shown_4)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            put_item(world, &repl, &text("interval_min"), iv.clone()).await?;
        }
        let mut each_5 = Each::of(
            world,
            &call(
                world,
                "re:findall",
                Args::new([text("\\{(\\w+)\\}"), sched.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let name = thing_6;
            if (!contains(world, &repl, &name).await?) && (contains(world, &values, &name).await?) {
                put_item(
                    world,
                    &repl,
                    &name,
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &values, &name).await?]),
                    )
                    .await?,
                )
                .await?;
            }
        }
        let mut done_7 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &sched,
                        "format",
                        Args::default().all_named(&repl, world).await?,
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:KeyError")?).await? {
                let e = Val::from(error_8.clone());
                done_7 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "cron.blueprint_catalog:BlueprintFillError",
                            Args::new([{
                                let mut shown_9 = String::new();
                                shown_9.push_str("schedule template missing value for ");
                                shown_9 += &shown(world, &e, ' ', "").await?;
                                Val::from(shown_9)
                            }]),
                        )
                        .await?,
                        &e,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.blueprint_catalog:fill_blueprint`
fn fill_blueprint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let blueprint = locals.take("blueprint");
        let values = locals.take("values");
        let origin = locals.take("origin");
        let known = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.get(&blueprint, "slots").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let s_2 = thing_3;
                all_1.push(world.get(&s_2, "name").await?);
            }
            all_1
        })
        .await?;
        let unknown_ = call(
            world,
            "builtins:sorted",
            Args::new([op(
                world,
                Op::Sub,
                &call(world, "builtins:set", Args::new([values.clone()])).await?,
                &known,
            )
            .await?]),
        )
        .await?;
        if world.is_true(&unknown_).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "cron.blueprint_catalog:BlueprintFillError",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("unknown slot");
                        shown_4 += &shown(
                            world,
                            &if ordered(
                                world,
                                &call(world, "builtins:len", Args::new([unknown_.clone()])).await?,
                                &Val::Int(1),
                                std::cmp::Ordering::is_gt,
                            )
                            .await?
                            {
                                text("s")
                            } else {
                                text("")
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        shown_4.push_str(": ");
                        shown_4 += &shown(
                            world,
                            &world
                                .call(&text(", "), "join", Args::new([unknown_.clone()]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_4.push_str(" — valid: ");
                        shown_4 += &shown(
                            world,
                            &world
                                .call(
                                    &text(", "),
                                    "join",
                                    Args::new([list({
                                        let mut all_5 = Vec::new();
                                        let mut each_6 =
                                            Each::of(world, &world.get(&blueprint, "slots").await?)
                                                .await?;
                                        while let Some(thing_7) = each_6.next(world).await? {
                                            let s_2 = thing_7;
                                            all_5.push(world.get(&s_2, "name").await?);
                                        }
                                        all_5
                                    })]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_4)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let resolved = NewDict::default().done();
        let mut each_8 = Each::of(world, &world.get(&blueprint, "slots").await?).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let s = thing_9;
            let raw = world
                .call(
                    &values,
                    "get",
                    Args::new([
                        world.get(&s, "name").await?,
                        world.get(&s, "default").await?,
                    ]),
                )
                .await?;
            if contains(world, &Val::tuple([Val::None, text("")]), &raw).await? {
                if world.is_true(&world.get(&s, "optional").await?).await? {
                    continue;
                }
                return Err(raised(
                    world,
                    &call(
                        world,
                        "cron.blueprint_catalog:BlueprintFillError",
                        Args::new([{
                            let mut shown_10 = String::new();
                            shown_10.push_str("missing required value: ");
                            shown_10 +=
                                &shown(world, &world.get(&s, "name").await?, ' ', "").await?;
                            shown_10.push_str(" (");
                            shown_10 +=
                                &shown(world, &world.get(&s, "label").await?, ' ', "").await?;
                            shown_10.push_str(")");
                            Val::from(shown_10)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            if (equal(world, &world.get(&s, "type").await?, &text("enum")).await?)
                && world.is_true(&world.get(&s, "strict").await?).await?
                && world.is_true(&world.get(&s, "options").await?).await?
                && (!contains(
                    world,
                    &set(world, {
                        let mut all_12 = Vec::new();
                        let mut each_13 = Each::of(world, &world.get(&s, "options").await?).await?;
                        while let Some(thing_14) = each_13.next(world).await? {
                            let o = thing_14;
                            all_12.push(call(world, "builtins:str", Args::new([o.clone()])).await?);
                        }
                        all_12
                    })
                    .await?,
                    &call(world, "builtins:str", Args::new([raw.clone()])).await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "cron.blueprint_catalog:BlueprintFillError",
                        Args::new([{
                            let mut shown_11 = String::new();
                            shown_11 +=
                                &shown(world, &world.get(&s, "name").await?, ' ', "").await?;
                            shown_11.push_str("=");
                            shown_11 += &shown(world, &raw, 'r', "").await?;
                            shown_11.push_str(" not allowed — one of ");
                            shown_11 += &shown(
                                world,
                                &world
                                    .call(
                                        &text(", "),
                                        "join",
                                        Args::new([call(
                                            world,
                                            "builtins:map",
                                            Args::new([
                                                world.name("builtins:str")?,
                                                world.get(&s, "options").await?,
                                            ]),
                                        )
                                        .await?]),
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_11)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            let new_15 = raw.clone();
            put_item(world, &resolved, &world.get(&s, "name").await?, new_15).await?;
        }
        let schedule = call(
            world,
            "cron.blueprint_catalog:_resolve_schedule",
            Args::new([blueprint.clone(), resolved.clone()]),
        )
        .await?;
        let mut prompt = Val::None;
        let mut done_16 = block(async {
            prompt = world
                .call(
                    &world.get(&blueprint, "prompt_template").await?,
                    "format",
                    Args::default().all_named(&resolved, world).await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_17) = &done_16 {
            let error_17 = error_17.clone();
            if takes(world, &error_17, &world.name("builtins:KeyError")?).await? {
                let e = Val::from(error_17.clone());
                done_16 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "cron.blueprint_catalog:BlueprintFillError",
                            Args::new([{
                                let mut shown_18 = String::new();
                                shown_18.push_str("blueprint prompt missing value for ");
                                shown_18 += &shown(world, &e, ' ', "").await?;
                                Val::from(shown_18)
                            }]),
                        )
                        .await?,
                        &e,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_16? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let spec = {
            let new_19 = NewDict::default();
            new_19.put(text("prompt"), prompt.clone());
            new_19.put(text("schedule"), schedule.clone());
            new_19.put(text("name"), world.get(&blueprint, "title").await?);
            new_19.put(
                text("deliver"),
                world
                    .call(
                        &resolved,
                        "get",
                        Args::new([
                            text("deliver"),
                            world.get(&blueprint, "deliver_default").await?,
                        ]),
                    )
                    .await?,
            );
            new_19.done()
        };
        if world
            .is_true(&world.get(&blueprint, "skills").await?)
            .await?
        {
            put_item(
                world,
                &spec,
                &text("skills"),
                call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&blueprint, "skills").await?]),
                )
                .await?,
            )
            .await?;
        }
        if !origin.is_none() {
            put_item(world, &spec, &text("origin"), origin.clone()).await?;
        }
        Ok(spec.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.blueprint_catalog:BlueprintSlot.__post_init__",
        blueprint_slot_post_init
    ),
    code!("cron.blueprint_catalog:<lambda>:94", lambda),
    code!("cron.blueprint_catalog:list_blueprints", list_blueprints),
    code!("cron.blueprint_catalog:_slot", slot),
    code!("cron.blueprint_catalog:_slot_default", slot_default),
    code!(
        "cron.blueprint_catalog:_humanize_schedule",
        humanize_schedule
    ),
    code!("cron.blueprint_catalog:_resolve_schedule", resolve_schedule),
    code!("cron.blueprint_catalog:fill_blueprint", fill_blueprint),
];
