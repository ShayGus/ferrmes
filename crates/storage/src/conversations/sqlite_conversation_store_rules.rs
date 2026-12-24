//! `persistence.sqlite.conversation._store.rules` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.rules:lift_data_use`
fn lift_data_use(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let metadata = world
            .call(&message, "get", Args::new([text("display_metadata")]))
            .await?;
        if world
            .is_instance(&metadata, &world.name("builtins:dict")?)
            .await?
            && world
                .is_true(
                    &world
                        .call(
                            &metadata,
                            "get",
                            Args::new([world
                                .look_up("persistence.sqlite.conversation._store.rules:DATA_USE")
                                .await?]),
                        )
                        .await?,
                )
                .await?
        {
            let new_1 = call(
                world,
                "builtins:list",
                Args::new([item(
                    world,
                    &metadata,
                    &world
                        .look_up("persistence.sqlite.conversation._store.rules:DATA_USE")
                        .await?,
                )
                .await?]),
            )
            .await?;
            put_item(
                world,
                &message,
                &world
                    .look_up("persistence.sqlite.conversation._store.rules:DATA_USE")
                    .await?,
                new_1,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.rules:_sanitize_surrogates`
fn sanitize_surrogates(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        if world
            .is_true(&world.call(&text_, "isascii", Args::default()).await?)
            .await?
        {
            return Ok(text_.clone());
        }
        world
            .call(
                &world
                    .look_up("persistence.sqlite.conversation._store.rules:_SURROGATE_RE")
                    .await?,
                "sub",
                Args::new([text("�"), text_.clone()]),
            )
            .await
    })
}

/// `persistence.sqlite.conversation._store.rules:_localize`
fn localize(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut dt = locals.take("dt");
        let tz = locals.take("tz");
        let naive_local = Val::Bool((world.get(&dt, "tzinfo").await?.is_none()) && tz.is_none());
        let mut done_1 = block(async {
            if world.get(&dt, "tzinfo").await?.is_none() {
                dt = if !tz.is_none() {
                    world
                        .call(&dt, "replace", Args::default().with("tzinfo", tz.clone()))
                        .await?
                } else {
                    world.call(&dt, "astimezone", Args::default()).await?
                };
            }
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:float",
                    Args::new([world.call(&dt, "timestamp", Args::default()).await?]),
                )
                .await?,
            ));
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
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    if !((equal(world, &world.look_up("sys:platform").await?, &text("win32"))
                        .await?)
                        && world.is_true(&naive_local).await?
                        && (equal(
                            world,
                            &world.get(&exc, "errno").await?,
                            &world.look_up("errno:EINVAL").await?,
                        )
                        .await?))
                    {
                        return Ok(Flow::Return(Val::None));
                    }
                    let wall_time = world.call(&dt, "timetuple", Args::default()).await?;
                    let mut done_3 = block(async {
                        let epoch =
                            call(world, "time:mktime", Args::new([wall_time.clone()])).await?;
                        if ('compare: {
                            let side_6 = Val::Int(0);
                            let side_4 = epoch.clone();
                            if !(ordered(world, &side_6, &side_4, std::cmp::Ordering::is_le)
                                .await?)
                            {
                                break 'compare false;
                            }
                            let side_5 = Val::Int(86_400);
                            if !(ordered(world, &side_4, &side_5, std::cmp::Ordering::is_lt)
                                .await?)
                            {
                                break 'compare false;
                            }
                            true
                        }) && (equal(
                            world,
                            &item(
                                world,
                                &call(world, "time:localtime", Args::new([epoch.clone()])).await?,
                                &slice(world, Val::None, Val::Int(6), Val::None).await?,
                            )
                            .await?,
                            &item(
                                world,
                                &wall_time,
                                &slice(world, Val::None, Val::Int(6), Val::None).await?,
                            )
                            .await?,
                        )
                        .await?)
                        {
                            return Ok(Flow::Return(
                                call(
                                    world,
                                    "builtins:float",
                                    Args::new([op(
                                        world,
                                        Op::Add,
                                        &epoch,
                                        &op(
                                            world,
                                            Op::Div,
                                            &world.get(&dt, "microsecond").await?,
                                            &Val::Int(1_000_000),
                                        )
                                        .await?,
                                    )
                                    .await?]),
                                )
                                .await?,
                            ));
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_7) = &done_3 {
                        let error_7 = error_7.clone();
                        if takes(
                            world,
                            &error_7,
                            &Val::tuple([
                                world.name("builtins:OSError")?,
                                world.name("builtins:OverflowError")?,
                                world.name("builtins:ValueError")?,
                            ]),
                        )
                        .await?
                        {
                            done_3 = block(async { Ok(Flow::Next) }).await;
                        }
                    }
                    match done_3? {
                        flow @ Flow::Return(_) => return Ok(flow),
                        Flow::Next | Flow::Break | Flow::Continue => {}
                    }
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.rules:_parse_iso`
fn parse_iso(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let tz = locals.take("tz");
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                world
                    .get(
                        &world
                            .look_up("persistence.sqlite.conversation._store.rules:datetime")
                            .await?,
                        "fromisoformat",
                    )
                    .await?,
                world.closure(
                    "persistence.sqlite.conversation._store.rules:_parse_iso.<locals>.<lambda>",
                    &[],
                    parse_iso_lambda,
                    vec![Param {
                        name: "t",
                        kind: "",
                        default: None,
                    }],
                    &[],
                ),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let parse = thing_2;
            let mut done_3 = block(async {
                return Ok(Flow::Return(
                    call(
                        world,
                        "persistence.sqlite.conversation._store.rules:_localize",
                        Args::new([
                            world
                                .call(&parse, "__call__", Args::new([text_.clone()]))
                                .await?,
                            tz.clone(),
                        ]),
                    )
                    .await?,
                ));
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(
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
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Return(value) => return Ok(value),
                Flow::Continue => continue,
                Flow::Next | Flow::Break => {}
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.rules:_parse_iso.<locals>.<lambda>`
fn parse_iso_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let t = locals.take("t");
        Ok(world
            .call(
                &world
                    .look_up("persistence.sqlite.conversation._store.rules:datetime")
                    .await?,
                "strptime",
                Args::new([t.clone(), text("%Y-%m-%dT%H:%M:%S%z")]),
            )
            .await?)
    })
}

/// `persistence.sqlite.conversation._store.rules:_parse_timestamp_match`
fn parse_timestamp_match(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let match_ = locals.take("match");
        let tz = locals.take("tz");
        if world
            .is_true(
                &world
                    .call(&match_, "group", Args::new([text("iso")]))
                    .await?,
            )
            .await?
        {
            return call(
                world,
                "persistence.sqlite.conversation._store.rules:_parse_iso",
                Args::new([
                    world
                        .call(&match_, "group", Args::new([text("iso")]))
                        .await?,
                    tz.clone(),
                ]),
            )
            .await;
        }
        let mut dt = Val::None;
        let mut done_1 = block(async {
            dt = world
                .call(
                    &world
                        .look_up("persistence.sqlite.conversation._store.rules:datetime")
                        .await?,
                    "strptime",
                    Args::new([
                        {
                            let mut shown_2 = String::new();
                            shown_2 += &shown(
                                world,
                                &world
                                    .call(&match_, "group", Args::new([text("date")]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_2.push_str(" ");
                            shown_2 += &shown(
                                world,
                                &world
                                    .call(&match_, "group", Args::new([text("time")]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_2)
                        },
                        text("%Y-%m-%d %H:%M:%S"),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:ValueError")?).await? {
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
        call(
            world,
            "persistence.sqlite.conversation._store.rules:_localize",
            Args::new([dt.clone(), tz.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.rules:strip_leading_message_timestamps`
fn strip_leading_message_timestamps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        let tz = locals.take("tz");
        if !(world
            .is_instance(&content, &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&content).await?
        {
            return Ok(Val::tuple([content.clone(), Val::None]));
        }
        let [part_1, part_2] = unpack(world, &Val::tuple([content.clone(), Val::None])).await?;
        let mut text_ = part_1;
        let mut embedded_epoch = part_2;
        let mut match_ = Val::None;
        while !{
            match_ = world
                .call(
                    &world
                        .look_up(
                            "persistence.sqlite.conversation._store.rules:_TIMESTAMP_PREFIX_RE",
                        )
                        .await?,
                    "match",
                    Args::new([text_.clone()]),
                )
                .await?;
            match_.clone()
        }
        .is_none()
        {
            let parsed = call(
                world,
                "persistence.sqlite.conversation._store.rules:_parse_timestamp_match",
                Args::new([match_.clone()]).with("tz", tz.clone()),
            )
            .await?;
            if !parsed.is_none() {
                embedded_epoch = parsed.clone();
            }
            text_ = item(
                world,
                &text_,
                &slice(
                    world,
                    world.call(&match_, "end", Args::default()).await?,
                    Val::None,
                    Val::None,
                )
                .await?,
            )
            .await?;
        }
        Ok(Val::tuple([text_.clone(), embedded_epoch.clone()]))
    })
}

/// `persistence.sqlite.conversation._store.rules:coerce_epoch`
fn coerce_epoch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let session_id = locals.take("session_id");
        let field = locals.take("field");
        if value.is_none() || (equal(world, &value, &text("")).await?) {
            return Ok(Val::None);
        }
        let mut ts = Val::None;
        let mut done_1 = block(async {
            ts = if world
                .is_instance(
                    &value,
                    &world
                        .look_up("persistence.sqlite.conversation._store.rules:datetime")
                        .await?,
                )
                .await?
            {
                call(
                    world,
                    "builtins:float",
                    Args::new([world.call(&value, "timestamp", Args::default()).await?]),
                )
                .await?
            } else {
                call(world, "builtins:float", Args::new([value.clone()])).await?
            };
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
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    ts = world.look_up("math:nan").await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        if !('compare: {
            let side_6 = world
                .look_up("persistence.sqlite.conversation._store.rules:EPOCH_MIN")
                .await?;
            let side_4 = ts.clone();
            if !(ordered(world, &side_6, &side_4, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_5 = world
                .look_up("persistence.sqlite.conversation._store.rules:EPOCH_MAX")
                .await?;
            if !(ordered(world, &side_4, &side_5, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }) {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite.conversation._store.rules:logger")
                        .await?,
                    "warning",
                    Args::new([
                        text("Ignoring corrupt %s %r%s"),
                        field.clone(),
                        value.clone(),
                        if world.is_true(&session_id).await? {
                            {
                                let mut shown_3 = String::new();
                                shown_3.push_str(" on session ");
                                shown_3 += &shown(world, &session_id, ' ', "").await?;
                                Val::from(shown_3)
                            }
                        } else {
                            text("")
                        },
                    ]),
                )
                .await?;
            return Ok(Val::None);
        }
        Ok(ts.clone())
    })
}

/// `persistence.sqlite.conversation._store.rules:_is_image_part`
fn is_image_part(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let part = locals.take("part");
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&part, &world.name("builtins:dict")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(
                    contains(
                        world,
                        &world
                            .look_up(
                                "persistence.sqlite.conversation._store.rules:_IMAGE_PART_TYPES",
                            )
                            .await?,
                        &world.call(&part, "get", Args::new([text("type")])).await?,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.rules:lift_data_use",
        lift_data_use
    ),
    code!(
        "persistence.sqlite.conversation._store.rules:_sanitize_surrogates",
        sanitize_surrogates
    ),
    code!(
        "persistence.sqlite.conversation._store.rules:_localize",
        localize
    ),
    code!(
        "persistence.sqlite.conversation._store.rules:_parse_iso",
        parse_iso
    ),
    code!(
        "persistence.sqlite.conversation._store.rules:_parse_iso.<locals>.<lambda>",
        parse_iso_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.rules:_parse_timestamp_match",
        parse_timestamp_match
    ),
    code!(
        "persistence.sqlite.conversation._store.rules:strip_leading_message_timestamps",
        strip_leading_message_timestamps
    ),
    code!(
        "persistence.sqlite.conversation._store.rules:coerce_epoch",
        coerce_epoch
    ),
    code!(
        "persistence.sqlite.conversation._store.rules:_is_image_part",
        is_image_part
    ),
];
