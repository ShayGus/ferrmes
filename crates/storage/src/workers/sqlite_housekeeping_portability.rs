//! `persistence.sqlite.housekeeping._portability` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.housekeeping._portability:_export_row`
fn export_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        call(
            world,
            "persistence.sqlite.housekeeping._portability:SessionExportRow",
            Args::default()
                .all_named(
                    &{
                        let new_1 = NewDict::default();
                        let mut each_2 = Each::of(
                            world,
                            &world
                                .look_up(
                                    "persistence.sqlite.housekeeping._portability:_EXPORT_COLUMNS",
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let column = thing_3;
                            new_1.put(column.clone(), item(world, &session, &column).await?);
                        }
                        new_1.done()
                    },
                    world,
                )
                .await?
                .with(
                    "last_active",
                    world
                        .call(&session, "get", Args::new([text("last_active")]))
                        .await?,
                )
                .with(
                    "reset_from",
                    world
                        .call(&session, "get", Args::new([text("_reset_from")]))
                        .await?,
                )
                .with(
                    "branched_from",
                    world
                        .call(&session, "get", Args::new([text("_branched_from")]))
                        .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.housekeeping._portability:_find_foreign_import_on_conn`
fn find_foreign_import_on_conn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let origin = locals.take("origin");
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, origin_json FROM sessions WHERE source = ? AND origin_json IS NOT NULL"), Val::tuple([item(world, &origin, &text("tool")).await?])])).await?, "fetchall", Args::default()).await?;
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            let imported = world
                .call(
                    &{
                        let first_3 = call(
                            world,
                            "persistence.sqlite.housekeeping._portability:safe_json_loads",
                            Args::new([item(world, &row, &text("origin_json")).await?])
                                .with("default", NewDict::default().done()),
                        )
                        .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([text("imported_from"), NewDict::default().done()]),
                )
                .await?;
            if !equal(
                world,
                &world
                    .call(&imported, "get", Args::new([text("tool")]))
                    .await?,
                &item(world, &origin, &text("tool")).await?,
            )
            .await?
            {
                continue;
            }
            let foreign_id = world
                .call(&origin, "get", Args::new([text("foreign_session_id")]))
                .await?;
            if (world.is_true(&foreign_id).await?
                && (equal(
                    world,
                    &foreign_id,
                    &world
                        .call(&imported, "get", Args::new([text("foreign_session_id")]))
                        .await?,
                )
                .await?))
                || (!world.is_true(&foreign_id).await?
                    && (equal(
                        world,
                        &world
                            .call(&imported, "get", Args::new([text("path")]))
                            .await?,
                        &item(world, &origin, &text("path")).await?,
                    )
                    .await?))
            {
                return item(world, &row, &text("id")).await;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping._portability:_import_text_or_none`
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

/// `persistence.sqlite.housekeeping._portability:_import_int_or_none`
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping._portability:_import_non_finite_path`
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

/// `persistence.sqlite.housekeeping._portability:_import_load_json`
fn import_load_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let path = locals.take("path");
        let parsed = call(world, "json:loads", Args::new([value.clone()])).await?;
        let non_finite = call(
            world,
            "persistence.sqlite.housekeeping._portability:_import_non_finite_path",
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

/// `persistence.sqlite.housekeeping._portability:_import_json_object_or_none`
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
                    "persistence.sqlite.housekeeping._portability:_import_load_json",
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
            done_2?;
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
            "persistence.sqlite.housekeeping._portability:_import_non_finite_path",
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping._portability:_coerce_or`
fn coerce_or(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let cast = locals.take("cast");
        let default = locals.take("default");
        let mut done_1 = block(async {
            return Ok(Flow::Return(if value.is_none() {
                default.clone()
            } else {
                world
                    .call(&cast, "__call__", Args::new([value.clone()]))
                    .await?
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
                done_1 = block(async {
                    return Ok(Flow::Return(default.clone()));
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

/// `persistence.sqlite.housekeeping._portability:_import_int_or_bounded`
fn import_int_or_bounded(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let default = locals.take("default");
        let number = call(
            world,
            "persistence.sqlite.housekeeping._portability:_coerce_or",
            Args::new([value.clone(), world.name("builtins:int")?, default.clone()]),
        )
        .await?;
        if number.is_none() {
            return Ok(default.clone());
        }
        if world
            .is_instance(&number, &world.name("builtins:bool")?)
            .await?
            || !('compare: {
                let side_3 = world
                    .look_up("persistence.sqlite.housekeeping._portability:_SQLITE_INT_MIN")
                    .await?;
                let side_1 = number.clone();
                if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_2 = world
                    .look_up("persistence.sqlite.housekeeping._portability:_SQLITE_INT_MAX")
                    .await?;
                if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            })
        {
            return Ok(default.clone());
        }
        Ok(number.clone())
    })
}

/// `persistence.sqlite.housekeeping._portability:_normalize_import_message`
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
                .look_up("persistence.sqlite.housekeeping._portability:_IMPORT_MESSAGE_TEXT_FIELDS")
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
                    "persistence.sqlite.housekeeping._portability:_import_text_or_none",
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
            "persistence.sqlite.housekeeping._portability:_import_int_or_none",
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
                    .look_up("persistence.sqlite.housekeeping._portability:_SQLITE_INT_MIN")
                    .await?;
                let side_4 = token_count.clone();
                if !(ordered(world, &side_6, &side_4, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_5 = world
                    .look_up("persistence.sqlite.housekeeping._portability:_SQLITE_INT_MAX")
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
                "persistence.sqlite.housekeeping._portability:coerce_epoch",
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
            "persistence.sqlite.housekeeping._portability:_validate_import_message_content",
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
                .look_up("persistence.sqlite.housekeeping._portability:_IMPORT_MESSAGE_JSON_FIELDS")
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
                        "persistence.sqlite.housekeeping._portability:_import_load_json",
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
                done_11?;
            } else if !json_value.is_none() {
                non_finite = call(
                    world,
                    "persistence.sqlite.housekeeping._portability:_import_non_finite_path",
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

/// `persistence.sqlite.housekeeping._portability:_validate_import_message_content`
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
                    .look_up("persistence.sqlite.housekeeping._portability:_SQLITE_INT_MIN")
                    .await?;
                let side_2 = content.clone();
                if !(ordered(world, &side_4, &side_2, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_3 = world
                    .look_up("persistence.sqlite.housekeeping._portability:_SQLITE_INT_MAX")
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

/// `persistence.sqlite.housekeeping._portability:_import_float_or_finite`
fn import_float_or_finite(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if value.is_none() {
            return Ok(Val::None);
        }
        let mut number = Val::None;
        let mut done_1 = block(async {
            number = call(world, "builtins:float", Args::new([value.clone()])).await?;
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(
            if world
                .is_true(&call(world, "math:isfinite", Args::new([number.clone()])).await?)
                .await?
            {
                number.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.housekeeping._portability:_normalize_import_session`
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
                "persistence.sqlite.housekeeping._portability:_import_json_object_or_none",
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
        let mut each_1 = Each::of(world, &Val::tuple({ let mut all_3 = Vec::new();
all_3.push(text("parent_session_id"));
all_3.extend(world.items(&world.look_up("persistence.sqlite.housekeeping._portability:_IMPORT_SESSION_TEXT_FIELDS").await?).await?);
all_3 })).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            field = thing_2;
            put_item(
                world,
                &clean_session,
                &field,
                call(
                    world,
                    "persistence.sqlite.housekeeping._portability:_import_text_or_none",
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
                "persistence.sqlite.housekeeping._portability:coerce_epoch",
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
                .look_up("persistence.sqlite.housekeeping._portability:_IMPORT_FLOAT_COLS")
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
                .look_up("persistence.sqlite.housekeeping._portability:_IMPORT_INT_COLS")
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
                        .look_up("persistence.sqlite.housekeeping._portability:_SQLITE_INT_MIN")
                        .await?;
                    let side_10 = value.clone();
                    if !(ordered(world, &side_12, &side_10, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    let side_11 = world
                        .look_up("persistence.sqlite.housekeeping._portability:_SQLITE_INT_MAX")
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
                        "persistence.sqlite.housekeeping._portability:_normalize_import_message",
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

/// `persistence.sqlite.housekeeping._portability:_validate_import_payload`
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
                    "persistence.sqlite.housekeeping._portability:_validate_import_session",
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
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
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

/// `persistence.sqlite.housekeeping._portability:_validate_import_session`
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
                if (ordered(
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
                    })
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
                .look_up(
                    "persistence.sqlite.housekeeping._portability:IMPORT_MAX_MESSAGES_PER_SESSION",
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
                if !(world
                    .is_instance(&msg, &world.name("builtins:dict")?)
                    .await?)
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
        done_13?;
        if ordered(
            world,
            &session_bytes,
            &world
                .look_up("persistence.sqlite.housekeeping._portability:IMPORT_MAX_SESSION_BYTES")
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
                .look_up("persistence.sqlite.housekeeping._portability:IMPORT_MAX_TOTAL_BYTES")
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
            "persistence.sqlite.housekeeping._portability:_normalize_import_session",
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
                .look_up("persistence.sqlite.housekeeping._portability:IMPORT_MAX_TOTAL_MESSAGES")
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

/// `persistence.sqlite.housekeeping._portability:_import_project_id`
fn import_project_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let profile_dir = locals.take("profile_dir");
        if equal(world, &value, &text("")).await? {
            return Ok(text(""));
        }
        Ok(
            if world.is_true(&value).await?
                && world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite.housekeeping._portability:is_active_project_id",
                            Args::new([profile_dir.clone(), value.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                value.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.housekeeping._portability:_import_memberships`
fn import_memberships(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sessions = locals.take("sessions");
        let profile_dir = locals.take("profile_dir");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &sessions).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let raw = thing_3;
                if !(world
                    .is_instance(&raw, &world.name("builtins:dict")?)
                    .await?)
                {
                    continue;
                }
                new_1.put(
                    world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_4 =
                                        world.call(&raw, "get", Args::new([text("id")])).await?;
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
                        .await?,
                    call(
                        world,
                        "persistence.sqlite.housekeeping._portability:_import_project_id",
                        Args::new([
                            world
                                .call(&raw, "get", Args::new([text("project_id")]))
                                .await?,
                            profile_dir.clone(),
                        ]),
                    )
                    .await?,
                );
            }
            new_1.done()
        })
    })
}

/// `persistence.sqlite.housekeeping._portability:_import_session_row`
fn import_session_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let raw = locals.take("raw");
        let messages = locals.take("messages");
        let session_id = locals.take("session_id");
        let project_id = locals.take("project_id");
        let started_at = call(
            world,
            "persistence.sqlite.housekeeping._portability:coerce_epoch",
            Args::new([world
                .call(&raw, "get", Args::new([text("started_at")]))
                .await?])
            .with("session_id", session_id.clone())
            .with("field", text("started_at")),
        )
        .await?;
        let params = {
            let new_1 = NewDict::default();
            new_1.put(text("id"), session_id.clone());
            new_1.put(
                text("source"),
                call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_2 = world.call(&raw, "get", Args::new([text("source")])).await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("import")
                        }
                    }]),
                )
                .await?,
            );
            new_1.put(
                text("system_prompt_hash"),
                world
                    .call(
                        &holder,
                        "_store_system_prompt",
                        Args::new([
                            conn.clone(),
                            world
                                .call(&raw, "get", Args::new([text("system_prompt")]))
                                .await?,
                        ]),
                    )
                    .await?,
            );
            new_1.put(
                text("started_at"),
                if started_at.is_none() {
                    call(world, "time:time", Args::default()).await?
                } else {
                    started_at.clone()
                },
            );
            new_1.put(text("project_id"), project_id.clone());
            new_1.all(&{ let new_3 = NewDict::default();
let mut each_4 = Each::of(world, &world.look_up("persistence.sqlite.housekeeping._portability:_IMPORT_FLAG_COLS").await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
let col = thing_5;
new_3.put(col.clone(), if world.is_true(&call(world, "persistence.sqlite.housekeeping._portability:_coerce_or", Args::new([world.call(&raw, "get", Args::new([col.clone()])).await?, world.name("builtins:int")?, Val::Int(0)])).await?).await? { Val::Int(1) } else { Val::Int(0) });
}
new_3.done() }, world).await?;
            new_1.all(&{ let new_6 = NewDict::default();
let mut each_7 = Each::of(world, &world.look_up("persistence.sqlite.housekeeping._portability:_IMPORT_PASSTHROUGH_COLS").await?).await?;
while let Some(thing_8) = each_7.next(world).await? {
let col = thing_8;
new_6.put(col.clone(), world.call(&raw, "get", Args::new([col.clone()])).await?);
}
new_6.done() }, world).await?;
            new_1.all(&{ let new_9 = NewDict::default();
let mut each_10 = Each::of(world, &world.look_up("persistence.sqlite.housekeeping._portability:_IMPORT_FLOAT_COLS").await?).await?;
while let Some(thing_11) = each_10.next(world).await? {
let col = thing_11;
new_9.put(col.clone(), call(world, "persistence.sqlite.housekeeping._portability:_import_float_or_finite", Args::new([world.call(&raw, "get", Args::new([col.clone()])).await?, col.clone()])).await?);
}
new_9.done() }, world).await?;
            new_1.all(&{ let new_12 = NewDict::default();
let mut each_13 = Each::of(world, &world.look_up("persistence.sqlite.housekeeping._portability:_IMPORT_INT_COLS").await?).await?;
while let Some(thing_14) = each_13.next(world).await? {
let col = thing_14;
new_12.put(col.clone(), call(world, "persistence.sqlite.housekeeping._portability:_import_int_or_bounded", Args::new([world.call(&raw, "get", Args::new([col.clone()])).await?, col.clone(), Val::Int(0)])).await?);
}
new_12.done() }, world).await?;
            new_1.done()
        };
        put_item(
            world,
            &params,
            &text("auto_archived"),
            call(
                world,
                "builtins:int",
                Args::new([{
                    let first_15 = call(
                        world,
                        "builtins:bool",
                        Args::new([item(world, &params, &text("auto_archived")).await?]),
                    )
                    .await?;
                    if world.is_true(&first_15).await? {
                        call(
                            world,
                            "builtins:bool",
                            Args::new([item(world, &params, &text("archived")).await?]),
                        )
                        .await?
                    } else {
                        first_15
                    }
                }]),
            )
            .await?,
        )
        .await?;
        world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.housekeeping._portability:_IMPORT_SESSION_INSERT_SQL").await?, params.clone()])).await?;
        let json_value = world.closure(
            "persistence.sqlite.housekeeping._portability:_import_session_row.<locals>._json_value",
            &[],
            import_session_row_json_value,
            vec![Param {
                name: "value",
                kind: "",
                default: None,
            }],
            &[],
        );
        let sanitized_messages = list({
            let mut all_16 = Vec::new();
            let mut each_17 = Each::of(world, &messages).await?;
            while let Some(thing_18) = each_17.next(world).await? {
                let msg_2 = thing_18;
                all_16.push({ let new_19 = NewDict::default();
new_19.all(&msg_2, world).await?;
new_19.all(&{ let new_20 = NewDict::default();
let mut each_21 = Each::of(world, &world.look_up("persistence.sqlite.housekeeping._portability:_IMPORT_MESSAGE_JSON_FIELDS").await?).await?;
while let Some(thing_22) = each_21.next(world).await? {
let key = thing_22;
new_20.put(key.clone(), world.call(&json_value, "__call__", Args::new([world.call(&msg_2, "get", Args::new([key.clone()])).await?])).await?);
}
new_20.done() }, world).await?;
new_19.done() });
            }
            all_16
        });
        let live = list(vec![]);
        let archived = list(vec![]);
        let mut each_23 = Each::of(world, &sanitized_messages).await?;
        while let Some(thing_24) = each_23.next(world).await? {
            let msg = thing_24;
            world
                .call(
                    &if world
                        .is_true(
                            &call(
                                world,
                                "persistence.sqlite.housekeeping._portability:_coerce_or",
                                Args::new([
                                    world.call(&msg, "get", Args::new([text("active")])).await?,
                                    world.name("builtins:int")?,
                                    Val::Int(1),
                                ]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        live.clone()
                    } else {
                        archived.clone()
                    },
                    "append",
                    Args::new([msg.clone()]),
                )
                .await?;
        }
        call(
            world,
            "persistence.sqlite.housekeeping._portability:_insert_message_rows",
            Args::new([
                holder.clone(),
                conn.clone(),
                session_id.clone(),
                sanitized_messages.clone(),
            ])
            .with("prune_checkpoints", Val::Bool(false)),
        )
        .await?;
        if world.is_true(&archived).await? {
            world.call(&conn, "executemany", Args::new([text("UPDATE messages SET active = 0, compacted = ? WHERE id = ?"), list({ let mut all_25 = Vec::new();
let mut each_26 = Each::of(world, &archived).await?;
while let Some(thing_27) = each_26.next(world).await? {
let msg_2 = thing_27;
all_25.push(Val::tuple([if world.is_true(&call(world, "persistence.sqlite.housekeeping._portability:_coerce_or", Args::new([world.call(&msg_2, "get", Args::new([text("compacted")])).await?, world.name("builtins:int")?, Val::Int(0)])).await?).await? { Val::Int(1) } else { Val::Int(0) }, item(world, &msg_2, &text("_row_id")).await?]));
}
all_25 })])).await?;
        }
        call(
            world,
            "persistence.sqlite.housekeeping._portability:_prune_shadowed_checkpoints",
            Args::new([
                holder.clone(),
                conn.clone(),
                session_id.clone(),
                live.clone(),
            ]),
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("UPDATE sessions SET message_count = ?, tool_call_count = ? WHERE id = ?"), Val::tuple([call(world, "builtins:len", Args::new([live.clone()])).await?, call(world, "builtins:sum", Args::new([list({ let mut all_28 = Vec::new();
let mut each_29 = Each::of(world, &live).await?;
while let Some(thing_30) = each_29.next(world).await? {
let msg_2 = thing_30;
all_28.push(call(world, "persistence.sqlite.housekeeping._portability:_tool_calls_count", Args::new([call(world, "persistence.sqlite.housekeeping._portability:_parse_tool_calls", Args::new([world.call(&msg_2, "get", Args::new([text("tool_calls")])).await?])).await?])).await?);
}
all_28 })])).await?, session_id.clone()])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping._portability:_import_session_row.<locals>._json_value`
fn import_session_row_json_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
            {
                call(
                    world,
                    "persistence.sqlite.housekeeping._portability:safe_json_loads",
                    Args::new([value.clone()]).with("default", value.clone()),
                )
                .await?
            } else {
                value.clone()
            },
        )
    })
}

/// `persistence.sqlite.housekeeping._portability:_attach_import_parents`
fn attach_import_parents(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.shared("conn");
        let parent_updates = locals.take("parent_updates");
        let parent_by_child =
            Shared::of(call(world, "builtins:dict", Args::new([parent_updates.clone()])).await?);
        let would_create_cycle = world.closure("persistence.sqlite.housekeeping._portability:_attach_import_parents.<locals>._would_create_cycle", &[], attach_import_parents_would_create_cycle, vec![Param { name: "session_id", kind: "", default: None }, Param { name: "parent_id", kind: "", default: None }], &[("conn", &conn), ("parent_by_child", &parent_by_child)]);
        let mut detached = Val::Int(0);
        let mut each_1 = Each::of(world, &parent_updates).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let session_id = part_3;
            let parent_id = part_4;
            let parent_exists = world
                .call(
                    &world
                        .call(
                            &conn.get(),
                            "execute",
                            Args::new([
                                text("SELECT 1 FROM sessions WHERE id = ? LIMIT 1"),
                                Val::tuple([parent_id.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            if world.is_true(&parent_exists).await?
                && !(world
                    .is_true(
                        &world
                            .call(
                                &would_create_cycle,
                                "__call__",
                                Args::new([session_id.clone(), parent_id.clone()]),
                            )
                            .await?,
                    )
                    .await?)
            {
                world
                    .call(
                        &conn.get(),
                        "execute",
                        Args::new([
                            text("UPDATE sessions SET parent_session_id = ? WHERE id = ?"),
                            Val::tuple([parent_id.clone(), session_id.clone()]),
                        ]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &parent_by_child.get(),
                        "pop",
                        Args::new([session_id.clone(), Val::None]),
                    )
                    .await?;
                detached = change(world, Op::Add, &detached, &Val::Int(1)).await?;
            }
        }
        Ok(detached.clone())
    })
}

/// `persistence.sqlite.housekeeping._portability:_attach_import_parents.<locals>._would_create_cycle`
fn attach_import_parents_would_create_cycle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        let parent_id = locals.take("parent_id");
        let conn = locals.shared("conn");
        let parent_by_child = locals.shared("parent_by_child");
        let seen = set(world, vec![session_id.clone()]).await?;
        let mut current = parent_id.clone();
        while world.is_true(&current).await? {
            if contains(world, &seen, &current).await? {
                return Ok(Val::Bool(true));
            }
            world
                .call(&seen, "add", Args::new([current.clone()]))
                .await?;
            if contains(world, &parent_by_child.get(), &current).await? {
                current = item(world, &parent_by_child.get(), &current).await?;
                continue;
            }
            let row = world
                .call(
                    &world
                        .call(
                            &conn.get(),
                            "execute",
                            Args::new([
                                text("SELECT parent_session_id FROM sessions WHERE id = ? LIMIT 1"),
                                Val::tuple([current.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            if row.is_none() {
                return Ok(Val::Bool(false));
            }
            current = item(world, &row, &text("parent_session_id")).await?;
        }
        Ok(Val::Bool(false))
    })
}

/// `persistence.sqlite.housekeeping._portability:SessionPortability._with_messages`
fn session_portability_with_messages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session = locals.take("session");
        let include_compacted = locals.take("include_compacted");
        let include_inactive = locals.take("include_inactive");
        let messages = call(
            world,
            "persistence.sqlite.housekeeping._portability:get_messages",
            Args::new([holder.clone(), item(world, &session, &text("id")).await?])
                .with("include_inactive", include_inactive.clone())
                .with("include_compacted", include_compacted.clone()),
        )
        .await?;
        call(world, "persistence.sqlite.housekeeping._portability:SessionExport", Args::default().with("session", call(world, "persistence.sqlite.housekeeping._portability:_export_row", Args::new([session.clone()])).await?).with("messages", call(world, "builtins:tuple", Args::new([call(world, "builtins:map", Args::new([world.look_up("persistence.sqlite.housekeeping._portability:_transcript_row").await?, messages.clone()])).await?])).await?)).await
    })
}

/// `persistence.sqlite.housekeeping._portability:SessionPortability._export_session`
fn session_portability_export_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let include_compacted = locals.take("include_compacted");
        let include_inactive = locals.take("include_inactive");
        let session = call(
            world,
            "persistence.sqlite.housekeeping._portability:get_session",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        Ok(if world.is_true(&session).await? {
            world
                .call(
                    &cls,
                    "_with_messages",
                    Args::new([
                        holder.clone(),
                        session.clone(),
                        include_compacted.clone(),
                        include_inactive.clone(),
                    ]),
                )
                .await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.housekeeping._portability:SessionPortability.export_session`
fn session_portability_export_session_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let include_compacted = locals.take("include_compacted");
        let include_inactive = locals.take("include_inactive");
        let scope_1 = call(
            world,
            "persistence.sqlite.housekeeping._portability:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &this,
                        "_export_session",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            session_id.clone(),
                            include_compacted.clone(),
                            include_inactive.clone(),
                        ]),
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping._portability:SessionPortability.export_session_lineage`
fn session_portability_export_session_lineage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let include_compacted = locals.take("include_compacted");
        let include_inactive = locals.take("include_inactive");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut segments = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.housekeeping._portability:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let lineage_ids = call(world, "persistence.sqlite.housekeeping._portability:get_compression_lineage", Args::new([holder.clone(), session_id.clone()])).await?;
if !world.is_true(&lineage_ids).await? {
return Ok(Flow::Return(Val::None));
}
segments = call(world, "builtins:tuple", Args::new([list({ let mut all_3 = Vec::new();
let mut each_4 = Each::of(world, &world.iterator(&list({ let mut all_6 = Vec::new();
let mut each_7 = Each::of(world, &lineage_ids).await?;
while let Some(thing_8) = each_7.next(world).await? {
let sid = thing_8;
all_6.push(world.call(&this, "_export_session", Args::new([holder.clone(), call(world, "persistence.sqlite.housekeeping._portability:SessionId", Args::new([sid.clone()])).await?, include_compacted.clone(), include_inactive.clone()])).await?);
}
all_6 })).await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
let seg = thing_5;
if !world.is_true(&seg).await? { continue; }
all_3.push(seg.clone());
}
all_3 })])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&segments).await? {
            return Ok(Val::None);
        }
        let messages = call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_9 = Vec::new();
                let mut each_10 = Each::of(world, &segments).await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let seg = thing_11;
                    let mut each_12 = Each::of(world, &world.get(&seg, "messages").await?).await?;
                    while let Some(thing_13) = each_12.next(world).await? {
                        let msg = thing_13;
                        all_9.push(msg.clone());
                    }
                }
                all_9
            })]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.housekeeping._portability:SessionLineageExport",
            Args::default()
                .with("segments", segments.clone())
                .with(
                    "lineage_session_ids",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_14 = Vec::new();
                            let mut each_15 = Each::of(world, &segments).await?;
                            while let Some(thing_16) = each_15.next(world).await? {
                                let seg = thing_16;
                                all_14.push(world.get(&seg, "session.id").await?);
                            }
                            all_14
                        })]),
                    )
                    .await?,
                )
                .with(
                    "message_count",
                    call(world, "builtins:len", Args::new([messages.clone()])).await?,
                )
                .with("messages", messages.clone()),
        )
        .await
    })
}

/// `persistence.sqlite.housekeeping._portability:SessionPortability._export_all`
fn session_portability_export_all(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let holder = locals.take("holder");
        let source = locals.take("source");
        let include_compacted = locals.take("include_compacted");
        let include_inactive = locals.take("include_inactive");
        let sessions = call(
            world,
            "persistence.sqlite.housekeeping._portability:search_sessions",
            Args::new([holder.clone()])
                .with("source", source.clone())
                .with("limit", Val::Int(100_000)),
        )
        .await?;
        if world.is_true(&include_compacted).await? {
            return call(
                world,
                "builtins:tuple",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &sessions).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let session = thing_3;
                        all_1.push(
                            world
                                .call(
                                    &cls,
                                    "_with_messages",
                                    Args::new([
                                        holder.clone(),
                                        session.clone(),
                                        Val::Bool(true),
                                        include_inactive.clone(),
                                    ]),
                                )
                                .await?,
                        );
                    }
                    all_1
                })]),
            )
            .await;
        }
        let messages_by_session = {
            let new_4 = NewDict::default();
            let mut each_5 = Each::of(world, &sessions).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let session = thing_6;
                new_4.put(item(world, &session, &text("id")).await?, list(vec![]));
            }
            new_4.done()
        };
        let session_ids = call(
            world,
            "builtins:list",
            Args::new([messages_by_session.clone()]),
        )
        .await?;
        let active_clause = call(
            world,
            "persistence.sqlite.housekeeping._portability:_active_clause",
            Args::new([include_inactive.clone(), Val::Bool(false)]),
        )
        .await?;
        let mut row = Val::None;
        let mut each_7 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    Val::Int(0),
                    call(world, "builtins:len", Args::new([session_ids.clone()])).await?,
                    Val::Int(900),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let start = thing_8;
            let chunk = item(
                world,
                &session_ids,
                &slice(
                    world,
                    start.clone(),
                    op(world, Op::Add, &start, &Val::Int(900)).await?,
                    Val::None,
                )
                .await?,
            )
            .await?;
            let rows = world
                .call(
                    &holder,
                    "_read_all",
                    Args::new([
                        {
                            let mut shown_9 = String::new();
                            shown_9.push_str("SELECT * FROM messages WHERE session_id IN (");
                            shown_9 += &shown(
                                world,
                                &world
                                    .call(
                                        &text(","),
                                        "join",
                                        Args::new([list({
                                            let mut all_10 = Vec::new();
                                            let mut each_11 = Each::of(world, &chunk).await?;
                                            while let Some(thing_12) = each_11.next(world).await? {
                                                let _unused = thing_12;
                                                all_10.push(text("?"));
                                            }
                                            all_10
                                        })]),
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_9.push_str(") ");
                            shown_9 += &shown(world, &active_clause, ' ', "").await?;
                            shown_9.push_str(" ORDER BY session_id, id");
                            Val::from(shown_9)
                        },
                        chunk.clone(),
                    ]),
                )
                .await?;
            let mut each_13 = Each::of(world, &rows).await?;
            while let Some(thing_14) = each_13.next(world).await? {
                row = thing_14;
                world
                    .call(
                        &item(
                            world,
                            &messages_by_session,
                            &item(world, &row, &text("session_id")).await?,
                        )
                        .await?,
                        "append",
                        Args::new([call(
                            world,
                            "persistence.sqlite.housekeeping._portability:_row_to_message_dict",
                            Args::new([holder.clone(), row.clone()])
                                .with("warn_context", text("get_messages"))
                                .with("summary_flag", Val::Bool(true)),
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        call(world, "builtins:tuple", Args::new([list({ let mut all_15 = Vec::new();
let mut each_16 = Each::of(world, &sessions).await?;
while let Some(thing_17) = each_16.next(world).await? {
let session = thing_17;
all_15.push(call(world, "persistence.sqlite.housekeeping._portability:SessionExport", Args::default().with("session", call(world, "persistence.sqlite.housekeeping._portability:_export_row", Args::new([session.clone()])).await?).with("messages", call(world, "builtins:tuple", Args::new([call(world, "builtins:map", Args::new([world.look_up("persistence.sqlite.housekeeping._portability:_transcript_row").await?, item(world, &messages_by_session, &item(world, &session, &text("id")).await?).await?])).await?])).await?)).await?);
}
all_15 })])).await
    })
}

/// `persistence.sqlite.housekeeping._portability:SessionPortability.export_all`
fn session_portability_export_all_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let source = locals.take("source");
        let include_compacted = locals.take("include_compacted");
        let include_inactive = locals.take("include_inactive");
        let scope_1 = call(
            world,
            "persistence.sqlite.housekeeping._portability:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &this,
                        "_export_all",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            source.clone(),
                            include_compacted.clone(),
                            include_inactive.clone(),
                        ]),
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping._portability:SessionPortability.import_sessions`
fn session_portability_import_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let sessions = locals.take("sessions");
        if !(world
            .is_instance(
                &sessions,
                &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("sessions must be a list")]),
                )
                .await?,
            )
            .await);
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([sessions.clone()])).await?,
            &world
                .look_up("persistence.sqlite.housekeeping._portability:IMPORT_MAX_SESSIONS")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("sessions must contain at most ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.housekeeping._portability:IMPORT_MAX_SESSIONS").await?, ' ', "").await?;
shown_1.push_str(" entries");
Val::from(shown_1) }])).await?).await);
        }
        let [part_2, part_3] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.housekeeping._portability:_validate_import_payload",
                Args::new([call(world, "builtins:list", Args::new([sessions.clone()])).await?]),
            )
            .await?,
        )
        .await?;
        let normalized = Shared::of(part_2);
        let errors = part_3;
        if world.is_true(&errors).await? {
            return call(
                world,
                "persistence.sqlite.housekeeping._portability:ImportResult",
                Args::default()
                    .with("ok", Val::Bool(false))
                    .with("imported", Val::Int(0))
                    .with("skipped", Val::Int(0))
                    .with("detached", Val::Int(0))
                    .with(
                        "errors",
                        call(world, "builtins:tuple", Args::new([errors.clone()])).await?,
                    ),
            )
            .await;
        }
        let holder = Shared::of(
            world
                .call(
                    &world.get(&this, "_store").await?,
                    "holder",
                    Args::default(),
                )
                .await?,
        );
        let memberships = Shared::of(
            call(
                world,
                "persistence.sqlite.housekeeping._portability:_import_memberships",
                Args::new([
                    list({
                        let mut all_4 = Vec::new();
                        let mut each_5 = Each::of(world, &normalized.get()).await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let item_ = thing_6;
                            all_4.push(item(world, &item_, &text("session")).await?);
                        }
                        all_4
                    }),
                    world.get(&this, "_store.scope.profile_dir").await?,
                ]),
            )
            .await?,
        );
        let do_ = world.closure("persistence.sqlite.housekeeping._portability:SessionPortability.import_sessions.<locals>._do", &[], session_portability_import_sessions_do, vec![Param { name: "conn", kind: "", default: None }], &[("holder", &holder), ("memberships", &memberships), ("normalized", &normalized)]);
        let scope_7 = call(
            world,
            "persistence.sqlite.housekeeping._portability:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_7).await?;
        let done_8 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&holder.get(), "_execute_write", Args::new([do_.clone()]))
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_7, done_8).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping._portability:SessionPortability.import_sessions.<locals>._do`
fn session_portability_import_sessions_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let holder = locals.shared("holder");
        let memberships = locals.shared("memberships");
        let normalized = locals.shared("normalized");
        let ids = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &normalized.get()).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let item_2 = thing_3;
                all_1.push(
                    world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_4 = world
                                        .call(
                                            &item(world, &item_2, &text("session")).await?,
                                            "get",
                                            Args::new([text("id")]),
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
                        .await?,
                );
            }
            all_1
        });
        let mut deleted = Val::None;
        if world
            .is_true(&{
                deleted = list({
                    let mut all_9 = Vec::new();
                    let mut each_10 = Each::of(world, &ids).await?;
                    while let Some(thing_11) = each_10.next(world).await? {
                        let sid = thing_11;
                        if !(world
                            .is_true(
                                &call(
                                    world,
                                    "persistence.sqlite.housekeeping._portability:retired_in",
                                    Args::new([conn.clone(), sid.clone()]),
                                )
                                .await?,
                            )
                            .await?)
                        {
                            continue;
                        }
                        all_9.push(sid.clone());
                    }
                    all_9
                });
                deleted.clone()
            })
            .await?
        {
            return call(
                world,
                "persistence.sqlite.housekeeping._portability:ImportResult",
                Args::default()
                    .with("ok", Val::Bool(false))
                    .with("imported", Val::Int(0))
                    .with("skipped", Val::Int(0))
                    .with("detached", Val::Int(0))
                    .with(
                        "errors",
                        call(
                            world,
                            "builtins:tuple",
                            Args::new([list({
                                let mut all_5 = Vec::new();
                                let mut each_6 = Each::of(world, &deleted).await?;
                                while let Some(thing_7) = each_6.next(world).await? {
                                    let sid = thing_7;
                                    all_5.push({
                                        let mut shown_8 = String::new();
                                        shown_8.push_str("session ");
                                        shown_8 += &shown(world, &sid, ' ', "").await?;
                                        shown_8.push_str(
                                            " was deleted here; a deleted session is not restored",
                                        );
                                        Val::from(shown_8)
                                    });
                                }
                                all_5
                            })]),
                        )
                        .await?,
                    ),
            )
            .await;
        }
        let imported_ids = list(vec![]);
        let skipped_ids = list(vec![]);
        let parent_updates = list(vec![]);
        let mut each_12 = Each::of(world, &normalized.get()).await?;
        while let Some(thing_13) = each_12.next(world).await? {
            let item_ = thing_13;
            let raw = item(world, &item_, &text("session")).await?;
            let session_id = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_14 = world.call(&raw, "get", Args::new([text("id")])).await?;
                            if world.is_true(&first_14).await? {
                                first_14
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
                    &world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([
                                        text("SELECT 1 FROM sessions WHERE id = ? LIMIT 1"),
                                        Val::tuple([session_id.clone()]),
                                    ]),
                                )
                                .await?,
                            "fetchone",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &skipped_ids,
                        "append",
                        Args::new([call(
                            world,
                            "persistence.sqlite.housekeeping._portability:SessionId",
                            Args::new([session_id.clone()]),
                        )
                        .await?]),
                    )
                    .await?;
                continue;
            }
            call(
                world,
                "persistence.sqlite.housekeeping._portability:_import_session_row",
                Args::new([
                    holder.get(),
                    conn.clone(),
                    raw.clone(),
                    item(world, &item_, &text("messages")).await?,
                    session_id.clone(),
                ])
                .with(
                    "project_id",
                    item(world, &memberships.get(), &session_id).await?,
                ),
            )
            .await?;
            let parent_id = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_15 = world
                                .call(&raw, "get", Args::new([text("parent_session_id")]))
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
                .await?;
            if world.is_true(&parent_id).await? {
                world
                    .call(
                        &parent_updates,
                        "append",
                        Args::new([Val::tuple([session_id.clone(), parent_id.clone()])]),
                    )
                    .await?;
            }
            world
                .call(
                    &imported_ids,
                    "append",
                    Args::new([call(
                        world,
                        "persistence.sqlite.housekeeping._portability:SessionId",
                        Args::new([session_id.clone()]),
                    )
                    .await?]),
                )
                .await?;
        }
        call(
            world,
            "persistence.sqlite.housekeeping._portability:ImportResult",
            Args::default()
                .with("ok", Val::Bool(true))
                .with(
                    "imported",
                    call(world, "builtins:len", Args::new([imported_ids.clone()])).await?,
                )
                .with(
                    "skipped",
                    call(world, "builtins:len", Args::new([skipped_ids.clone()])).await?,
                )
                .with(
                    "detached",
                    call(
                        world,
                        "persistence.sqlite.housekeeping._portability:_attach_import_parents",
                        Args::new([conn.clone(), parent_updates.clone()]),
                    )
                    .await?,
                )
                .with(
                    "imported_ids",
                    call(world, "builtins:tuple", Args::new([imported_ids.clone()])).await?,
                )
                .with(
                    "skipped_ids",
                    call(world, "builtins:tuple", Args::new([skipped_ids.clone()])).await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.housekeeping._portability:SessionPortability.find_foreign_import`
fn session_portability_find_foreign_import(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let origin = locals.take("origin");
        let mut found = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.housekeeping._portability:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?,
                    "_read_ctx",
                    Args::default(),
                )
                .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let conn = entered_5;
                found = call(
                    world,
                    "persistence.sqlite.housekeeping._portability:_find_foreign_import_on_conn",
                    Args::new([
                        conn.clone(),
                        world.call(&origin, "as_dict", Args::default()).await?,
                    ]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_3, done_4).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if found.is_none() {
            Val::None
        } else {
            call(
                world,
                "persistence.sqlite.housekeeping._portability:SessionId",
                Args::new([found.clone()]),
            )
            .await?
        })
    })
}

/// `persistence.sqlite.housekeeping._portability:SessionPortability.import_foreign_history`
fn session_portability_import_foreign_history(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let origin = locals.take("origin");
        let messages = locals.take("messages");
        let title = locals.shared("title");
        let cwd = locals.take("cwd");
        let profile = locals.shared("profile");
        let origin_dict = Shared::of(world.call(&origin, "as_dict", Args::default()).await?);
        let turns = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &messages).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let turn = thing_3;
                all_1.push({
                    let new_4 = NewDict::default();
                    new_4.put(text("role"), world.get(&turn, "role").await?);
                    new_4.put(text("content"), world.get(&turn, "content").await?);
                    new_4.done()
                });
            }
            all_1
        });
        let session_id = Shared::of(
            call(
                world,
                "persistence.sqlite.housekeeping._portability:new_session_id",
                Args::default().with("hex_len", Val::Int(12)),
            )
            .await?,
        );
        let [part_6, part_7] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.housekeeping._portability:_validate_import_payload",
                Args::new([list(vec![{
                    let new_5 = NewDict::default();
                    new_5.put(text("id"), session_id.get());
                    new_5.put(
                        text("source"),
                        item(world, &origin_dict.get(), &text("tool")).await?,
                    );
                    new_5.put(text("title"), title.get());
                    new_5.put(text("cwd"), cwd.clone());
                    new_5.put(text("messages"), turns.clone());
                    new_5.done()
                }])]),
            )
            .await?,
        )
        .await?;
        let normalized = Shared::of(part_6);
        let errors = part_7;
        if world.is_true(&errors).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([item(
                        world,
                        &item(world, &errors, &Val::Int(0)).await?,
                        &text("error"),
                    )
                    .await?]),
                )
                .await?,
            )
            .await);
        }
        let holder = Shared::of(
            world
                .call(
                    &world.get(&this, "_store").await?,
                    "holder",
                    Args::default(),
                )
                .await?,
        );
        let do_ = world.closure("persistence.sqlite.housekeeping._portability:SessionPortability.import_foreign_history.<locals>._do", &[], session_portability_import_foreign_history_do, vec![Param { name: "conn", kind: "", default: None }], &[("holder", &holder), ("normalized", &normalized), ("origin_dict", &origin_dict), ("profile", &profile), ("session_id", &session_id), ("title", &title)]);
        let scope_8 = call(
            world,
            "persistence.sqlite.housekeeping._portability:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_8).await?;
        let done_9 = block(async {
            let mut done_10 = block(async {
                return Ok(Flow::Return(
                    world
                        .call(&holder.get(), "_execute_write", Args::new([do_.clone()]))
                        .await?,
                ));
            })
            .await;
            if let Err(error_11) = &done_10 {
                let error_11 = error_11.clone();
                if takes(
                    world,
                    &error_11,
                    &world.look_up("sqlite3:IntegrityError").await?,
                )
                .await?
                {
                    let exc = Val::from(error_11.clone());
                    done_10 = block(async {
                        if contains(
                            world,
                            &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            &text("sessions.id"),
                        )
                        .await?
                        {
                            return Err(raised_from(
                                world,
                                &call(
                                    world,
                                    "persistence.sqlite.housekeeping._portability:Conflict",
                                    Args::new([text("session"), session_id.get()]),
                                )
                                .await?,
                                &exc,
                            )
                            .await);
                        }
                        return Err(error_11.clone());
                    })
                    .await;
                }
            }
            match done_10? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_8, done_9).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping._portability:SessionPortability.import_foreign_history.<locals>._do`
fn session_portability_import_foreign_history_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let holder = locals.shared("holder");
        let normalized = locals.shared("normalized");
        let origin_dict = locals.shared("origin_dict");
        let profile = locals.shared("profile");
        let session_id = locals.shared("session_id");
        let title = locals.shared("title");
        let existing = call(
            world,
            "persistence.sqlite.housekeeping._portability:_find_foreign_import_on_conn",
            Args::new([conn.clone(), origin_dict.get()]),
        )
        .await?;
        if world.is_true(&existing).await? {
            return call(
                world,
                "persistence.sqlite.housekeeping._portability:ForeignImportResult",
                Args::default()
                    .with(
                        "session_id",
                        call(
                            world,
                            "persistence.sqlite.housekeeping._portability:SessionId",
                            Args::new([existing.clone()]),
                        )
                        .await?,
                    )
                    .with("already_imported", Val::Bool(true)),
            )
            .await;
        }
        let item_ = item(world, &normalized.get(), &Val::Int(0)).await?;
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    text("SELECT 1 FROM sessions WHERE title = ?"),
                                    Val::tuple([title.get()]),
                                ]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            let new_2 = {
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &title.get(), ' ', "").await?;
                shown_1.push_str(" (");
                shown_1 += &shown(
                    world,
                    &item(
                        world,
                        &session_id.get(),
                        &slice(world, Val::Int(-12), Val::None, Val::None).await?,
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(")");
                Val::from(shown_1)
            };
            put_item(
                world,
                &item(world, &item_, &text("session")).await?,
                &text("title"),
                new_2,
            )
            .await?;
        }
        call(
            world,
            "persistence.sqlite.housekeeping._portability:_import_session_row",
            Args::new([
                holder.get(),
                conn.clone(),
                item(world, &item_, &text("session")).await?,
                item(world, &item_, &text("messages")).await?,
                session_id.get(),
            ]),
        )
        .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET origin_json = ?, profile_name = ? WHERE id = ?"),
                    Val::tuple([
                        call(
                            world,
                            "json:dumps",
                            Args::new([{
                                let new_3 = NewDict::default();
                                new_3.put(text("imported_from"), origin_dict.get());
                                new_3.done()
                            }]),
                        )
                        .await?,
                        profile.get(),
                        session_id.get(),
                    ]),
                ]),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.housekeeping._portability:ForeignImportResult",
            Args::default()
                .with(
                    "session_id",
                    call(
                        world,
                        "persistence.sqlite.housekeeping._portability:SessionId",
                        Args::new([session_id.get()]),
                    )
                    .await?,
                )
                .with("already_imported", Val::Bool(false)),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.housekeeping._portability:_export_row",
        export_row
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:_find_foreign_import_on_conn",
        find_foreign_import_on_conn
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:_import_text_or_none",
        import_text_or_none
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:_import_int_or_none",
        import_int_or_none
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:_import_non_finite_path",
        import_non_finite_path
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:_import_load_json",
        import_load_json
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:_import_json_object_or_none",
        import_json_object_or_none
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:_coerce_or",
        coerce_or
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:_import_int_or_bounded",
        import_int_or_bounded
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:_normalize_import_message",
        normalize_import_message
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:_validate_import_message_content",
        validate_import_message_content
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:_import_float_or_finite",
        import_float_or_finite
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:_normalize_import_session",
        normalize_import_session
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:_validate_import_payload",
        validate_import_payload
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:_validate_import_session",
        validate_import_session
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:_import_project_id",
        import_project_id
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:_import_memberships",
        import_memberships
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:_import_session_row",
        import_session_row
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:_import_session_row.<locals>._json_value",
        import_session_row_json_value
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:_attach_import_parents",
        attach_import_parents
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:_attach_import_parents.<locals>._would_create_cycle",
        attach_import_parents_would_create_cycle
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:SessionPortability._with_messages",
        session_portability_with_messages
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:SessionPortability._export_session",
        session_portability_export_session
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:SessionPortability.export_session",
        session_portability_export_session_2
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:SessionPortability.export_session_lineage",
        session_portability_export_session_lineage
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:SessionPortability._export_all",
        session_portability_export_all
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:SessionPortability.export_all",
        session_portability_export_all_2
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:SessionPortability.import_sessions",
        session_portability_import_sessions
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:SessionPortability.import_sessions.<locals>._do",
        session_portability_import_sessions_do
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:SessionPortability.find_foreign_import",
        session_portability_find_foreign_import
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:SessionPortability.import_foreign_history",
        session_portability_import_foreign_history
    ),
    code!(
        "persistence.sqlite.housekeeping._portability:SessionPortability.import_foreign_history.<locals>._do",
        session_portability_import_foreign_history_do
    ),
];
