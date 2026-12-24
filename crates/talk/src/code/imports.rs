//! `session_rules.imports` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.imports:_import_text_or_none`
fn import_text_or_none(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let field = locals.take("field");
        if value.is_none()
            || world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
        {
            return Ok(value.clone());
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:ValueError",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &field, ' ', "").await?;
                    shown_1.push_str(" must be a string");
                    Val::from(shown_1)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `session_rules.imports:_import_int_or_none`
fn import_int_or_none(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let field = locals.take("field");
        let mut done_1 = block(async {
            return Ok(Flow::Return(if value.is_none() {
                Val::None
            } else {
                call(world, "builtins:int", Args::new([value.clone()])).await?
            }));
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
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3 += &shown(world, &field, ' ', "").await?;
                                shown_3.push_str(" must be an integer");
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
        Ok(Val::None)
    })
}

/// `session_rules.imports:_import_non_finite_path`
fn import_non_finite_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let path = locals.take("path");
        let pending = list(vec![Val::tuple([value.clone(), path.clone()])]);
        while world.is_true(&pending).await? {
            let [part_1, part_2] =
                unpack(world, &world.call(&pending, "pop", Args::default()).await?).await?;
            let current = part_1;
            let current_path = part_2;
            if world
                .is_instance(&current, &world.name("builtins:float")?)
                .await?
                && !(world
                    .is_true(&call(world, "math:isfinite", Args::new([current.clone()])).await?)
                    .await?)
            {
                return Ok(current_path.clone());
            }
            if world
                .is_instance(&current, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(
                        &pending,
                        "extend",
                        Args::new([list({
                            let mut all_3 = Vec::new();
                            let mut each_4 = Each::of(
                                world,
                                &world.call(&current, "items", Args::default()).await?,
                            )
                            .await?;
                            while let Some(thing_5) = each_4.next(world).await? {
                                let [part_6, part_7] = unpack(world, &thing_5).await?;
                                let key = part_6;
                                let child = part_7;
                                all_3.push(Val::tuple([child.clone(), {
                                    let mut shown_8 = String::new();
                                    shown_8 += &shown(world, &current_path, ' ', "").await?;
                                    shown_8.push_str(".");
                                    shown_8 += &shown(world, &key, ' ', "").await?;
                                    Val::from(shown_8)
                                }]));
                            }
                            all_3
                        })]),
                    )
                    .await?;
            } else if world
                .is_instance(&current, &world.name("builtins:list")?)
                .await?
            {
                world
                    .call(
                        &pending,
                        "extend",
                        Args::new([list({
                            let mut all_9 = Vec::new();
                            let mut each_10 = Each::of(
                                world,
                                &call(world, "builtins:enumerate", Args::new([current.clone()]))
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_11) = each_10.next(world).await? {
                                let [part_12, part_13] = unpack(world, &thing_11).await?;
                                let key = part_12;
                                let child = part_13;
                                all_9.push(Val::tuple([child.clone(), {
                                    let mut shown_14 = String::new();
                                    shown_14 += &shown(world, &current_path, ' ', "").await?;
                                    shown_14.push_str("[");
                                    shown_14 += &shown(world, &key, ' ', "").await?;
                                    shown_14.push_str("]");
                                    Val::from(shown_14)
                                }]));
                            }
                            all_9
                        })]),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `session_rules.imports:_import_load_json`
fn import_load_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let path = locals.take("path");
        let parsed = call(world, "json:loads", Args::new([value.clone()])).await?;
        let non_finite = call(
            world,
            "session_rules.imports:_import_non_finite_path",
            Args::new([parsed.clone(), path.clone()]),
        )
        .await?;
        if !non_finite.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("non-finite number at ");
                        shown_1 += &shown(world, &non_finite, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(parsed.clone())
    })
}

/// `session_rules.imports:_import_json_object_or_none`
fn import_json_object_or_none(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let field = locals.take("field");
        if value.is_none() {
            return Ok(Val::None);
        }
        let path = {
            let mut shown_1 = String::new();
            shown_1.push_str("session.");
            shown_1 += &shown(world, &field, ' ', "").await?;
            Val::from(shown_1)
        };
        let mut exc = Val::None;
        if world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?
        {
            let mut parsed = Val::None;
            let mut done_2 = block(async {
                parsed = call(
                    world,
                    "session_rules.imports:_import_load_json",
                    Args::new([value.clone(), path.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(
                    world,
                    &error_3,
                    &world.look_up("json:JSONDecodeError").await?,
                )
                .await?
                {
                    exc = Val::from(error_3.clone());
                    done_2 = block(async {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "builtins:ValueError",
                                Args::new([{
                                    let mut shown_4 = String::new();
                                    shown_4 += &shown(world, &field, ' ', "").await?;
                                    shown_4.push_str(" must be valid JSON");
                                    Val::from(shown_4)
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
            match done_2? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if !(world
                .is_instance(&parsed, &world.name("builtins:dict")?)
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5 += &shown(world, &field, ' ', "").await?;
                            shown_5.push_str(" must be a JSON object");
                            Val::from(shown_5)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            return Ok(value.clone());
        }
        if !(world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6 += &shown(world, &field, ' ', "").await?;
                        shown_6.push_str(" must be a JSON object");
                        Val::from(shown_6)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !call(
            world,
            "session_rules.imports:_import_non_finite_path",
            Args::new([value.clone(), path.clone()]),
        )
        .await?
        .is_none()
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7.push_str("non-finite number at ");
                        shown_7 += &shown(world, &path, ' ', "").await?;
                        Val::from(shown_7)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mut done_8 = block(async {
            return Ok(Flow::Return(
                call(world, "json:dumps", Args::new([value.clone()])).await?,
            ));
        })
        .await;
        if let Err(error_9) = &done_8 {
            let error_9 = error_9.clone();
            if takes(
                world,
                &error_9,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                exc = Val::from(error_9.clone());
                done_8 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_10 = String::new();
                                shown_10 += &shown(world, &field, ' ', "").await?;
                                shown_10.push_str(" must be JSON serializable");
                                Val::from(shown_10)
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
        match done_8? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `session_rules.imports:_normalize_import_message`
fn normalize_import_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let message_index = locals.take("message_index");
        let clean_message = call(world, "builtins:dict", Args::new([message.clone()])).await?;
        let role = world
            .call(&clean_message, "get", Args::new([text("role")]))
            .await?;
        if !(world
            .is_instance(&role, &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&role).await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("messages[");
                        shown_1 += &shown(world, &message_index, ' ', "").await?;
                        shown_1.push_str("].role must be a non-empty string");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mut field = Val::None;
        let mut each_2 = Each::of(
            world,
            &world
                .look_up("session_rules.imports:IMPORT_MESSAGE_TEXT_FIELDS")
                .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            field = thing_3;
            put_item(
                world,
                &clean_message,
                &field,
                call(
                    world,
                    "session_rules.imports:_import_text_or_none",
                    Args::new([
                        world
                            .call(&clean_message, "get", Args::new([field.clone()]))
                            .await?,
                        field.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
        }
        let token_count = call(
            world,
            "session_rules.imports:_import_int_or_none",
            Args::new([
                world
                    .call(&clean_message, "get", Args::new([text("token_count")]))
                    .await?,
                text("token_count"),
            ]),
        )
        .await?;
        if !token_count.is_none()
            && !('compare: {
                let side_6 = world
                    .look_up("session_rules.imports:IMPORT_INT_MIN")
                    .await?;
                let side_4 = token_count.clone();
                if !(ordered(world, &side_6, &side_4, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_5 = world
                    .look_up("session_rules.imports:IMPORT_INT_MAX")
                    .await?;
                if !(ordered(world, &side_4, &side_5, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            })
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("token_count is outside SQLite's integer range")]),
                )
                .await?,
            )
            .await);
        }
        put_item(
            world,
            &clean_message,
            &text("token_count"),
            token_count.clone(),
        )
        .await?;
        let message_path = {
            let mut shown_7 = String::new();
            shown_7.push_str("session.messages[");
            shown_7 += &shown(world, &message_index, ' ', "").await?;
            shown_7.push_str("]");
            Val::from(shown_7)
        };
        let timestamp = world
            .call(&clean_message, "get", Args::new([text("timestamp")]))
            .await?;
        if !timestamp.is_none()
            && (call(
                world,
                "session_rules.imports:stored_instant",
                Args::new([timestamp.clone()]).with("field", text("messages[].timestamp")),
            )
            .await?
            .is_none())
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_8 = String::new();
                        shown_8 += &shown(world, &message_path, ' ', "").await?;
                        shown_8.push_str(".timestamp must be a supported Unix timestamp");
                        Val::from(shown_8)
                    }]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "session_rules.imports:_validate_import_message_content",
            Args::new([
                world
                    .call(&clean_message, "get", Args::new([text("content")]))
                    .await?,
                message_path.clone(),
            ]),
        )
        .await?;
        let mut non_finite = Val::None;
        let mut each_9 = Each::of(
            world,
            &world
                .look_up("session_rules.imports:IMPORT_MESSAGE_JSON_FIELDS")
                .await?,
        )
        .await?;
        while let Some(thing_10) = each_9.next(world).await? {
            field = thing_10;
            let json_value = world
                .call(&clean_message, "get", Args::new([field.clone()]))
                .await?;
            if world
                .is_instance(&json_value, &world.name("builtins:str")?)
                .await?
            {
                let mut done_11 = block(async {
                    call(
                        world,
                        "session_rules.imports:_import_load_json",
                        Args::new([json_value.clone(), {
                            let mut shown_12 = String::new();
                            shown_12 += &shown(world, &message_path, ' ', "").await?;
                            shown_12.push_str(".");
                            shown_12 += &shown(world, &field, ' ', "").await?;
                            Val::from(shown_12)
                        }]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_13) = &done_11 {
                    let error_13 = error_13.clone();
                    if takes(
                        world,
                        &error_13,
                        &world.look_up("json:JSONDecodeError").await?,
                    )
                    .await?
                    {
                        done_11 = block(async { Ok(Flow::Next) }).await;
                    } else if takes(world, &error_13, &world.name("builtins:ValueError")?).await? {
                        done_11 = block(async {
                            return Err(error_13.clone());
                        })
                        .await;
                    }
                }
                match done_11? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            } else if !json_value.is_none() {
                non_finite = call(
                    world,
                    "session_rules.imports:_import_non_finite_path",
                    Args::new([json_value.clone(), {
                        let mut shown_14 = String::new();
                        shown_14 += &shown(world, &message_path, ' ', "").await?;
                        shown_14.push_str(".");
                        shown_14 += &shown(world, &field, ' ', "").await?;
                        Val::from(shown_14)
                    }]),
                )
                .await?;
                if !non_finite.is_none() {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_15 = String::new();
                                shown_15.push_str("non-finite number at ");
                                shown_15 += &shown(world, &non_finite, ' ', "").await?;
                                Val::from(shown_15)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
            }
        }
        Ok(clean_message.clone())
    })
}

/// `session_rules.imports:_validate_import_message_content`
fn validate_import_message_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        let message_path = locals.take("message_path");
        if world
            .is_instance(&content, &world.name("builtins:int")?)
            .await?
            && !(world
                .is_instance(&content, &world.name("builtins:bool")?)
                .await?)
            && !('compare: {
                let side_4 = world
                    .look_up("session_rules.imports:IMPORT_INT_MIN")
                    .await?;
                let side_2 = content.clone();
                if !(ordered(world, &side_4, &side_2, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_3 = world
                    .look_up("session_rules.imports:IMPORT_INT_MAX")
                    .await?;
                if !(ordered(world, &side_2, &side_3, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            })
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &message_path, ' ', "").await?;
                        shown_1.push_str(".content is outside SQLite's integer range");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_instance(&content, &world.name("builtins:float")?)
            .await?
            && !(world
                .is_true(&call(world, "math:isfinite", Args::new([content.clone()])).await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("non-finite number at ");
                        shown_5 += &shown(world, &message_path, ' ', "").await?;
                        shown_5.push_str(".content");
                        Val::from(shown_5)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_instance(
                &content,
                &Val::tuple([
                    world.name("builtins:bytes")?,
                    world.name("builtins:bytearray")?,
                ]),
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6 += &shown(world, &message_path, ' ', "").await?;
                        shown_6.push_str(
                            ".content must be a string, list, object, finite number, or null",
                        );
                        Val::from(shown_6)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `session_rules.imports:_normalize_import_session`
fn normalize_import_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let session_id = locals.take("session_id");
        let messages = locals.take("messages");
        let clean_session = call(world, "builtins:dict", Args::new([raw.clone()])).await?;
        put_item(world, &clean_session, &text("id"), session_id.clone()).await?;
        put_item(
            world,
            &clean_session,
            &text("model_config"),
            call(
                world,
                "session_rules.imports:_import_json_object_or_none",
                Args::new([
                    world
                        .call(&clean_session, "get", Args::new([text("model_config")]))
                        .await?,
                    text("model_config"),
                ]),
            )
            .await?,
        )
        .await?;
        let mut field = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple({
                let mut all_3 = Vec::new();
                all_3.push(text("parent_session_id"));
                all_3.extend(
                    world
                        .items(
                            &world
                                .look_up("session_rules.imports:IMPORT_SESSION_TEXT_FIELDS")
                                .await?,
                        )
                        .await?,
                );
                all_3
            }),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            field = thing_2;
            put_item(
                world,
                &clean_session,
                &field,
                call(
                    world,
                    "session_rules.imports:_import_text_or_none",
                    Args::new([
                        world
                            .call(&clean_session, "get", Args::new([field.clone()]))
                            .await?,
                        field.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
        }
        let started_at = world
            .call(&clean_session, "get", Args::new([text("started_at")]))
            .await?;
        if !started_at.is_none()
            && (call(
                world,
                "session_rules.imports:stored_instant",
                Args::new([started_at.clone()]).with("field", text("started_at")),
            )
            .await?
            .is_none())
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "session.started_at must be a supported Unix timestamp",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let mut value = Val::None;
        let mut each_4 = Each::of(
            world,
            &world
                .look_up("session_rules.imports:IMPORT_FLOAT_FIELDS")
                .await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            field = thing_5;
            value = world
                .call(&clean_session, "get", Args::new([field.clone()]))
                .await?;
            if world
                .is_instance(&value, &world.name("builtins:float")?)
                .await?
                && !(world
                    .is_true(&call(world, "math:isfinite", Args::new([value.clone()])).await?)
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6.push_str("non-finite number at session.");
                            shown_6 += &shown(world, &field, ' ', "").await?;
                            Val::from(shown_6)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let mut each_7 = Each::of(
            world,
            &world
                .look_up("session_rules.imports:IMPORT_INT_FIELDS")
                .await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            field = thing_8;
            value = world
                .call(&clean_session, "get", Args::new([field.clone()]))
                .await?;
            if world
                .is_instance(&value, &world.name("builtins:int")?)
                .await?
                && !(world
                    .is_instance(&value, &world.name("builtins:bool")?)
                    .await?)
                && !('compare: {
                    let side_12 = world
                        .look_up("session_rules.imports:IMPORT_INT_MIN")
                        .await?;
                    let side_10 = value.clone();
                    if !(ordered(world, &side_12, &side_10, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    let side_11 = world
                        .look_up("session_rules.imports:IMPORT_INT_MAX")
                        .await?;
                    if !(ordered(world, &side_10, &side_11, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    true
                })
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_9 = String::new();
                            shown_9 += &shown(world, &field, ' ', "").await?;
                            shown_9.push_str(" is outside SQLite's integer range");
                            Val::from(shown_9)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let clean_messages = list(vec![]);
        let mut each_13 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([messages.clone()])).await?,
        )
        .await?;
        while let Some(thing_14) = each_13.next(world).await? {
            let [part_15, part_16] = unpack(world, &thing_14).await?;
            let message_index = part_15;
            let message = part_16;
            world
                .call(
                    &clean_messages,
                    "append",
                    Args::new([call(
                        world,
                        "session_rules.imports:_normalize_import_message",
                        Args::new([message.clone(), message_index.clone()]),
                    )
                    .await?]),
                )
                .await?;
        }
        Ok({
            let new_17 = NewDict::default();
            new_17.put(text("session"), clean_session.clone());
            new_17.put(text("messages"), clean_messages.clone());
            new_17.done()
        })
    })
}

/// `session_rules.imports:validate_import_payload`
fn validate_import_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sessions = locals.take("sessions");
        let normalized = list(vec![]);
        let errors = list(vec![]);
        let seen_ids = call(world, "builtins:set", Args::default()).await?;
        let totals = {
            let new_1 = NewDict::default();
            new_1.put(text("messages"), Val::Int(0));
            new_1.put(text("bytes"), Val::Int(0));
            new_1.done()
        };
        let mut item_ = Val::None;
        let mut exc = Val::None;
        let mut each_2 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([sessions.clone()])).await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let index = part_4;
            let raw = part_5;
            let session_id = if world
                .is_instance(&raw, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_6 =
                                    world.call(&raw, "get", Args::new([text("id")])).await?;
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    text("")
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
            let mut done_7 = block(async {
                item_ = call(
                    world,
                    "session_rules.imports:_validate_import_session",
                    Args::new([
                        raw.clone(),
                        session_id.clone(),
                        seen_ids.clone(),
                        totals.clone(),
                    ]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_7 {
                let error_8 = error_8.clone();
                if takes(world, &error_8, &world.name("builtins:ValueError")?).await? {
                    exc = Val::from(error_8.clone());
                    done_7 = block(async {
                        item_ = {
                            let new_9 = NewDict::default();
                            new_9.put(text("index"), index.clone());
                            new_9.put(
                                text("error"),
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            );
                            new_9.done()
                        };
                        if world.is_true(&session_id).await? {
                            put_item(world, &item_, &text("session_id"), session_id.clone())
                                .await?;
                        }
                        world
                            .call(&errors, "append", Args::new([item_.clone()]))
                            .await?;
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_7? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            world
                .call(&seen_ids, "add", Args::new([session_id.clone()]))
                .await?;
            world
                .call(
                    &normalized,
                    "append",
                    Args::new([{
                        let new_10 = NewDict::default();
                        new_10.put(text("index"), index.clone());
                        new_10.all(&item_, world).await?;
                        new_10.done()
                    }]),
                )
                .await?;
        }
        Ok(Val::tuple([normalized.clone(), errors.clone()]))
    })
}

/// `session_rules.imports:_validate_import_session`
fn validate_import_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let session_id = locals.take("session_id");
        let seen_ids = locals.take("seen_ids");
        let totals = locals.take("totals");
        if !(world
            .is_instance(&raw, &world.name("builtins:dict")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("session must be an object")]),
                )
                .await?,
            )
            .await);
        }
        if !world.is_true(&session_id).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("session id is required")]),
                )
                .await?,
            )
            .await);
        }
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &session_id).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let char = thing_4;
                if ((ordered(
                    world,
                    &call(world, "builtins:ord", Args::new([char.clone()])).await?,
                    &Val::Int(32),
                    std::cmp::Ordering::is_lt,
                )
                .await?)
                    || ('compare: {
                        let side_7 = Val::Int(127);
                        let side_5 = call(world, "builtins:ord", Args::new([char.clone()])).await?;
                        if !(ordered(world, &side_7, &side_5, std::cmp::Ordering::is_le).await?) {
                            break 'compare false;
                        }
                        let side_6 = Val::Int(159);
                        if !(ordered(world, &side_5, &side_6, std::cmp::Ordering::is_le).await?) {
                            break 'compare false;
                        }
                        true
                    }))
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("session id contains control characters")]),
                )
                .await?,
            )
            .await);
        }
        if contains(world, &seen_ids, &session_id).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("duplicate session id")]),
                )
                .await?,
            )
            .await);
        }
        let messages = {
            let first_8 = world
                .call(&raw, "get", Args::new([text("messages")]))
                .await?;
            if world.is_true(&first_8).await? {
                first_8
            } else {
                list(vec![])
            }
        };
        if !(world
            .is_instance(&messages, &world.name("builtins:list")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("messages must be a list")]),
                )
                .await?,
            )
            .await);
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([messages.clone()])).await?,
            &world
                .look_up("session_rules.imports:IMPORT_MAX_MESSAGES_PER_SESSION")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("messages exceeds the per-session import limit")]),
                )
                .await?,
            )
            .await);
        }
        if {
            let mut found_9 = false;
            let mut each_11 = Each::of(world, &messages).await?;
            'search_10: while let Some(thing_12) = each_11.next(world).await? {
                let msg = thing_12;
                if (!(world
                    .is_instance(&msg, &world.name("builtins:dict")?)
                    .await?))
                {
                    found_9 = true;
                    break 'search_10;
                }
            }
            found_9
        } {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("messages must contain only objects")]),
                )
                .await?,
            )
            .await);
        }
        let mut session_bytes = Val::None;
        let mut done_13 = block(async {
            let measured = {
                let new_14 = NewDict::default();
                let mut each_15 =
                    Each::of(world, &world.call(&raw, "items", Args::default()).await?).await?;
                while let Some(thing_16) = each_15.next(world).await? {
                    let [part_17, part_18] = unpack(world, &thing_16).await?;
                    let k = part_17;
                    let v = part_18;
                    if !(!equal(world, &k, &text("timings")).await?) {
                        continue;
                    }
                    new_14.put(k.clone(), v.clone());
                }
                new_14.done()
            };
            session_bytes = call(
                world,
                "builtins:len",
                Args::new([world
                    .call(
                        &call(
                            world,
                            "json:dumps",
                            Args::new([measured.clone()])
                                .with("ensure_ascii", Val::Bool(false))
                                .with("separators", Val::tuple([text(","), text(":")])),
                        )
                        .await?,
                        "encode",
                        Args::new([text("utf-8")]),
                    )
                    .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_19) = &done_13 {
            let error_19 = error_19.clone();
            if takes(
                world,
                &error_19,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_13 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([text("session must be JSON serializable")]),
                        )
                        .await?,
                        &Val::None,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_13? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if ordered(
            world,
            &session_bytes,
            &world
                .look_up("session_rules.imports:IMPORT_MAX_SESSION_BYTES")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("session exceeds the import size limit")]),
                )
                .await?,
            )
            .await);
        }
        let own_20 = totals.clone();
        let index_21 = text("bytes");
        let new = change(
            world,
            Op::Add,
            &item(world, &own_20, &index_21).await?,
            &session_bytes,
        )
        .await?;
        put_item(world, &own_20, &index_21, new).await?;
        if ordered(
            world,
            &item(world, &totals, &text("bytes")).await?,
            &world
                .look_up("session_rules.imports:IMPORT_MAX_TOTAL_BYTES")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("import exceeds the total size limit")]),
                )
                .await?,
            )
            .await);
        }
        let item_ = call(
            world,
            "session_rules.imports:_normalize_import_session",
            Args::new([raw.clone(), session_id.clone(), messages.clone()]),
        )
        .await?;
        let own_22 = totals.clone();
        let index_23 = text("messages");
        let new = change(
            world,
            Op::Add,
            &item(world, &own_22, &index_23).await?,
            &call(
                world,
                "builtins:len",
                Args::new([item(world, &item_, &text("messages")).await?]),
            )
            .await?,
        )
        .await?;
        put_item(world, &own_22, &index_23, new).await?;
        if ordered(
            world,
            &item(world, &totals, &text("messages")).await?,
            &world
                .look_up("session_rules.imports:IMPORT_MAX_TOTAL_MESSAGES")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("messages exceeds the total import limit")]),
                )
                .await?,
            )
            .await);
        }
        Ok(item_.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "session_rules.imports:_import_text_or_none",
        import_text_or_none
    ),
    code!(
        "session_rules.imports:_import_int_or_none",
        import_int_or_none
    ),
    code!(
        "session_rules.imports:_import_non_finite_path",
        import_non_finite_path
    ),
    code!("session_rules.imports:_import_load_json", import_load_json),
    code!(
        "session_rules.imports:_import_json_object_or_none",
        import_json_object_or_none
    ),
    code!(
        "session_rules.imports:_normalize_import_message",
        normalize_import_message
    ),
    code!(
        "session_rules.imports:_validate_import_message_content",
        validate_import_message_content
    ),
    code!(
        "session_rules.imports:_normalize_import_session",
        normalize_import_session
    ),
    code!(
        "session_rules.imports:validate_import_payload",
        validate_import_payload
    ),
    code!(
        "session_rules.imports:_validate_import_session",
        validate_import_session
    ),
];
