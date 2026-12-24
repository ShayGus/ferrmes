//! `session_rules.hosted_rooms` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.hosted_rooms:identifier`
fn identifier(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut value = locals.take("value");
        let label = locals.take("label");
        let error = locals.take("error");
        let max_chars = locals.take("max_chars");
        let pattern = locals.take("pattern");
        let invalid = locals.take("invalid");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
        {
            return Err(raised(
                world,
                &world
                    .call(
                        &error,
                        "__call__",
                        Args::new([{
                            let mut shown_1 = String::new();
                            shown_1 += &shown(world, &label, ' ', "").await?;
                            shown_1.push_str(" must be a string");
                            Val::from(shown_1)
                        }]),
                    )
                    .await?,
            )
            .await);
        }
        value = world.call(&value, "strip", Args::default()).await?;
        if !world.is_true(&value).await?
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([value.clone()])).await?,
                &max_chars,
                std::cmp::Ordering::is_gt,
            )
            .await?)
            || (!pattern.is_none()
                && !(world
                    .is_true(
                        &world
                            .call(&pattern, "fullmatch", Args::new([value.clone()]))
                            .await?,
                    )
                    .await?))
        {
            return Err(raised(
                world,
                &world
                    .call(
                        &error,
                        "__call__",
                        Args::new([{
                            let first_3 = invalid.clone();
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                {
                                    let mut shown_2 = String::new();
                                    shown_2.push_str("invalid ");
                                    shown_2 += &shown(world, &label, ' ', "").await?;
                                    Val::from(shown_2)
                                }
                            }
                        }]),
                    )
                    .await?,
            )
            .await);
        }
        Ok(value.clone())
    })
}

/// `session_rules.hosted_rooms:bounded_int`
fn bounded_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let error = locals.take("error");
        let message = locals.take("message");
        let low = locals.take("low");
        let high = locals.take("high");
        if world
            .is_instance(&value, &world.name("builtins:bool")?)
            .await?
            || !(world
                .is_instance(&value, &world.name("builtins:int")?)
                .await?)
            || (ordered(world, &value, &low, std::cmp::Ordering::is_lt).await?)
            || (!high.is_none()
                && (ordered(world, &value, &high, std::cmp::Ordering::is_gt).await?))
        {
            return Err(raised(
                world,
                &world
                    .call(&error, "__call__", Args::new([message.clone()]))
                    .await?,
            )
            .await);
        }
        Ok(value.clone())
    })
}

/// `session_rules.hosted_rooms:exact_fields`
fn exact_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let label = locals.take("label");
        let required = locals.take("required");
        let optional = locals.take("optional");
        let error = locals.take("error");
        let not_object = locals.take("not_object");
        let missing_fmt = locals.take("missing_fmt");
        let unknown_fmt = locals.take("unknown_fmt");
        if !(world
            .is_instance(
                &value,
                &world.look_up("session_rules.hosted_rooms:Mapping").await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &world
                    .call(
                        &error,
                        "__call__",
                        Args::new([{
                            let first_2 = not_object.clone();
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                {
                                    let mut shown_1 = String::new();
                                    shown_1 += &shown(world, &label, ' ', "").await?;
                                    shown_1.push_str(" must be an object");
                                    Val::from(shown_1)
                                }
                            }
                        }]),
                    )
                    .await?,
            )
            .await);
        }
        let keys = call(world, "builtins:frozenset", Args::new([value.clone()])).await?;
        let missing = op(world, Op::Sub, &required, &keys).await?;
        let unknown = op(
            world,
            Op::Sub,
            &op(world, Op::Sub, &keys, &required).await?,
            &optional,
        )
        .await?;
        if world.is_true(&missing).await? {
            return Err(raised(
                world,
                &world
                    .call(
                        &error,
                        "__call__",
                        Args::new([world
                            .call(
                                &missing_fmt,
                                "format",
                                Args::default().with("label", label.clone()).with(
                                    "fields",
                                    world
                                        .call(
                                            &text(", "),
                                            "join",
                                            Args::new([call(
                                                world,
                                                "builtins:sorted",
                                                Args::new([missing.clone()]),
                                            )
                                            .await?]),
                                        )
                                        .await?,
                                ),
                            )
                            .await?]),
                    )
                    .await?,
            )
            .await);
        }
        if world.is_true(&unknown).await? {
            return Err(raised(
                world,
                &world
                    .call(
                        &error,
                        "__call__",
                        Args::new([world
                            .call(
                                &unknown_fmt,
                                "format",
                                Args::default().with("label", label.clone()).with(
                                    "fields",
                                    world
                                        .call(
                                            &text(", "),
                                            "join",
                                            Args::new([call(
                                                world,
                                                "builtins:sorted",
                                                Args::new([unknown.clone()]),
                                            )
                                            .await?]),
                                        )
                                        .await?,
                                ),
                            )
                            .await?]),
                    )
                    .await?,
            )
            .await);
        }
        Ok(value.clone())
    })
}

/// `session_rules.hosted_rooms:text`
fn text_(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut value = locals.take("value");
        let error = locals.take("error");
        let label = locals.take("label");
        let max_bytes = locals.take("max_bytes");
        let strip = locals.take("strip");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
        {
            return Err(raised(
                world,
                &world
                    .call(
                        &error,
                        "__call__",
                        Args::new([{
                            let mut shown_1 = String::new();
                            shown_1 += &shown(world, &label, ' ', "").await?;
                            shown_1.push_str(" must be a string");
                            Val::from(shown_1)
                        }]),
                    )
                    .await?,
            )
            .await);
        }
        if !(world
            .is_true(&world.call(&value, "strip", Args::default()).await?)
            .await?)
        {
            return Err(raised(
                world,
                &world
                    .call(
                        &error,
                        "__call__",
                        Args::new([{
                            let mut shown_2 = String::new();
                            shown_2 += &shown(world, &label, ' ', "").await?;
                            shown_2.push_str(" must not be empty");
                            Val::from(shown_2)
                        }]),
                    )
                    .await?,
            )
            .await);
        }
        if world.is_true(&strip).await? {
            value = world.call(&value, "strip", Args::default()).await?;
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .call(&value, "encode", Args::new([text("utf-8")]))
                    .await?]),
            )
            .await?,
            &max_bytes,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &world
                    .call(
                        &error,
                        "__call__",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3 += &shown(world, &label, ' ', "").await?;
                            shown_3.push_str(" is too large");
                            Val::from(shown_3)
                        }]),
                    )
                    .await?,
            )
            .await);
        }
        Ok(value.clone())
    })
}

/// `session_rules.hosted_rooms:compact_json`
fn compact_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let ensure_ascii = locals.take("ensure_ascii");
        call(
            world,
            "json:dumps",
            Args::new([value.clone()])
                .with("ensure_ascii", ensure_ascii.clone())
                .with("sort_keys", Val::Bool(true))
                .with("separators", Val::tuple([text(","), text(":")])),
        )
        .await
    })
}

/// `session_rules.hosted_rooms:canonical_json`
fn canonical_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let error = locals.take("error");
        let label = locals.take("label");
        let max_bytes = locals.take("max_bytes");
        let ensure_ascii = locals.take("ensure_ascii");
        let mut encoded = Val::None;
        let mut done_1 = block(async {
            encoded = call(
                world,
                "session_rules.hosted_rooms:compact_json",
                Args::new([value.clone()]).with("ensure_ascii", ensure_ascii.clone()),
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
                    world.name("builtins:RecursionError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &world
                            .call(
                                &error,
                                "__call__",
                                Args::new([{
                                    let mut shown_3 = String::new();
                                    shown_3 += &shown(world, &label, ' ', "").await?;
                                    shown_3.push_str(" must be JSON-serializable");
                                    Val::from(shown_3)
                                }]),
                            )
                            .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .call(&encoded, "encode", Args::new([text("utf-8")]))
                    .await?]),
            )
            .await?,
            &max_bytes,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &world
                    .call(
                        &error,
                        "__call__",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4 += &shown(world, &label, ' ', "").await?;
                            shown_4.push_str(" is too large");
                            Val::from(shown_4)
                        }]),
                    )
                    .await?,
            )
            .await);
        }
        Ok(encoded.clone())
    })
}

/// `session_rules.hosted_rooms:utf8_len`
fn utf8_len(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parts = locals.take("parts");
        call(
            world,
            "builtins:len",
            Args::new([world
                .call(
                    &world
                        .call(&text(""), "join", Args::new([parts.clone()]))
                        .await?,
                    "encode",
                    Args::new([text("utf-8")]),
                )
                .await?]),
        )
        .await
    })
}

/// `session_rules.hosted_rooms:clock`
fn clock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let now = locals.take("now");
        Ok(if now.is_none() {
            call(world, "time:time", Args::default()).await?
        } else {
            call(world, "builtins:float", Args::new([now.clone()])).await?
        })
    })
}

/// `session_rules.hosted_rooms:_actor_id`
fn actor_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let label = locals.take("label");
        call(
            world,
            "session_rules.hosted_rooms:_validate_identifier",
            Args::new([value.clone()])
                .with("label", label.clone())
                .with(
                    "max_chars",
                    world
                        .look_up("session_rules.hosted_rooms:MAX_ACTOR_ID_CHARS")
                        .await?,
                ),
        )
        .await
    })
}

/// `session_rules.hosted_rooms:_require_positive_int`
fn require_positive_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let label = locals.take("label");
        call(
            world,
            "session_rules.hosted_rooms:_bounded_int",
            Args::new([value.clone()])
                .with("message", {
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &label, ' ', "").await?;
                    shown_1.push_str(" must be a positive integer");
                    Val::from(shown_1)
                })
                .with("low", Val::Int(1)),
        )
        .await
    })
}

/// `session_rules.hosted_rooms:_bounded_limit`
fn bounded_limit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let maximum = locals.take("maximum");
        call(
            world,
            "session_rules.hosted_rooms:_bounded_int",
            Args::new([value.clone()])
                .with("message", {
                    let mut shown_1 = String::new();
                    shown_1.push_str("limit must be between 1 and ");
                    shown_1 += &shown(world, &maximum, ' ', "").await?;
                    Val::from(shown_1)
                })
                .with("low", Val::Int(1))
                .with("high", maximum.clone()),
        )
        .await
    })
}

/// `session_rules.hosted_rooms:_non_negative`
fn non_negative(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let label = locals.take("label");
        call(
            world,
            "session_rules.hosted_rooms:_bounded_int",
            Args::new([value.clone()]).with("message", {
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &label, ' ', "").await?;
                shown_1.push_str(" must be a non-negative integer");
                Val::from(shown_1)
            }),
        )
        .await
    })
}

/// `session_rules.hosted_rooms:_system_actor_json`
fn system_actor_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let actor_id = locals.take("actor_id");
        call(
            world,
            "session_rules.hosted_rooms:_actor_json",
            Args::new([{
                let new_1 = NewDict::default();
                new_1.put(text("kind"), text("system"));
                new_1.put(text("id"), actor_id.clone());
                new_1.done()
            }]),
        )
        .await
    })
}

/// `session_rules.hosted_rooms:_claim_payload_json`
fn claim_payload_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let previous_gateway_id = locals.take("previous_gateway_id");
        let new_gateway_id = locals.take("new_gateway_id");
        let epoch = locals.take("epoch");
        call(
            world,
            "session_rules.hosted_rooms:_payload_json",
            Args::new([{
                let new_1 = NewDict::default();
                new_1.put(text("previous_gateway_id"), previous_gateway_id.clone());
                new_1.put(text("authority_gateway_id"), new_gateway_id.clone());
                new_1.put(text("authority_epoch"), epoch.clone());
                new_1.done()
            }]),
        )
        .await
    })
}

/// `session_rules.hosted_rooms:user_event_id`
fn user_event_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let client_event_id = locals.take("client_event_id");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("user:");
            shown_1 += &shown(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "hashlib:sha256",
                            Args::new([world
                                .call(
                                    &call(
                                        world,
                                        "session_rules.hosted_rooms:_event_id",
                                        Args::new([client_event_id.clone()]),
                                    )
                                    .await?,
                                    "encode",
                                    Args::new([text("utf-8")]),
                                )
                                .await?]),
                        )
                        .await?,
                        "hexdigest",
                        Args::default(),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        })
    })
}

/// `session_rules.hosted_rooms:_validate_members`
fn validate_members(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !(world
            .is_instance(&value, &world.name("builtins:list")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:HostedRoomError",
                    Args::new([text("members must be a list")]),
                )
                .await?,
            )
            .await);
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([value.clone()])).await?,
            &world
                .look_up("session_rules.hosted_rooms:MAX_MEMBERS")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:HostedRoomError",
                    Args::new([text("too many room members")]),
                )
                .await?,
            )
            .await);
        }
        if !({
            let mut found_1 = true;
            let mut each_3 = Each::of(world, &value).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let member = thing_4;
                if !(world
                    .is_instance(&member, &world.name("builtins:dict")?)
                    .await?)
                {
                    found_1 = false;
                    break 'search_2;
                }
            }
            found_1
        }) {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:HostedRoomError",
                    Args::new([text("each room member must be an object")]),
                )
                .await?,
            )
            .await);
        }
        let members = list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &value).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let member = thing_7;
                all_5.push(call(world, "builtins:dict", Args::new([member.clone()])).await?);
            }
            all_5
        });
        Ok(Val::tuple([
            members.clone(),
            call(
                world,
                "session_rules.hosted_rooms:_canonical_json",
                Args::new([members.clone()])
                    .with("label", text("members"))
                    .with(
                        "max_bytes",
                        world
                            .look_up("session_rules.hosted_rooms:MAX_MEMBERS_JSON_BYTES")
                            .await?,
                    ),
            )
            .await?,
        ]))
    })
}

/// `session_rules.hosted_rooms:_legacy_members_match`
fn legacy_members_match(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let existing_json = locals.take("existing_json");
        let proposed = locals.take("proposed");
        let mut existing = Val::None;
        let mut done_1 = block(async {
            existing = call(world, "json:loads", Args::new([existing_json.clone()])).await?;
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
        if !(world
            .is_instance(&existing, &world.name("builtins:list")?)
            .await?)
            || (!equal(
                world,
                &call(world, "builtins:len", Args::new([existing.clone()])).await?,
                &call(world, "builtins:len", Args::new([proposed.clone()])).await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut each_3 = Each::of(
            world,
            &call(
                world,
                "builtins:zip",
                Args::new([existing.clone(), proposed.clone()]).with("strict", Val::Bool(true)),
            )
            .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let mut previous = part_5;
            let mut current = part_6;
            if !(world
                .is_instance(&previous, &world.name("builtins:dict")?)
                .await?)
            {
                return Ok(Val::Bool(false));
            }
            let [part_7, part_8] = unpack(
                world,
                &Val::tuple([
                    call(world, "builtins:dict", Args::new([previous.clone()])).await?,
                    call(world, "builtins:dict", Args::new([current.clone()])).await?,
                ]),
            )
            .await?;
            previous = part_7;
            current = part_8;
            let [part_9, part_10] = unpack(
                world,
                &Val::tuple([
                    world
                        .call(&previous, "pop", Args::new([text("target"), Val::None]))
                        .await?,
                    world
                        .call(&current, "pop", Args::new([text("target"), Val::None]))
                        .await?,
                ]),
            )
            .await?;
            let previous_target = part_9;
            let current_target = part_10;
            if (!equal(world, &previous, &current).await?)
                || ((!contains(
                    world,
                    &Val::tuple([Val::None, NewDict::default().done()]),
                    &previous_target,
                )
                .await?)
                    && (!equal(world, &previous_target, &current_target).await?))
            {
                return Ok(Val::Bool(false));
            }
        }
        Ok(Val::Bool(true))
    })
}

/// `session_rules.hosted_rooms:_kept_seat_gains_local_target`
fn kept_seat_gains_local_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old = locals.take("old");
        let member = locals.take("member");
        Ok(Val::Bool(
            (contains(
                world,
                &Val::tuple([Val::None, NewDict::default().done()]),
                &world.call(&old, "get", Args::new([text("target")])).await?,
            )
            .await?)
                && (equal(
                    world,
                    &{
                        let new_1 = NewDict::default();
                        new_1.all(&old, world).await?;
                        new_1.put(text("target"), {
                            let new_2 = NewDict::default();
                            new_2.put(text("kind"), text("local"));
                            new_2.put(text("profile"), item(world, &old, &text("profile")).await?);
                            new_2.done()
                        });
                        new_1.done()
                    },
                    &member,
                )
                .await?),
        ))
    })
}

/// `session_rules.hosted_rooms:check_member_edit`
fn check_member_edit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let members = locals.take("members");
        let previous = locals.take("previous");
        let former_rosters = locals.take("former_rosters");
        let context = locals.take("context");
        let proposed = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &members).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let member_2 = thing_3;
                new_1.put(
                    world
                        .call(
                            &item(world, &member_2, &text("member_id")).await?,
                            "casefold",
                            Args::default(),
                        )
                        .await?,
                    member_2.clone(),
                );
            }
            new_1.done()
        };
        let retained = {
            let new_4 = NewDict::default();
            let mut each_5 = Each::of(world, &previous).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let member_2 = thing_6;
                new_4.put(
                    world
                        .call(
                            &item(world, &member_2, &text("member_id")).await?,
                            "casefold",
                            Args::default(),
                        )
                        .await?,
                    member_2.clone(),
                );
            }
            new_4.done()
        };
        let mut member = Val::None;
        let mut old = Val::None;
        let mut each_7 = Each::of(
            world,
            &world.call(&proposed, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10] = unpack(world, &thing_8).await?;
            let member_id = part_9;
            member = part_10;
            old = world
                .call(&retained, "get", Args::new([member_id.clone()]))
                .await?;
            if equal(world, &old, &member).await? {
                continue;
            }
            if (equal(
                world,
                &world
                    .call(
                        &{
                            let first_11 = world
                                .call(&member, "get", Args::new([text("target")]))
                                .await?;
                            if world.is_true(&first_11).await? {
                                first_11
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("kind")]),
                    )
                    .await?,
                &text("peer"),
            )
            .await?)
                && (old.is_none()
                    || (!equal(
                        world,
                        &world
                            .call(
                                &{
                                    let first_12 = world
                                        .call(&old, "get", Args::new([text("target")]))
                                        .await?;
                                    if world.is_true(&first_12).await? {
                                        first_12
                                    } else {
                                        NewDict::default().done()
                                    }
                                },
                                "get",
                                Args::new([text("kind")]),
                            )
                            .await?,
                        &text("peer"),
                    )
                    .await?))
            {
                return Err(raised(world, &call(world, "session_rules.hosted_rooms:RoomMembershipPeerError", Args::new([text("Adding a Bot from another gateway is only available when creating a room.")])).await?).await);
            }
            if !old.is_none()
                && !(world
                    .is_true(
                        &call(
                            world,
                            "session_rules.hosted_rooms:_kept_seat_gains_local_target",
                            Args::new([old.clone(), member.clone()]),
                        )
                        .await?,
                    )
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_rooms:RoomMembershipIdentityError",
                        Args::new([text("Existing member identities must be kept unchanged.")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        if {
            let mut found_13 = false;
            let mut each_15 = Each::of(
                world,
                &world.call(&retained, "items", Args::default()).await?,
            )
            .await?;
            'search_14: while let Some(thing_16) = each_15.next(world).await? {
                let [part_17, part_18] = unpack(world, &thing_16).await?;
                let member_id_2 = part_17;
                let member_2 = part_18;
                if ((equal(
                    world,
                    &world
                        .call(
                            &{
                                let first_19 = world
                                    .call(&member_2, "get", Args::new([text("target")]))
                                    .await?;
                                if world.is_true(&first_19).await? {
                                    first_19
                                } else {
                                    NewDict::default().done()
                                }
                            },
                            "get",
                            Args::new([text("kind")]),
                        )
                        .await?,
                    &text("peer"),
                )
                .await?)
                    && (!contains(world, &proposed, &member_id_2).await?))
                {
                    found_13 = true;
                    break 'search_14;
                }
            }
            found_13
        } {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:RoomMembershipPeerError",
                    Args::new([text(
                        "A Bot from another gateway cannot be removed from this room yet.",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let added = {
            let new_20 = NewDict::default();
            let mut each_21 = Each::of(
                world,
                &world.call(&proposed, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_22) = each_21.next(world).await? {
                let [part_23, part_24] = unpack(world, &thing_22).await?;
                let key = part_23;
                let member_2 = part_24;
                if !(!contains(world, &retained, &key).await?) {
                    continue;
                }
                new_20.put(key.clone(), member_2.clone());
            }
            new_20.done()
        };
        let added_handles = {
            let new_25 = NewDict::default();
            let mut each_26 =
                Each::of(world, &world.call(&added, "values", Args::default()).await?).await?;
            while let Some(thing_27) = each_26.next(world).await? {
                let member_2 = thing_27;
                new_25.put(
                    world
                        .call(
                            &item(world, &member_2, &text("handle")).await?,
                            "casefold",
                            Args::default(),
                        )
                        .await?,
                    item(world, &member_2, &text("member_id")).await?,
                );
            }
            new_25.done()
        };
        let mut each_28 = Each::of(
            world,
            &if world.is_true(&added).await? {
                call(
                    world,
                    "session_rules.hosted_rooms:chain",
                    Args::new([previous.clone()])
                        .all(&former_rosters, world)
                        .await?,
                )
                .await?
            } else {
                Val::tuple([])
            },
        )
        .await?;
        while let Some(thing_29) = each_28.next(world).await? {
            old = thing_29;
            let owner = world
                .call(
                    &added_handles,
                    "get",
                    Args::new([world
                        .call(
                            &item(world, &old, &text("handle")).await?,
                            "casefold",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
            if !owner.is_none()
                && (!equal(world, &owner, &item(world, &old, &text("member_id")).await?).await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_rooms:RoomMembershipIdentityError",
                        Args::new([text(
                            "A former member's handle cannot be reused for a different Bot.",
                        )]),
                    )
                    .await?,
                )
                .await);
            }
            if (!{
                member = world
                    .call(
                        &added,
                        "get",
                        Args::new([world
                            .call(
                                &item(world, &old, &text("member_id")).await?,
                                "casefold",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?;
                member.clone()
            }
            .is_none())
                && ((!equal(
                    world,
                    &item(world, &old, &text("member_id")).await?,
                    &item(world, &member, &text("member_id")).await?,
                )
                .await?)
                    || (!equal(
                        world,
                        &item(world, &old, &text("profile")).await?,
                        &item(world, &member, &text("profile")).await?,
                    )
                    .await?)
                    || (world
                        .is_true(&world.call(&old, "get", Args::new([text("target")])).await?)
                        .await?
                        && (!equal(
                            world,
                            &item(world, &old, &text("target")).await?,
                            &world
                                .call(&member, "get", Args::new([text("target")]))
                                .await?,
                        )
                        .await?))
                    || (!equal(
                        world,
                        &item(world, &old, &text("handle")).await?,
                        &item(world, &member, &text("handle")).await?,
                    )
                    .await?))
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_rooms:RoomMembershipIdentityError",
                        Args::new([text(
                            "A former member's identity cannot be reused for a different Bot.",
                        )]),
                    )
                    .await?,
                )
                .await);
            }
        }
        if (equal(
            world,
            &item(world, &context, &text("routing")).await?,
            &text("lead"),
        )
        .await?)
            && (!contains(
                world,
                &set(world, {
                    let mut all_30 = Vec::new();
                    let mut each_31 = Each::of(world, &members).await?;
                    while let Some(thing_32) = each_31.next(world).await? {
                        let member_2 = thing_32;
                        all_30.push(item(world, &member_2, &text("member_id")).await?);
                    }
                    all_30
                })
                .await?,
                &item(world, &context, &text("lead_member_id")).await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:RoomMembershipLeadError",
                    Args::new([text("Change the room's lead before removing it.")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `session_rules.hosted_rooms:_validate_actor`
fn validate_actor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let kind = locals.take("kind");
        if !(world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:HostedRoomError",
                    Args::new([text("actor must be an object")]),
                )
                .await?,
            )
            .await);
        }
        let unknown = op(
            world,
            Op::Sub,
            &call(world, "builtins:set", Args::new([value.clone()])).await?,
            &world
                .look_up("session_rules.hosted_rooms:_ACTOR_FIELDS")
                .await?,
        )
        .await?;
        if world.is_true(&unknown).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:HostedRoomError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("unknown actor fields: ");
                        shown_1 += &shown(
                            world,
                            &world
                                .call(
                                    &text(", "),
                                    "join",
                                    Args::new([call(
                                        world,
                                        "builtins:sorted",
                                        Args::new([unknown.clone()]),
                                    )
                                    .await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let actor_kind = world.call(&value, "get", Args::new([text("kind")])).await?;
        if !(world
            .is_instance(&actor_kind, &world.name("builtins:str")?)
            .await?)
            || (!contains(
                world,
                &world
                    .look_up("session_rules.hosted_rooms:_EVENT_KINDS_BY_ACTOR")
                    .await?,
                &actor_kind,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:HostedRoomError",
                    Args::new([text("invalid actor.kind")]),
                )
                .await?,
            )
            .await);
        }
        if !contains(
            world,
            &item(
                world,
                &world
                    .look_up("session_rules.hosted_rooms:_EVENT_KINDS_BY_ACTOR")
                    .await?,
                &actor_kind,
            )
            .await?,
            &kind,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:HostedRoomError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("actor kind '");
                        shown_2 += &shown(world, &actor_kind, ' ', "").await?;
                        shown_2.push_str("' cannot append '");
                        shown_2 += &shown(world, &kind, ' ', "").await?;
                        shown_2.push_str("'");
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let actor = {
            let new_3 = NewDict::default();
            new_3.put(text("kind"), actor_kind.clone());
            new_3.put(
                text("id"),
                call(
                    world,
                    "session_rules.hosted_rooms:_actor_id",
                    Args::new([
                        world.call(&value, "get", Args::new([text("id")])).await?,
                        text("actor.id"),
                    ]),
                )
                .await?,
            );
            new_3.done()
        };
        let mut each_4 = Each::of(
            world,
            &world
                .look_up("session_rules.hosted_rooms:_OPTIONAL_ACTOR_FIELDS")
                .await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7] = unpack(world, &thing_5).await?;
            let field = part_6;
            let max_chars = part_7;
            let mut field_value = world
                .call(&value, "get", Args::new([field.clone()]))
                .await?;
            if field_value.is_none() {
                continue;
            }
            if !(world
                .is_instance(&field_value, &world.name("builtins:str")?)
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_rooms:HostedRoomError",
                        Args::new([{
                            let mut shown_8 = String::new();
                            shown_8.push_str("actor.");
                            shown_8 += &shown(world, &field, ' ', "").await?;
                            shown_8.push_str(" must be a string");
                            Val::from(shown_8)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            if ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([{
                        field_value = world.call(&field_value, "strip", Args::default()).await?;
                        field_value.clone()
                    }]),
                )
                .await?,
                &max_chars,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_rooms:HostedRoomError",
                        Args::new([{
                            let mut shown_9 = String::new();
                            shown_9.push_str("actor.");
                            shown_9 += &shown(world, &field, ' ', "").await?;
                            shown_9.push_str(" is too long");
                            Val::from(shown_9)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            if world.is_true(&field_value).await? {
                put_item(world, &actor, &field, field_value.clone()).await?;
            }
        }
        Ok(Val::tuple([
            actor.clone(),
            call(
                world,
                "session_rules.hosted_rooms:_actor_json",
                Args::new([actor.clone()]),
            )
            .await?,
        ]))
    })
}

/// `session_rules.hosted_rooms:validate_context`
fn validate_context(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut purpose = locals.take("purpose");
        let mut notes = locals.take("notes");
        let routing = locals.take("routing");
        let lead_member_id = locals.take("lead_member_id");
        if !({
            let mut found_1 = true;
            let mut each_3 = Each::of(
                world,
                &Val::tuple([
                    purpose.clone(),
                    notes.clone(),
                    routing.clone(),
                    lead_member_id.clone(),
                ]),
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let value = thing_4;
                if !(world
                    .is_instance(&value, &world.name("builtins:str")?)
                    .await?)
                {
                    found_1 = false;
                    break 'search_2;
                }
            }
            found_1
        }) {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:HostedRoomError",
                    Args::new([text(
                        "purpose, notes, routing and lead_member_id must be strings",
                    )]),
                )
                .await?,
            )
            .await);
        }
        purpose = world
            .call(
                &text(" "),
                "join",
                Args::new([world.call(&purpose, "split", Args::default()).await?]),
            )
            .await?;
        notes = world.call(&notes, "strip", Args::default()).await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([purpose.clone()])).await?,
            &world
                .look_up("session_rules.hosted_rooms:MAX_PURPOSE_CHARS")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:HostedRoomError",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("purpose must be at most ");
                        shown_5 += &shown(
                            world,
                            &world
                                .look_up("session_rules.hosted_rooms:MAX_PURPOSE_CHARS")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_5.push_str(" characters");
                        Val::from(shown_5)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .call(&notes, "encode", Args::new([text("utf-8")]))
                    .await?]),
            )
            .await?,
            &world
                .look_up("session_rules.hosted_rooms:MAX_NOTES_BYTES")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:HostedRoomError",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("notes must be at most ");
                        shown_6 += &shown(
                            world,
                            &world
                                .look_up("session_rules.hosted_rooms:MAX_NOTES_BYTES")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_6.push_str(" bytes");
                        Val::from(shown_6)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !contains(
            world,
            &world
                .look_up("session_rules.hosted_rooms:ROUTING_MODES")
                .await?,
            &routing,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:HostedRoomError",
                    Args::new([text("routing must be 'everyone', 'lead' or 'auto'")]),
                )
                .await?,
            )
            .await);
        }
        if (equal(world, &routing, &text("lead")).await?)
            && !(world
                .is_true(
                    &world
                        .call(&lead_member_id, "strip", Args::default())
                        .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:HostedRoomError",
                    Args::new([text("lead routing needs a lead_member_id")]),
                )
                .await?,
            )
            .await);
        }
        Ok({
            let new_7 = NewDict::default();
            new_7.put(text("purpose"), purpose.clone());
            new_7.put(text("notes"), notes.clone());
            new_7.put(text("routing"), routing.clone());
            new_7.put(
                text("lead_member_id"),
                if equal(world, &routing, &text("lead")).await? {
                    world
                        .call(&lead_member_id, "strip", Args::default())
                        .await?
                } else {
                    text("")
                },
            );
            new_7.done()
        })
    })
}

/// `session_rules.hosted_rooms:context_from_payload`
fn context_from_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        if payload.is_none() {
            return call(
                world,
                "builtins:dict",
                Args::new([world
                    .look_up("session_rules.hosted_rooms:_EMPTY_CONTEXT")
                    .await?]),
            )
            .await;
        }
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .look_up("session_rules.hosted_rooms:_EMPTY_CONTEXT")
                            .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let key = part_4;
                let default = part_5;
                new_1.put(
                    key.clone(),
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_6 = world
                                .call(&payload, "get", Args::new([key.clone()]))
                                .await?;
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                default.clone()
                            }
                        }]),
                    )
                    .await?,
                );
            }
            new_1.done()
        })
    })
}

/// `session_rules.hosted_rooms:retry_fields`
fn retry_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let context = locals.take("context");
        let original = locals.take("original");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world.call(&context, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let key = part_4;
                let value = part_5;
                if !((contains(world, &original, &key).await?)
                    || (!equal(
                        world,
                        &value,
                        &item(
                            world,
                            &world
                                .look_up("session_rules.hosted_rooms:_EMPTY_CONTEXT")
                                .await?,
                            &key,
                        )
                        .await?,
                    )
                    .await?))
                {
                    continue;
                }
                new_1.put(key.clone(), value.clone());
            }
            new_1.done()
        })
    })
}

/// `session_rules.hosted_rooms:_claim_values`
fn claim_values(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let claims = locals.take("claims");
        let keys = locals.take("keys");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &keys).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let key = thing_3;
                new_1.put(
                    key.clone(),
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_4 =
                                world.call(&claims, "get", Args::new([key.clone()])).await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                );
            }
            new_1.done()
        })
    })
}

/// `session_rules.hosted_rooms:room_grant_scope_key`
fn room_grant_scope_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let claims = locals.take("claims");
        let fields = call(
            world,
            "session_rules.hosted_rooms:_claim_values",
            Args::new([
                claims.clone(),
                Val::tuple([
                    text("room_id"),
                    text("home_install_id"),
                    text("authority_gateway_id"),
                    text("authority_epoch"),
                    text("member_id"),
                    text("target_install_id"),
                    text("target_profile"),
                ]),
            ]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:all",
                    Args::new([world.call(&fields, "values", Args::default()).await?]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:HostedRoomError",
                    Args::new([text("room grant scope is incomplete")]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &call(
                    world,
                    "hashlib:sha256",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "session_rules.hosted_rooms:compact_json",
                                Args::new([fields.clone()]),
                            )
                            .await?,
                            "encode",
                            Args::new([text("utf-8")]),
                        )
                        .await?]),
                )
                .await?,
                "hexdigest",
                Args::default(),
            )
            .await
    })
}

/// `session_rules.hosted_rooms:_control_event`
fn control_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        let epoch = locals.take("epoch");
        let payload = locals.take("payload");
        Ok(Val::tuple([
            {
                let mut shown_1 = String::new();
                shown_1.push_str("system:authority-");
                shown_1 += &shown(world, &kind, ' ', "").await?;
                shown_1.push_str(":");
                shown_1 += &shown(world, &epoch, ' ', "").await?;
                Val::from(shown_1)
            },
            {
                let mut shown_2 = String::new();
                shown_2.push_str("authority.");
                shown_2 += &shown(world, &kind, ' ', "").await?;
                Val::from(shown_2)
            },
            call(
                world,
                "session_rules.hosted_rooms:_actor_json",
                Args::new([world
                    .look_up("session_rules.hosted_rooms:_SYSTEM_ACTOR")
                    .await?]),
            )
            .await?,
            call(
                world,
                "session_rules.hosted_rooms:_payload_json",
                Args::new([payload.clone()]),
            )
            .await?,
        ]))
    })
}

/// `session_rules.hosted_rooms:_event_bytes`
fn event_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        call(
            world,
            "session_rules.hosted_rooms:utf8_len",
            Args::new([
                call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &event, &text("event_id")).await?]),
                )
                .await?,
                call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &event, &text("kind")).await?]),
                )
                .await?,
                call(
                    world,
                    "json:dumps",
                    Args::new([item(world, &event, &text("actor")).await?])
                        .with("ensure_ascii", Val::Bool(false))
                        .with("separators", Val::tuple([text(","), text(":")])),
                )
                .await?,
                call(
                    world,
                    "json:dumps",
                    Args::new([item(world, &event, &text("payload")).await?])
                        .with("ensure_ascii", Val::Bool(false))
                        .with("separators", Val::tuple([text(","), text(":")])),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `session_rules.hosted_rooms:_validate_page`
fn validate_page(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let page = locals.take("page");
        if !(world
            .is_instance(&page, &world.name("builtins:dict")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:ReplicaError",
                    Args::new([text("page must be an object")]),
                )
                .await?,
            )
            .await);
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&page, "get", Args::new([text("events")]))
                    .await?,
                world
                    .call(&page, "get", Args::new([text("authority")]))
                    .await?,
            ]),
        )
        .await?;
        let events = part_1;
        let authority = part_2;
        if !(world
            .is_instance(&events, &world.name("builtins:list")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:ReplicaError",
                    Args::new([text("page.events must be a list")]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_instance(&authority, &world.name("builtins:dict")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:ReplicaError",
                    Args::new([text("page.authority is required for replication")]),
                )
                .await?,
            )
            .await);
        }
        let gateway_id = call(
            world,
            "session_rules.hosted_rooms:_validate_identifier",
            Args::new([world
                .call(&authority, "get", Args::new([text("gateway_id")]))
                .await?])
            .with("label", text("page.authority.gateway_id"))
            .with(
                "max_chars",
                world
                    .look_up("session_rules.hosted_rooms:MAX_ACTOR_ID_CHARS")
                    .await?,
            ),
        )
        .await?;
        let epoch = call(
            world,
            "session_rules.hosted_rooms:_positive_int",
            Args::new([world
                .call(&authority, "get", Args::new([text("epoch")]))
                .await?])
            .with(
                "message",
                text("page.authority.epoch must be a positive integer"),
            ),
        )
        .await?;
        let mut previous_seq = Val::None;
        let mut field = Val::None;
        let mut each_3 = Each::of(world, &events).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let event = thing_4;
            if !(world
                .is_instance(&event, &world.name("builtins:dict")?)
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_rooms:ReplicaError",
                        Args::new([text("page events must be objects")]),
                    )
                    .await?,
                )
                .await);
            }
            let seq = call(
                world,
                "session_rules.hosted_rooms:_positive_int",
                Args::new([world.call(&event, "get", Args::new([text("seq")])).await?])
                    .with("message", text("event.seq must be a positive integer")),
            )
            .await?;
            if !previous_seq.is_none()
                && (!equal(
                    world,
                    &seq,
                    &op(world, Op::Add, &previous_seq, &Val::Int(1)).await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_rooms:ReplicaGapError",
                        Args::new([text("page events must be contiguous")]),
                    )
                    .await?,
                )
                .await);
            }
            previous_seq = seq.clone();
            let mut each_5 = Each::of(world, &Val::tuple([text("event_id"), text("kind")])).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                field = thing_6;
                if !(world
                    .is_instance(
                        &world
                            .call(&event, "get", Args::new([field.clone()]))
                            .await?,
                        &world.name("builtins:str")?,
                    )
                    .await?)
                    || !(world.is_true(&item(world, &event, &field).await?).await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "session_rules.hosted_rooms:ReplicaError",
                            Args::new([{
                                let mut shown_7 = String::new();
                                shown_7.push_str("event.");
                                shown_7 += &shown(world, &field, ' ', "").await?;
                                shown_7.push_str(" must be a non-empty string");
                                Val::from(shown_7)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
            }
            if !(world
                .is_instance(
                    &world
                        .call(&event, "get", Args::new([text("actor")]))
                        .await?,
                    &world.name("builtins:dict")?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_rooms:ReplicaError",
                        Args::new([text("event.actor must be an object")]),
                    )
                    .await?,
                )
                .await);
            }
            if !contains(world, &event, &text("payload")).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_rooms:ReplicaError",
                        Args::new([text("event.payload is required")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        Ok(Val::tuple([events.clone(), {
            let new_8 = NewDict::default();
            new_8.put(text("gateway_id"), gateway_id.clone());
            new_8.put(text("epoch"), epoch.clone());
            new_8.done()
        }]))
    })
}

/// `session_rules.hosted_rooms:encode`
fn encode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        call(
            world,
            "json:dumps",
            Args::new([value.clone()])
                .with("sort_keys", Val::Bool(true))
                .with("separators", Val::tuple([text(","), text(":")]))
                .with("ensure_ascii", Val::Bool(false))
                .with("allow_nan", Val::Bool(false)),
        )
        .await
    })
}

/// `session_rules.hosted_rooms:digest`
fn digest(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        world
            .call(
                &call(
                    world,
                    "hashlib:sha256",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "session_rules.hosted_rooms:encode",
                                Args::new([value.clone()]),
                            )
                            .await?,
                            "encode",
                            Args::new([text("utf-8")]),
                        )
                        .await?]),
                )
                .await?,
                "hexdigest",
                Args::default(),
            )
            .await
    })
}

/// `session_rules.hosted_rooms:_fields`
fn fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let fields = locals.take("fields");
        if !(world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?)
            || (!equal(
                world,
                &call(world, "builtins:set", Args::new([value.clone()])).await?,
                &fields,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:WorkRecordError",
                    Args::new([text("work record fields are invalid")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `session_rules.hosted_rooms:_integer`
fn integer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let minimum = locals.take("minimum");
        if (!is_same(
            &call(world, "builtins:type", Args::new([value.clone()])).await?,
            &world.name("builtins:int")?,
        )) || !('compare: {
            let side_3 = minimum.clone();
            let side_1 = value.clone();
            if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_2 = op(world, Op::Pow, &Val::Int(2), &Val::Int(63)).await?;
            if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_lt).await?) {
                break 'compare false;
            }
            true
        }) {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:WorkRecordError",
                    Args::new([text("work record integer is invalid")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `session_rules.hosted_rooms:_id`
fn id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !equal(
            world,
            &call(
                world,
                "session_rules.hosted_rooms:identifier",
                Args::new([value.clone()])
                    .with("label", text("record identity"))
                    .with(
                        "error",
                        world
                            .look_up("session_rules.hosted_rooms:WorkRecordError")
                            .await?,
                    )
                    .with("max_chars", Val::Int(256)),
            )
            .await?,
            &value,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:WorkRecordError",
                    Args::new([text("work record identity is not canonical")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `session_rules.hosted_rooms:_sha`
fn sha(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
            || (call(
                world,
                "re:fullmatch",
                Args::new([text("[0-9a-f]{64}"), value.clone()]),
            )
            .await?
            .is_none())
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:WorkRecordError",
                    Args::new([text("work record digest is invalid")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `session_rules.hosted_rooms:_validate_tasks`
fn validate_tasks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let tasks = locals.take("tasks");
        let task_ids = call(world, "builtins:set", Args::default()).await?;
        let mut name = Val::None;
        let mut each_1 = Each::of(world, &tasks).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let task = thing_2;
            call(
                world,
                "session_rules.hosted_rooms:_fields",
                Args::new([
                    task.clone(),
                    world
                        .look_up("session_rules.hosted_rooms:_TASK_FIELDS")
                        .await?,
                ]),
            )
            .await?;
            let mut each_3 = Each::of(
                world,
                &Val::tuple([
                    text("task_id"),
                    text("thread_id"),
                    text("turn_id"),
                    text("member_id"),
                    text("profile"),
                ]),
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                name = thing_4;
                call(
                    world,
                    "session_rules.hosted_rooms:_id",
                    Args::new([item(world, &task, &name).await?]),
                )
                .await?;
            }
            let mut each_5 = Each::of(
                world,
                &Val::tuple([text("settlement_id"), text("cancel_id")]),
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                name = thing_6;
                if !item(world, &task, &name).await?.is_none() {
                    call(
                        world,
                        "session_rules.hosted_rooms:_id",
                        Args::new([item(world, &task, &name).await?]),
                    )
                    .await?;
                }
            }
            let mut each_7 = Each::of(
                world,
                &Val::tuple([text("execution_generation"), text("cancel_generation")]),
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                name = thing_8;
                call(
                    world,
                    "session_rules.hosted_rooms:_integer",
                    Args::new([item(world, &task, &name).await?]),
                )
                .await?;
            }
            call(
                world,
                "session_rules.hosted_rooms:_integer",
                Args::new([item(world, &task, &text("source_event_seq")).await?])
                    .with("minimum", Val::Int(1)),
            )
            .await?;
            call(
                world,
                "session_rules.hosted_rooms:_sha",
                Args::new([item(world, &task, &text("payload_sha256")).await?]),
            )
            .await?;
            if (ordered(
                world,
                &item(world, &task, &text("source_event_seq")).await?,
                &item(
                    world,
                    &item(world, &record, &text("history")).await?,
                    &text("seq"),
                )
                .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
                || (!contains(
                    world,
                    &world.look_up("session_rules.hosted_rooms:_PHASES").await?,
                    &item(world, &task, &text("phase")).await?,
                )
                .await?)
                || (contains(
                    world,
                    &task_ids,
                    &item(world, &task, &text("task_id")).await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_rooms:WorkRecordError",
                        Args::new([text("work record task conflicts")]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .call(
                    &task_ids,
                    "add",
                    Args::new([item(world, &task, &text("task_id")).await?]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `session_rules.hosted_rooms:_validate_receipts`
fn validate_receipts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let receipts = locals.take("receipts");
        let v2 = locals.take("v2");
        let receipt_ids = call(world, "builtins:set", Args::default()).await?;
        let mut name = Val::None;
        let mut each_1 = Each::of(world, &receipts).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let receipt = thing_2;
            call(
                world,
                "session_rules.hosted_rooms:_fields",
                Args::new([
                    receipt.clone(),
                    world
                        .look_up("session_rules.hosted_rooms:_RECEIPT_FIELDS")
                        .await?,
                ]),
            )
            .await?;
            let mut each_3 = Each::of(
                world,
                &op(
                    world,
                    Op::Sub,
                    &world
                        .look_up("session_rules.hosted_rooms:_RECEIPT_FIELDS")
                        .await?,
                    &set(
                        world,
                        vec![text("authority_epoch"), text("execution_generation")],
                    )
                    .await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                name = thing_4;
                call(
                    world,
                    "session_rules.hosted_rooms:_id",
                    Args::new([item(world, &receipt, &name).await?]),
                )
                .await?;
            }
            call(
                world,
                "session_rules.hosted_rooms:_integer",
                Args::new([item(world, &receipt, &text("execution_generation")).await?])
                    .with("minimum", Val::Int(1)),
            )
            .await?;
            call(
                world,
                "session_rules.hosted_rooms:_integer",
                Args::new([item(world, &receipt, &text("authority_epoch")).await?])
                    .with("minimum", Val::Int(1)),
            )
            .await?;
            if (!equal(
                world,
                &item(world, &receipt, &text("room_id")).await?,
                &item(world, &record, &text("room_id")).await?,
            )
            .await?)
                || (!equal(
                    world,
                    &item(world, &receipt, &text("authority_gateway_id")).await?,
                    &item(world, &receipt, &text("home_install_id")).await?,
                )
                .await?)
                || (!world.is_true(&v2).await?
                    && ((!equal(
                        world,
                        &item(world, &receipt, &text("home_install_id")).await?,
                        &item(world, &record, &text("home_install_id")).await?,
                    )
                    .await?)
                        || (!equal(
                            world,
                            &item(world, &receipt, &text("authority_epoch")).await?,
                            &Val::Int(1),
                        )
                        .await?)))
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_rooms:WorkRecordError",
                        Args::new([text("work record receipt lineage conflicts")]),
                    )
                    .await?,
                )
                .await);
            }
            let key = call(
                world,
                "builtins:tuple",
                Args::new([list({
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(
                        world,
                        &call(
                            world,
                            "builtins:sorted",
                            Args::new([op(
                                world,
                                Op::Sub,
                                &world
                                    .look_up("session_rules.hosted_rooms:_RECEIPT_FIELDS")
                                    .await?,
                                &set(world, vec![text("run_id"), text("session_id")]).await?,
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let k = thing_7;
                        all_5.push(item(world, &receipt, &k).await?);
                    }
                    all_5
                })]),
            )
            .await?;
            if contains(world, &receipt_ids, &key).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_rooms:WorkRecordError",
                        Args::new([text("work record receipt is duplicated")]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .call(&receipt_ids, "add", Args::new([key.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `session_rules.hosted_rooms:_validate_stop`
fn validate_stop(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        call(
            world,
            "session_rules.hosted_rooms:_fields",
            Args::new([
                item(world, &record, &text("stop")).await?,
                set(
                    world,
                    vec![
                        text("closing"),
                        text("revocation_complete"),
                        text("seq"),
                        text("cancel_id"),
                    ],
                )
                .await?,
            ]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([text("closing"), text("revocation_complete")]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            if !is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([
                        item(world, &item(world, &record, &text("stop")).await?, &key).await?,
                    ]),
                )
                .await?,
                &world.name("builtins:bool")?,
            ) {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_rooms:WorkRecordError",
                        Args::new([text("work record closing fact is invalid")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        call(
            world,
            "session_rules.hosted_rooms:_integer",
            Args::new([item(
                world,
                &item(world, &record, &text("stop")).await?,
                &text("seq"),
            )
            .await?]),
        )
        .await?;
        if ordered(
            world,
            &item(
                world,
                &item(world, &record, &text("stop")).await?,
                &text("seq"),
            )
            .await?,
            &item(
                world,
                &item(world, &record, &text("history")).await?,
                &text("seq"),
            )
            .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:WorkRecordError",
                    Args::new([text("work record stop is beyond its prefix")]),
                )
                .await?,
            )
            .await);
        }
        if !item(
            world,
            &item(world, &record, &text("stop")).await?,
            &text("cancel_id"),
        )
        .await?
        .is_none()
        {
            call(
                world,
                "session_rules.hosted_rooms:_id",
                Args::new([item(
                    world,
                    &item(world, &record, &text("stop")).await?,
                    &text("cancel_id"),
                )
                .await?]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `session_rules.hosted_rooms:_validate_availability`
fn validate_availability(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        if (!contains(
            world,
            &set(world, vec![text("available"), text("unavailable")]).await?,
            &item(world, &record, &text("availability")).await?,
        )
        .await?)
            || (!contains(
                world,
                &set(
                    world,
                    vec![
                        Val::None,
                        text("task_store_missing"),
                        text("unsupported_task"),
                        text("bounds_exceeded"),
                    ],
                )
                .await?,
                &item(world, &record, &text("reason")).await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:WorkRecordError",
                    Args::new([text("work record availability is invalid")]),
                )
                .await?,
            )
            .await);
        }
        if !equal(
            world,
            &Val::Bool(
                equal(
                    world,
                    &item(world, &record, &text("availability")).await?,
                    &text("available"),
                )
                .await?,
            ),
            &Val::Bool(item(world, &record, &text("reason")).await?.is_none()),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:WorkRecordError",
                    Args::new([text("work record availability conflicts")]),
                )
                .await?,
            )
            .await);
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                item(world, &record, &text("tasks")).await?,
                item(world, &record, &text("receipts")).await?,
            ]),
        )
        .await?;
        let tasks = part_1;
        let receipts = part_2;
        if !(world
            .is_instance(&tasks, &world.name("builtins:list")?)
            .await?)
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([tasks.clone()])).await?,
                &world
                    .look_up("session_rules.hosted_rooms:MAX_TASKS")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
            || !(world
                .is_instance(&receipts, &world.name("builtins:list")?)
                .await?)
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([receipts.clone()])).await?,
                &world
                    .look_up("session_rules.hosted_rooms:MAX_RECEIPTS")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:WorkRecordError",
                    Args::new([text("work record list exceeds its bound")]),
                )
                .await?,
            )
            .await);
        }
        if (equal(
            world,
            &item(world, &record, &text("availability")).await?,
            &text("unavailable"),
        )
        .await?)
            && (world.is_true(&tasks).await? || world.is_true(&receipts).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:WorkRecordError",
                    Args::new([text("unavailable work record must not appear complete")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `session_rules.hosted_rooms:validate`
fn validate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let v2 = {
            let first_2 = Val::Bool(
                world
                    .is_instance(&record, &world.name("builtins:dict")?)
                    .await?,
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(is_same(
                        &call(
                            world,
                            "builtins:type",
                            Args::new([world
                                .call(&record, "get", Args::new([text("version")]))
                                .await?]),
                        )
                        .await?,
                        &world.name("builtins:int")?,
                    ));
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            equal(
                                world,
                                &item(world, &record, &text("version")).await?,
                                &Val::Int(2),
                            )
                            .await?,
                        )
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        };
        call(
            world,
            "session_rules.hosted_rooms:_fields",
            Args::new([
                record.clone(),
                if world.is_true(&v2).await? {
                    op(
                        world,
                        Op::Or,
                        &world.look_up("session_rules.hosted_rooms:_FIELDS").await?,
                        &set(world, vec![text("lineage_sha256"), text("incompleteness")]).await?,
                    )
                    .await?
                } else {
                    world.look_up("session_rules.hosted_rooms:_FIELDS").await?
                },
            ]),
        )
        .await?;
        if (!is_same(
            &call(
                world,
                "builtins:type",
                Args::new([item(world, &record, &text("version")).await?]),
            )
            .await?,
            &world.name("builtins:int")?,
        )) || (!contains(
            world,
            &set(world, vec![Val::Int(1), Val::Int(2)]).await?,
            &item(world, &record, &text("version")).await?,
        )
        .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:WorkRecordError",
                    Args::new([text("work record version is unsupported")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "session_rules.hosted_rooms:_id",
            Args::new([item(world, &record, &text("room_id")).await?]),
        )
        .await?;
        call(
            world,
            "session_rules.hosted_rooms:_id",
            Args::new([item(world, &record, &text("home_install_id")).await?]),
        )
        .await?;
        call(
            world,
            "session_rules.hosted_rooms:_fields",
            Args::new([
                item(world, &record, &text("authority")).await?,
                set(world, vec![text("gateway_id"), text("epoch")]).await?,
            ]),
        )
        .await?;
        call(
            world,
            "session_rules.hosted_rooms:_integer",
            Args::new([item(
                world,
                &item(world, &record, &text("authority")).await?,
                &text("epoch"),
            )
            .await?])
            .with("minimum", Val::Int(1)),
        )
        .await?;
        if (!equal(
            world,
            &item(
                world,
                &item(world, &record, &text("authority")).await?,
                &text("gateway_id"),
            )
            .await?,
            &item(world, &record, &text("home_install_id")).await?,
        )
        .await?)
            || (!world.is_true(&v2).await?
                && (!equal(
                    world,
                    &item(
                        world,
                        &item(world, &record, &text("authority")).await?,
                        &text("epoch"),
                    )
                    .await?,
                    &Val::Int(1),
                )
                .await?))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:WorkRecordError",
                    Args::new([text("work record authority is unsupported")]),
                )
                .await?,
            )
            .await);
        }
        if world.is_true(&v2).await? {
            call(
                world,
                "session_rules.hosted_rooms:_sha",
                Args::new([item(world, &record, &text("lineage_sha256")).await?]),
            )
            .await?;
            if !equal(
                world,
                &item(world, &record, &text("incompleteness")).await?,
                &list(vec![text("prior_authority_work_unknown")]),
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_rooms:WorkRecordError",
                        Args::new([text("work record incompleteness is required")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        call(
            world,
            "session_rules.hosted_rooms:_sha",
            Args::new([item(world, &record, &text("roster_sha256")).await?]),
        )
        .await?;
        call(
            world,
            "session_rules.hosted_rooms:_integer",
            Args::new([item(world, &record, &text("revision")).await?])
                .with("minimum", Val::Int(1)),
        )
        .await?;
        call(
            world,
            "session_rules.hosted_rooms:_fields",
            Args::new([
                item(world, &record, &text("history")).await?,
                set(world, vec![text("seq"), text("event_sha256")]).await?,
            ]),
        )
        .await?;
        call(
            world,
            "session_rules.hosted_rooms:_integer",
            Args::new([item(
                world,
                &item(world, &record, &text("history")).await?,
                &text("seq"),
            )
            .await?]),
        )
        .await?;
        call(
            world,
            "session_rules.hosted_rooms:_sha",
            Args::new([item(
                world,
                &item(world, &record, &text("history")).await?,
                &text("event_sha256"),
            )
            .await?]),
        )
        .await?;
        if !equal(
            world,
            &item(world, &record, &text("limitations")).await?,
            &world
                .look_up("session_rules.hosted_rooms:LIMITATIONS")
                .await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:WorkRecordError",
                    Args::new([text("work record limitations are required")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "session_rules.hosted_rooms:_validate_availability",
            Args::new([record.clone()]),
        )
        .await?;
        call(
            world,
            "session_rules.hosted_rooms:_validate_tasks",
            Args::new([record.clone(), item(world, &record, &text("tasks")).await?]),
        )
        .await?;
        call(
            world,
            "session_rules.hosted_rooms:_validate_receipts",
            Args::new([
                record.clone(),
                item(world, &record, &text("receipts")).await?,
                v2.clone(),
            ]),
        )
        .await?;
        call(
            world,
            "session_rules.hosted_rooms:_validate_stop",
            Args::new([record.clone()]),
        )
        .await?;
        call(
            world,
            "session_rules.hosted_rooms:_sha",
            Args::new([item(world, &record, &text("digest")).await?]),
        )
        .await?;
        if !equal(
            world,
            &item(world, &record, &text("digest")).await?,
            &call(
                world,
                "session_rules.hosted_rooms:digest",
                Args::new([{
                    let new_3 = NewDict::default();
                    let mut each_4 =
                        Each::of(world, &world.call(&record, "items", Args::default()).await?)
                            .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let [part_6, part_7] = unpack(world, &thing_5).await?;
                        let k = part_6;
                        let v = part_7;
                        if !(!contains(
                            world,
                            &set(world, vec![text("revision"), text("digest")]).await?,
                            &k,
                        )
                        .await?)
                        {
                            continue;
                        }
                        new_3.put(k.clone(), v.clone());
                    }
                    new_3.done()
                }]),
            )
            .await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:WorkRecordError",
                    Args::new([text("work record content digest conflicts")]),
                )
                .await?,
            )
            .await);
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .call(
                        &call(
                            world,
                            "session_rules.hosted_rooms:encode",
                            Args::new([record.clone()]),
                        )
                        .await?,
                        "encode",
                        Args::new([text("utf-8")]),
                    )
                    .await?]),
            )
            .await?,
            &world
                .look_up("session_rules.hosted_rooms:MAX_BYTES")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:WorkRecordError",
                    Args::new([text("work record exceeds its byte bound")]),
                )
                .await?,
            )
            .await);
        }
        Ok(record.clone())
    })
}

/// `session_rules.hosted_rooms:_validate_roster`
fn validate_roster(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let members = locals.take("members");
        if !equal(
            world,
            &call(
                world,
                "session_rules.hosted_rooms:roster_digest",
                Args::new([members.clone()]),
            )
            .await?,
            &item(world, &record, &text("roster_sha256")).await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:WorkRecordError",
                    Args::new([text("work record roster conflicts")]),
                )
                .await?,
            )
            .await);
        }
        let roster = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &members).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let m = thing_3;
                new_1.put(
                    world
                        .call(
                            &m,
                            "get",
                            Args::new([
                                text("member_id"),
                                world.call(&m, "get", Args::new([text("profile")])).await?,
                            ]),
                        )
                        .await?,
                    m.clone(),
                );
            }
            new_1.done()
        };
        let mut each_4 = Each::of(world, &item(world, &record, &text("tasks")).await?).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let task = thing_5;
            if !equal(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &roster,
                                "get",
                                Args::new([
                                    item(world, &task, &text("member_id")).await?,
                                    NewDict::default().done(),
                                ]),
                            )
                            .await?,
                        "get",
                        Args::new([text("profile")]),
                    )
                    .await?,
                &item(world, &task, &text("profile")).await?,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_rooms:WorkRecordError",
                        Args::new([text("work record task target conflicts")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let mut each_6 = Each::of(world, &item(world, &record, &text("receipts")).await?).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let receipt = thing_7;
            let target = world
                .call(
                    &world
                        .call(
                            &roster,
                            "get",
                            Args::new([
                                item(world, &receipt, &text("member_id")).await?,
                                NewDict::default().done(),
                            ]),
                        )
                        .await?,
                    "get",
                    Args::new([text("target"), NewDict::default().done()]),
                )
                .await?;
            if (!equal(
                world,
                &world
                    .call(&target, "get", Args::new([text("kind")]))
                    .await?,
                &text("peer"),
            )
            .await?)
                || (!equal(
                    world,
                    &world
                        .call(&target, "get", Args::new([text("installation_id")]))
                        .await?,
                    &item(world, &receipt, &text("target_install_id")).await?,
                )
                .await?)
                || (!equal(
                    world,
                    &world
                        .call(&target, "get", Args::new([text("profile")]))
                        .await?,
                    &item(world, &receipt, &text("target_profile")).await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_rooms:WorkRecordError",
                        Args::new([text("work record receipt target conflicts")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        Ok(Val::None)
    })
}

/// `session_rules.hosted_rooms:roster_digest`
fn roster_digest(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let members = locals.take("members");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "session_rules.hosted_rooms:_validate_members",
                Args::new([members.clone()]),
            )
            .await?,
        )
        .await?;
        let _unused = part_1;
        let encoded = part_2;
        world
            .call(
                &call(
                    world,
                    "hashlib:sha256",
                    Args::new([world
                        .call(&encoded, "encode", Args::new([text("utf-8")]))
                        .await?]),
                )
                .await?,
                "hexdigest",
                Args::default(),
            )
            .await
    })
}

/// `session_rules.hosted_rooms:retained_fields`
fn retained_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let table = locals.take("table");
        let mut fields = list(vec![
            text("room_id"),
            text("revision"),
            text("digest"),
            text("record_json"),
        ]);
        fields = change(
            world,
            Op::Add,
            &fields,
            &if equal(
                world,
                &table,
                &world
                    .look_up("session_rules.hosted_rooms:INVALID_TABLE")
                    .await?,
            )
            .await?
            {
                list(vec![text("source_table")])
            } else {
                list(vec![text("producer_gateway_id"), text("producer_epoch")])
            },
        )
        .await?;
        if equal(
            world,
            &table,
            &world
                .look_up("session_rules.hosted_rooms:INVALID_TABLE")
                .await?,
        )
        .await?
        {
            fields = change(
                world,
                Op::Add,
                &fields,
                &list(vec![
                    text("target_install_id"),
                    text("route_generation"),
                    text("status"),
                ]),
            )
            .await?;
        }
        Ok(fields.clone())
    })
}

/// `session_rules.hosted_rooms:validate_stored`
fn validate_stored(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let mut record = Val::None;
        let mut done_1 = block(async {
            record = call(
                world,
                "session_rules.hosted_rooms:validate",
                Args::new([call(
                    world,
                    "json:loads",
                    Args::new([item(world, &row, &text("record_json")).await?]),
                )
                .await?]),
            )
            .await?;
            if (equal(
                world,
                &item(world, &row, &text("disposition")).await?,
                &text("invalid"),
            )
            .await?)
                || (!equal(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_rooms:scope",
                        Args::new([record.clone()]),
                    )
                    .await?,
                    &Val::tuple([
                        item(world, &row, &text("room_id")).await?,
                        item(world, &row, &text("producer_gateway_id")).await?,
                        item(world, &row, &text("producer_epoch")).await?,
                    ]),
                )
                .await?)
                || (!equal(
                    world,
                    &item(world, &record, &text("revision")).await?,
                    &item(world, &row, &text("revision")).await?,
                )
                .await?)
                || (!equal(
                    world,
                    &item(world, &record, &text("digest")).await?,
                    &item(world, &row, &text("digest")).await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_rooms:WorkRecordError",
                        Args::new([text("stored work metadata conflicts with record scope")]),
                    )
                    .await?,
                )
                .await);
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:KeyError")?,
                    world.name("builtins:RecursionError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "session_rules.hosted_rooms:InvalidStoredWorkRecord",
                            Args::new([text("stored work evidence is invalid")]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(record.clone())
    })
}

/// `session_rules.hosted_rooms:scope`
fn scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        Ok(Val::tuple([
            item(world, &record, &text("room_id")).await?,
            item(
                world,
                &item(world, &record, &text("authority")).await?,
                &text("gateway_id"),
            )
            .await?,
            item(
                world,
                &item(world, &record, &text("authority")).await?,
                &text("epoch"),
            )
            .await?,
        ]))
    })
}

/// `session_rules.hosted_rooms:validate_provenance`
fn validate_provenance(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let spans = locals.take("spans");
        let mut each_1 = Each::of(world, &item(world, &record, &text("tasks")).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let task = thing_2;
            call(
                world,
                "session_rules.hosted_rooms:at_sequence",
                Args::new([
                    spans.clone(),
                    item(world, &task, &text("source_event_seq")).await?,
                ]),
            )
            .await?;
        }
        let mut each_3 = Each::of(world, &item(world, &record, &text("receipts")).await?).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let receipt = thing_4;
            if !({
                let mut found_5 = false;
                let mut each_7 = Each::of(world, &spans).await?;
                'search_6: while let Some(thing_8) = each_7.next(world).await? {
                    let s = thing_8;
                    if (('compare: {
                        let side_11 = world.get(&s, "gateway_id").await?;
                        let side_9 = item(world, &receipt, &text("home_install_id")).await?;
                        if !(equal(world, &side_11, &side_9).await?) {
                            break 'compare false;
                        }
                        let side_10 = item(world, &receipt, &text("authority_gateway_id")).await?;
                        if !(equal(world, &side_9, &side_10).await?) {
                            break 'compare false;
                        }
                        true
                    }) && (equal(
                        world,
                        &world.get(&s, "epoch").await?,
                        &item(world, &receipt, &text("authority_epoch")).await?,
                    )
                    .await?))
                    {
                        found_5 = true;
                        break 'search_6;
                    }
                }
                found_5
            }) {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_rooms:WorkRecordError",
                        Args::new([text("work record receipt has no original authority span")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        Ok(Val::None)
    })
}

/// `session_rules.hosted_rooms:AuthoritySpan.as_mapping`
fn authority_span_as_mapping(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("gateway_id"), world.get(&this, "gateway_id").await?);
            new_1.put(text("epoch"), world.get(&this, "epoch").await?);
            new_1.put(text("from_seq"), world.get(&this, "from_seq").await?);
            new_1.done()
        })
    })
}

/// `session_rules.hosted_rooms:_gateway`
fn gateway(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let result = call(
            world,
            "session_rules.hosted_rooms:identifier",
            Args::new([value.clone()])
                .with("label", text("authority gateway"))
                .with(
                    "error",
                    world
                        .look_up("session_rules.hosted_rooms:AuthorityHistoryError")
                        .await?,
                )
                .with("max_chars", Val::Int(128)),
        )
        .await?;
        if !equal(world, &result, &value).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:AuthorityHistoryError",
                    Args::new([text("authority gateway must be canonical")]),
                )
                .await?,
            )
            .await);
        }
        Ok(result.clone())
    })
}

/// `session_rules.hosted_rooms:validate_history`
fn validate_history(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let gateway_id = locals.take("gateway_id");
        let epoch = locals.take("epoch");
        if value.is_none() {
            return Ok(Val::tuple([call(
                world,
                "session_rules.hosted_rooms:AuthoritySpan",
                Args::new([gateway_id.clone(), epoch.clone(), Val::Int(0)]),
            )
            .await?]));
        }
        if !(world
            .is_instance(&value, &world.name("builtins:list")?)
            .await?)
            || !('compare: {
                let side_3 = Val::Int(1);
                let side_1 = call(world, "builtins:len", Args::new([value.clone()])).await?;
                if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_2 = world
                    .look_up("session_rules.hosted_rooms:MAX_AUTHORITY_SPANS")
                    .await?;
                if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            })
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:AuthorityHistoryError",
                    Args::new([text("authority history exceeds its bound or is absent")]),
                )
                .await?,
            )
            .await);
        }
        let spans = list(vec![]);
        let mut each_4 = Each::of(world, &value).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let item_ = thing_5;
            if !(world
                .is_instance(&item_, &world.name("builtins:dict")?)
                .await?)
                || (!equal(
                    world,
                    &call(world, "builtins:set", Args::new([item_.clone()])).await?,
                    &set(
                        world,
                        vec![text("gateway_id"), text("epoch"), text("from_seq")],
                    )
                    .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_rooms:AuthorityHistoryError",
                        Args::new([text("authority history fields are invalid")]),
                    )
                    .await?,
                )
                .await);
            }
            let source = call(
                world,
                "session_rules.hosted_rooms:_gateway",
                Args::new([item(world, &item_, &text("gateway_id")).await?]),
            )
            .await?;
            let [part_6, part_7] = unpack(
                world,
                &Val::tuple([
                    item(world, &item_, &text("epoch")).await?,
                    item(world, &item_, &text("from_seq")).await?,
                ]),
            )
            .await?;
            let generation = part_6;
            let start = part_7;
            if (!is_same(
                &call(world, "builtins:type", Args::new([generation.clone()])).await?,
                &world.name("builtins:int")?,
            )) || !('compare: {
                let side_10 = Val::Int(1);
                let side_8 = generation.clone();
                if !(ordered(world, &side_10, &side_8, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_9 = op(world, Op::Pow, &Val::Int(2), &Val::Int(63)).await?;
                if !(ordered(world, &side_8, &side_9, std::cmp::Ordering::is_lt).await?) {
                    break 'compare false;
                }
                true
            }) || (!is_same(
                &call(world, "builtins:type", Args::new([start.clone()])).await?,
                &world.name("builtins:int")?,
            )) || !('compare: {
                let side_13 = Val::Int(0);
                let side_11 = start.clone();
                if !(ordered(world, &side_13, &side_11, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_12 = op(world, Op::Pow, &Val::Int(2), &Val::Int(63)).await?;
                if !(ordered(world, &side_11, &side_12, std::cmp::Ordering::is_lt).await?) {
                    break 'compare false;
                }
                true
            }) {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_rooms:AuthorityHistoryError",
                        Args::new([text("authority history coordinates are invalid")]),
                    )
                    .await?,
                )
                .await);
            }
            if !world.is_true(&spans).await? {
                if (!equal(world, &generation, &Val::Int(1)).await?)
                    || (!equal(world, &start, &Val::Int(0)).await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "session_rules.hosted_rooms:AuthorityHistoryError",
                            Args::new([text("authority history has no verified starting point")]),
                        )
                        .await?,
                    )
                    .await);
                }
            } else if (!equal(
                world,
                &generation,
                &op(
                    world,
                    Op::Add,
                    &world
                        .get(&item(world, &spans, &Val::Int(-1)).await?, "epoch")
                        .await?,
                    &Val::Int(1),
                )
                .await?,
            )
            .await?)
                || (ordered(
                    world,
                    &start,
                    &world
                        .get(&item(world, &spans, &Val::Int(-1)).await?, "from_seq")
                        .await?,
                    std::cmp::Ordering::is_le,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "session_rules.hosted_rooms:AuthorityHistoryError",
                        Args::new([text("authority history has a gap or unordered boundary")]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .call(
                    &spans,
                    "append",
                    Args::new([call(
                        world,
                        "session_rules.hosted_rooms:AuthoritySpan",
                        Args::new([source.clone(), generation.clone(), start.clone()]),
                    )
                    .await?]),
                )
                .await?;
        }
        if !equal(
            world,
            &Val::tuple([
                world
                    .get(&item(world, &spans, &Val::Int(-1)).await?, "gateway_id")
                    .await?,
                world
                    .get(&item(world, &spans, &Val::Int(-1)).await?, "epoch")
                    .await?,
            ]),
            &Val::tuple([gateway_id.clone(), epoch.clone()]),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "session_rules.hosted_rooms:AuthorityHistoryError",
                    Args::new([text("authority history does not reach the current owner")]),
                )
                .await?,
            )
            .await);
        }
        call(world, "builtins:tuple", Args::new([spans.clone()])).await
    })
}

/// `session_rules.hosted_rooms:at_sequence`
fn at_sequence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let history = locals.take("history");
        let seq = locals.take("seq");
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:reversed", Args::new([history.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let span = thing_2;
            if ordered(
                world,
                &seq,
                &world.get(&span, "from_seq").await?,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                return Ok(span.clone());
            }
        }
        return Err(raised(
            world,
            &call(
                world,
                "session_rules.hosted_rooms:AuthorityHistoryError",
                Args::new([text("event precedes the known authority history")]),
            )
            .await?,
        )
        .await);
    })
}

pub(super) static NAMES: Names = &[
    code!("session_rules.hosted_rooms:identifier", identifier),
    code!("session_rules.hosted_rooms:bounded_int", bounded_int),
    code!("session_rules.hosted_rooms:exact_fields", exact_fields),
    code!("session_rules.hosted_rooms:text", text_),
    code!("session_rules.hosted_rooms:compact_json", compact_json),
    code!("session_rules.hosted_rooms:canonical_json", canonical_json),
    code!("session_rules.hosted_rooms:utf8_len", utf8_len),
    code!("session_rules.hosted_rooms:clock", clock),
    code!("session_rules.hosted_rooms:_actor_id", actor_id),
    code!(
        "session_rules.hosted_rooms:_require_positive_int",
        require_positive_int
    ),
    code!("session_rules.hosted_rooms:_bounded_limit", bounded_limit),
    code!("session_rules.hosted_rooms:_non_negative", non_negative),
    code!(
        "session_rules.hosted_rooms:_system_actor_json",
        system_actor_json
    ),
    code!(
        "session_rules.hosted_rooms:_claim_payload_json",
        claim_payload_json
    ),
    code!("session_rules.hosted_rooms:user_event_id", user_event_id),
    code!(
        "session_rules.hosted_rooms:_validate_members",
        validate_members
    ),
    code!(
        "session_rules.hosted_rooms:_legacy_members_match",
        legacy_members_match
    ),
    code!(
        "session_rules.hosted_rooms:_kept_seat_gains_local_target",
        kept_seat_gains_local_target
    ),
    code!(
        "session_rules.hosted_rooms:check_member_edit",
        check_member_edit
    ),
    code!("session_rules.hosted_rooms:_validate_actor", validate_actor),
    code!(
        "session_rules.hosted_rooms:validate_context",
        validate_context
    ),
    code!(
        "session_rules.hosted_rooms:context_from_payload",
        context_from_payload
    ),
    code!("session_rules.hosted_rooms:retry_fields", retry_fields),
    code!("session_rules.hosted_rooms:_claim_values", claim_values),
    code!(
        "session_rules.hosted_rooms:room_grant_scope_key",
        room_grant_scope_key
    ),
    code!("session_rules.hosted_rooms:_control_event", control_event),
    code!("session_rules.hosted_rooms:_event_bytes", event_bytes),
    code!("session_rules.hosted_rooms:_validate_page", validate_page),
    code!("session_rules.hosted_rooms:encode", encode),
    code!("session_rules.hosted_rooms:digest", digest),
    code!("session_rules.hosted_rooms:_fields", fields),
    code!("session_rules.hosted_rooms:_integer", integer),
    code!("session_rules.hosted_rooms:_id", id),
    code!("session_rules.hosted_rooms:_sha", sha),
    code!("session_rules.hosted_rooms:_validate_tasks", validate_tasks),
    code!(
        "session_rules.hosted_rooms:_validate_receipts",
        validate_receipts
    ),
    code!("session_rules.hosted_rooms:_validate_stop", validate_stop),
    code!(
        "session_rules.hosted_rooms:_validate_availability",
        validate_availability
    ),
    code!("session_rules.hosted_rooms:validate", validate),
    code!(
        "session_rules.hosted_rooms:_validate_roster",
        validate_roster
    ),
    code!("session_rules.hosted_rooms:roster_digest", roster_digest),
    code!(
        "session_rules.hosted_rooms:retained_fields",
        retained_fields
    ),
    code!(
        "session_rules.hosted_rooms:validate_stored",
        validate_stored
    ),
    code!("session_rules.hosted_rooms:scope", scope),
    code!(
        "session_rules.hosted_rooms:validate_provenance",
        validate_provenance
    ),
    code!(
        "session_rules.hosted_rooms:AuthoritySpan.as_mapping",
        authority_span_as_mapping
    ),
    code!("session_rules.hosted_rooms:_gateway", gateway),
    code!(
        "session_rules.hosted_rooms:validate_history",
        validate_history
    ),
    code!("session_rules.hosted_rooms:at_sequence", at_sequence),
];
