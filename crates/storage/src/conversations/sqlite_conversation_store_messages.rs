//! `persistence.sqlite.conversation._store.messages` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.messages:_bump_conversation_generation`
fn bump_conversation_generation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let end_reason = locals.take("end_reason");
        if !contains(
            world,
            &world
                .look_up("persistence.sqlite.conversation._store.messages:_RESET_END_REASONS")
                .await?,
            &end_reason,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT source, session_key FROM sessions WHERE id = ?"),
                            Val::tuple([session_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none() {
            return Ok(Val::None);
        }
        let [part_5, part_6] = unpack(
            world,
            &world
                .iterator(&list({
                    let mut all_1 = Vec::new();
                    let mut each_2 =
                        Each::of(world, &Val::tuple([text("source"), text("session_key")])).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let k = thing_3;
                        all_1.push(
                            world
                                .call(
                                    &call(
                                        world,
                                        "builtins:str",
                                        Args::new([{
                                            let first_4 = item(world, &row, &k).await?;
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
                }))
                .await?,
        )
        .await?;
        let source = part_5;
        let session_key = part_6;
        if world.is_true(&source).await? && world.is_true(&session_key).await? {
            world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_BUMP_GENERATION_SQL").await?, Val::tuple([source.clone(), session_key.clone()])])).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.messages:_encode_content`
fn encode_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut content = locals.take("content");
        if world
            .is_instance(&content, &world.name("builtins:str")?)
            .await?
        {
            content = call(
                world,
                "persistence.sqlite.conversation._store.messages:_sanitize_surrogates",
                Args::new([content.clone()]),
            )
            .await?;
            if !(world.is_true(&world.call(&content, "startswith", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_CONTENT_JSON_PREFIX").await?])).await?).await?) {
return Ok(content.clone());
}
        } else if content.is_none()
            || world
                .is_instance(
                    &content,
                    &Val::tuple([
                        world.name("builtins:bytes")?,
                        world.name("builtins:int")?,
                        world.name("builtins:float")?,
                    ]),
                )
                .await?
        {
            return Ok(content.clone());
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                op(
                    world,
                    Op::Add,
                    &world
                        .look_up(
                            "persistence.sqlite.conversation._store.messages:_CONTENT_JSON_PREFIX",
                        )
                        .await?,
                    &call(world, "json:dumps", Args::new([content.clone()])).await?,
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
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "persistence.sqlite.conversation._store.messages:_sanitize_surrogates",
                            Args::new([
                                call(world, "builtins:str", Args::new([content.clone()])).await?
                            ]),
                        )
                        .await?,
                    ));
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

/// `persistence.sqlite.conversation._store.messages:_decode_content`
fn decode_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        if world.is_instance(&content, &world.name("builtins:str")?).await? && world.is_true(&world.call(&content, "startswith", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_CONTENT_JSON_PREFIX").await?])).await?).await? {
return call(world, "persistence.sqlite.conversation._store.messages:_json_or", Args::new([item(world, &content, &slice(world, call(world, "builtins:len", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_CONTENT_JSON_PREFIX").await?])).await?, Val::None, Val::None).await?).await?, content.clone(), text("Failed to decode JSON-encoded message content; returning raw string")])).await;
}
        Ok(content.clone())
    })
}

/// `persistence.sqlite.conversation._store.messages:_encode_display_metadata`
fn encode_display_metadata(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut display_metadata = locals.take("display_metadata");
        if !world.is_true(&display_metadata).await? {
            return Ok(Val::None);
        }
        if world
            .is_instance(&display_metadata, &world.name("builtins:str")?)
            .await?
        {
            display_metadata = call(
                world,
                "persistence.sqlite.conversation._store.messages:_json_or",
                Args::new([
                    display_metadata.clone(),
                    world
                        .look_up("persistence.sqlite.conversation._store.messages:_INVALID")
                        .await?,
                    text("Ignoring non-JSON display metadata on write"),
                ]),
            )
            .await?;
            if is_same(
                &display_metadata,
                &world
                    .look_up("persistence.sqlite.conversation._store.messages:_INVALID")
                    .await?,
            ) {
                return Ok(Val::None);
            }
            if !(world
                .is_instance(&display_metadata, &world.name("builtins:dict")?)
                .await?)
            {
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.conversation._store.messages:logger")
                            .await?,
                        "warning",
                        Args::new([text("Ignoring non-object display metadata on write")]),
                    )
                    .await?;
                return Ok(Val::None);
            }
        } else if !(world
            .is_instance(&display_metadata, &world.name("builtins:dict")?)
            .await?)
        {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite.conversation._store.messages:logger")
                        .await?,
                    "warning",
                    Args::new([
                        text("Ignoring unexpected display metadata type on write: %s"),
                        world
                            .get(
                                &call(
                                    world,
                                    "builtins:type",
                                    Args::new([display_metadata.clone()]),
                                )
                                .await?,
                                "__name__",
                            )
                            .await?,
                    ]),
                )
                .await?;
            return Ok(Val::None);
        }
        call(world, "json:dumps", Args::new([display_metadata.clone()])).await
    })
}

/// `persistence.sqlite.conversation._store.messages:_decode_display_metadata`
fn decode_display_metadata(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        if raw.is_none() {
            return Ok(Val::None);
        }
        let mut meta = raw.clone();
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([Val::Int(2)])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _unused = thing_2;
            if world
                .is_instance(&meta, &world.name("builtins:str")?)
                .await?
            {
                meta = call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_json_or",
                    Args::new([
                        meta.clone(),
                        world
                            .look_up("persistence.sqlite.conversation._store.messages:_INVALID")
                            .await?,
                        text("Ignoring invalid display metadata on message row"),
                    ]),
                )
                .await?;
            }
        }
        if is_same(
            &meta,
            &world
                .look_up("persistence.sqlite.conversation._store.messages:_INVALID")
                .await?,
        ) {
            return Ok(Val::None);
        }
        if !(world
            .is_instance(&meta, &world.name("builtins:dict")?)
            .await?)
        {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite.conversation._store.messages:logger")
                        .await?,
                    "warning",
                    Args::new([text("Ignoring non-object display metadata on message row")]),
                )
                .await?;
            return Ok(Val::None);
        }
        Ok(meta.clone())
    })
}

/// `persistence.sqlite.conversation._store.messages:_reasoning_json_text`
fn reasoning_json_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(if !world.is_true(&value).await? {
            Val::None
        } else {
            if world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
            {
                value.clone()
            } else {
                call(world, "json:dumps", Args::new([value.clone()])).await?
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.messages:_check_transcript_write_guards`
fn check_transcript_write_guards(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let compression_lock_holder = locals.take("compression_lock_holder");
        let turn_lease_holder = locals.take("turn_lease_holder");
        let turn_lease_ttl_seconds = locals.take("turn_lease_ttl_seconds");
        let reject_active_turn_lease = locals.take("reject_active_turn_lease");
        let reject_active_compression_lock = locals.take("reject_active_compression_lock");
        let allow_closed_compression_parent = locals.take("allow_closed_compression_parent");
        let sessioncompressioninprogresserror = world
            .look_up("persistence.sqlite._state.errors:SessionCompressionInProgressError")
            .await?;
        let compressionsessionclosederror = world
            .look_up("persistence.sqlite._state.errors:CompressionSessionClosedError")
            .await?;
        let sessionturnleaselosterror = world
            .look_up("persistence.sqlite._state.errors:SessionTurnLeaseLostError")
            .await?;
        let session_turn_lease_key_on_conn = world.look_up("persistence.sqlite.conversation._store.compression:_session_turn_lease_key_on_conn").await?;
        if world.is_true(&reject_active_compression_lock).await? {
            let active_lock = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_COMPRESSION_LOCK_ROW_SQL").await?, Val::tuple([session_id.clone()])])).await?, "fetchone", Args::default()).await?;
            if !active_lock.is_none() {
                if world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite.conversation._store.messages:_stale_holder",
                            Args::new([
                                active_lock.clone(),
                                call(world, "time:time", Args::default()).await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?
                {
                    world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_DELETE_COMPRESSION_LOCK_SQL").await?, Val::tuple([session_id.clone(), item(world, &active_lock, &text("holder")).await?])])).await?;
                } else if !equal(
                    world,
                    &item(world, &active_lock, &text("holder")).await?,
                    &compression_lock_holder,
                )
                .await?
                {
                    return Err(raised(
                        world,
                        &world
                            .call(
                                &sessioncompressioninprogresserror,
                                "__call__",
                                Args::new([{
                                    let mut shown_1 = String::new();
                                    shown_1.push_str("Session ");
                                    shown_1 += &shown(world, &session_id, 'r', "").await?;
                                    shown_1.push_str(" is being compressed by another writer");
                                    Val::from(shown_1)
                                }]),
                            )
                            .await?,
                    )
                    .await);
                }
            }
        }
        if world.is_true(&turn_lease_holder).await?
            || world.is_true(&reject_active_turn_lease).await?
        {
            let conversation_id = world
                .call(
                    &session_turn_lease_key_on_conn,
                    "__call__",
                    Args::new([holder.clone(), conn.clone(), session_id.clone()]),
                )
                .await?;
            let lease = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_TURN_LEASE_ROW_SQL").await?, Val::tuple([conversation_id.clone()])])).await?, "fetchone", Args::default()).await?;
            let now = call(world, "time:time", Args::default()).await?;
            if world.is_true(&turn_lease_holder).await? {
                if lease.is_none()
                    || (!equal(
                        world,
                        &item(world, &lease, &text("holder")).await?,
                        &turn_lease_holder,
                    )
                    .await?)
                {
                    return Err(raised(
                        world,
                        &world
                            .call(
                                &sessionturnleaselosterror,
                                "__call__",
                                Args::new([{
                                    let mut shown_2 = String::new();
                                    shown_2.push_str(
                                        "Session turn lease lost; refusing transcript write for ",
                                    );
                                    shown_2 += &shown(world, &session_id, 'r', "").await?;
                                    Val::from(shown_2)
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
                        "builtins:float",
                        Args::new([item(world, &lease, &text("expires_at")).await?]),
                    )
                    .await?,
                    &now,
                    std::cmp::Ordering::is_le,
                )
                .await?
                {
                    world.call(&conn, "execute", Args::new([text("UPDATE session_turn_leases SET expires_at = ? WHERE conversation_id = ? AND holder = ?"), Val::tuple([op(world, Op::Add, &now, &call(world, "builtins:max", Args::new([Val::Float(0.1), call(world, "builtins:float", Args::new([turn_lease_ttl_seconds.clone()])).await?])).await?).await?, conversation_id.clone(), turn_lease_holder.clone()])])).await?;
                }
            } else if !lease.is_none() {
                if !(world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite.conversation._store.messages:_stale_holder",
                            Args::new([lease.clone(), now.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    return Err(raised(world, &world.call(&sessionturnleaselosterror, "__call__", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("Session has an active turn lease; refusing transcript mutation for ");
shown_3 += &shown(world, &session_id, 'r', "").await?;
Val::from(shown_3) }])).await?).await);
                }
                world.call(&conn, "execute", Args::new([text("DELETE FROM session_turn_leases WHERE conversation_id = ? AND holder = ?"), Val::tuple([conversation_id.clone(), item(world, &lease, &text("holder")).await?])])).await?;
            }
        }
        if world.is_true(&call(world, "persistence.sqlite.conversation._store.messages:_ended_by_compression", Args::new([world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_ENDED_ROW_SQL").await?, Val::tuple([session_id.clone()])])).await?, "fetchone", Args::default()).await?])).await?).await? && !world.is_true(&allow_closed_compression_parent).await? {
return Err(raised(world, &world.call(&compressionsessionclosederror, "__call__", Args::new([session_id.clone()])).await?).await);
}
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.messages:_message_row_params`
fn message_row_params(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let role = locals.take("role");
        let msg = locals.shared("msg");
        let tool_calls = locals.take("tool_calls");
        let message_timestamp = locals.take("message_timestamp");
        let keep_reasoning = locals.shared("keep_reasoning");
        let str_or_none = world.closure(
            "persistence.sqlite.conversation._store.messages:_message_row_params.<locals>.<lambda>",
            &[],
            message_row_params_lambda,
            vec![Param {
                name: "v",
                kind: "",
                default: None,
            }],
            &[],
        );
        let reasoning = world.closure(
            "persistence.sqlite.conversation._store.messages:_message_row_params.<locals>.<lambda>",
            &[],
            message_row_params_lambda_2,
            vec![Param {
                name: "key",
                kind: "",
                default: None,
            }],
            &[("keep_reasoning", &keep_reasoning), ("msg", &msg)],
        );
        let encoded_content = call(
            world,
            "persistence.sqlite.conversation._store.messages:_encode_content",
            Args::new([world
                .call(&msg.get(), "get", Args::new([text("content")]))
                .await?]),
        )
        .await?;
        let encoded_tool_calls = if world.is_true(&tool_calls).await? {
            call(world, "json:dumps", Args::new([tool_calls.clone()])).await?
        } else {
            Val::None
        };
        let encoded_tool_name = call(
            world,
            "persistence.sqlite.conversation._store.messages:_scrub_surrogates",
            Args::new([world
                .call(&msg.get(), "get", Args::new([text("tool_name")]))
                .await?]),
        )
        .await?;
        let mut display_metadata = world
            .call(&msg.get(), "get", Args::new([text("display_metadata")]))
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &msg.get(),
                        "get",
                        Args::new([world
                            .look_up("persistence.sqlite.conversation._store.messages:DATA_USE")
                            .await?]),
                    )
                    .await?,
            )
            .await?
            && world
                .is_instance(
                    &display_metadata,
                    &Val::tuple([
                        world.name("builtins:dict")?,
                        call(world, "builtins:type", Args::new([Val::None])).await?,
                    ]),
                )
                .await?
        {
            display_metadata = {
                let new_1 = NewDict::default();
                new_1
                    .all(
                        &{
                            let first_2 = display_metadata.clone();
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                NewDict::default().done()
                            }
                        },
                        world,
                    )
                    .await?;
                new_1.put(
                    world
                        .look_up("persistence.sqlite.conversation._store.messages:DATA_USE")
                        .await?,
                    call(
                        world,
                        "builtins:list",
                        Args::new([item(
                            world,
                            &msg.get(),
                            &world
                                .look_up("persistence.sqlite.conversation._store.messages:DATA_USE")
                                .await?,
                        )
                        .await?]),
                    )
                    .await?,
                );
                new_1.done()
            };
        }
        display_metadata = call(
            world,
            "persistence.sqlite.conversation._store.messages:_encode_display_metadata",
            Args::new([display_metadata.clone()]),
        )
        .await?;
        let identity_row = {
            let new_3 = NewDict::default();
            new_3.put(text("role"), role.clone());
            new_3.put(text("content"), encoded_content.clone());
            new_3.put(text("timestamp"), message_timestamp.clone());
            new_3.put(
                text("tool_call_id"),
                world
                    .call(&msg.get(), "get", Args::new([text("tool_call_id")]))
                    .await?,
            );
            new_3.put(text("tool_calls"), encoded_tool_calls.clone());
            new_3.put(text("tool_name"), encoded_tool_name.clone());
            new_3.put(
                text("display_kind"),
                world
                    .call(&msg.get(), "get", Args::new([text("display_kind")]))
                    .await?,
            );
            new_3.put(text("display_metadata"), display_metadata.clone());
            new_3.put(
                text("api_content"),
                world
                    .call(
                        &str_or_none,
                        "__call__",
                        Args::new([world
                            .call(&msg.get(), "get", Args::new([text("api_content")]))
                            .await?]),
                    )
                    .await?,
            );
            new_3.done()
        };
        Ok(Val::tuple({
            let mut all_4 = Vec::new();
            all_4.push(session_id.clone());
            all_4.push(role.clone());
            all_4.push(encoded_content.clone());
            all_4.push(
                world
                    .call(&msg.get(), "get", Args::new([text("tool_call_id")]))
                    .await?,
            );
            all_4.push(encoded_tool_calls.clone());
            all_4.push(encoded_tool_name.clone());
            all_4.push(
                world
                    .call(&msg.get(), "get", Args::new([text("effect_disposition")]))
                    .await?,
            );
            all_4.push(message_timestamp.clone());
            all_4.push(
                world
                    .call(&msg.get(), "get", Args::new([text("token_count")]))
                    .await?,
            );
            all_4.push(
                world
                    .call(&msg.get(), "get", Args::new([text("finish_reason")]))
                    .await?,
            );
            all_4.push(
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_scrub_surrogates",
                    Args::new([world
                        .call(&reasoning, "__call__", Args::new([text("reasoning")]))
                        .await?]),
                )
                .await?,
            );
            all_4.push(
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_scrub_surrogates",
                    Args::new([world
                        .call(
                            &reasoning,
                            "__call__",
                            Args::new([text("reasoning_content")]),
                        )
                        .await?]),
                )
                .await?,
            );
            all_4.extend(world.items(&world.iterator(&list({ let mut all_5 = Vec::new();
let mut each_6 = Each::of(world, &Val::tuple([text("reasoning_details"), text("codex_reasoning_items"), text("codex_message_items")])).await?;
while let Some(thing_7) = each_6.next(world).await? {
let k = thing_7;
all_5.push(call(world, "persistence.sqlite.conversation._store.messages:_reasoning_json_text", Args::new([world.call(&reasoning, "__call__", Args::new([k.clone()])).await?])).await?);
}
all_5 })).await?).await?);
            all_4.push({
                let first_8 = world
                    .call(&msg.get(), "get", Args::new([text("platform_message_id")]))
                    .await?;
                if world.is_true(&first_8).await? {
                    first_8
                } else {
                    world
                        .call(&msg.get(), "get", Args::new([text("message_id")]))
                        .await?
                }
            });
            all_4.push(
                if world
                    .is_true(
                        &world
                            .call(&msg.get(), "get", Args::new([text("observed")]))
                            .await?,
                    )
                    .await?
                {
                    Val::Int(1)
                } else {
                    Val::Int(0)
                },
            );
            all_4.push(
                if world
                    .is_true(
                        &world
                            .call(&msg.get(), "get", Args::new([text("_compressed_summary")]))
                            .await?,
                    )
                    .await?
                {
                    Val::Int(1)
                } else {
                    Val::Int(0)
                },
            );
            all_4.push(Val::Int(1));
            all_4.push(
                world
                    .call(
                        &str_or_none,
                        "__call__",
                        Args::new([world
                            .call(&msg.get(), "get", Args::new([text("api_content")]))
                            .await?]),
                    )
                    .await?,
            );
            all_4.push(
                world
                    .call(
                        &str_or_none,
                        "__call__",
                        Args::new([world
                            .call(&msg.get(), "get", Args::new([text("display_kind")]))
                            .await?]),
                    )
                    .await?,
            );
            all_4.push(display_metadata.clone());
            all_4.push(
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_display_identity",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation._store.messages:_display_dedupe_key",
                        Args::new([holder.clone(), identity_row.clone()]),
                    )
                    .await?]),
                )
                .await?,
            );
            all_4.push(
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages:message_uid_or_none",
                    Args::new([msg.get()]),
                )
                .await?,
            );
            all_4.push(
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_absorbed_uids_json",
                    Args::new([msg.get()]),
                )
                .await?,
            );
            all_4.push(
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_tool_call_uids_json",
                    Args::new([msg.get()]),
                )
                .await?,
            );
            all_4.push(
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_tool_call_uid_or_none",
                    Args::new([msg.get()]),
                )
                .await?,
            );
            all_4
        }))
    })
}

/// `persistence.sqlite.conversation._store.messages:_message_row_params.<locals>.<lambda>`
fn message_row_params_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let v = locals.take("v");
        Ok(
            if world.is_instance(&v, &world.name("builtins:str")?).await? {
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_scrub_surrogates",
                    Args::new([v.clone()]),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.conversation._store.messages:_message_row_params.<locals>.<lambda>`
fn message_row_params_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let keep_reasoning = locals.shared("keep_reasoning");
        let msg = locals.shared("msg");
        Ok(if world.is_true(&keep_reasoning.get()).await? {
            world
                .call(&msg.get(), "get", Args::new([key.clone()]))
                .await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation._store.messages:_stamp_tool_call_uids`
fn stamp_tool_call_uids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let tool_calls = locals.take("tool_calls");
        let batch_index = locals.take("batch_index");
        let role = world.call(&msg, "get", Args::new([text("role")])).await?;
        if (equal(world, &role, &text("assistant")).await?) && world.is_true(&tool_calls).await? {
            let uids = call(
                world,
                "persistence.sqlite.conversation._store.messages:tool_call_uid_map",
                Args::new([
                    call(
                        world,
                        "persistence.sqlite.conversation._store.messages:_tool_call_uid_map",
                        Args::new([msg.clone()]),
                    )
                    .await?,
                    tool_calls.clone(),
                ]),
            )
            .await?;
            if world.is_true(&uids).await? {
                let new_1 = uids.clone();
                put_item(
                    world,
                    &msg,
                    &world
                        .look_up("persistence.sqlite.conversation._store.messages:TOOL_CALL_UIDS")
                        .await?,
                    new_1,
                )
                .await?;
            }
            call(
                world,
                "persistence.sqlite.conversation._store.messages:index_tool_call_uids",
                Args::new([batch_index.clone(), msg.clone()]),
            )
            .await?;
        } else if equal(world, &role, &text("user")).await? {
            world.call(&batch_index, "clear", Args::default()).await?;
        } else if (equal(world, &role, &text("tool")).await?)
            && (call(
                world,
                "persistence.sqlite.conversation._store.messages:_tool_call_uid_or_none",
                Args::new([msg.clone()]),
            )
            .await?
            .is_none())
        {
            let uid = call(
                world,
                "persistence.sqlite.conversation._store.messages:resolve_tool_call_uid",
                Args::new([
                    batch_index.clone(),
                    world
                        .call(&msg, "get", Args::new([text("tool_call_id")]))
                        .await?,
                ]),
            )
            .await?;
            if world.is_true(&uid).await? {
                let new_2 = uid.clone();
                put_item(
                    world,
                    &msg,
                    &world
                        .look_up("persistence.sqlite.conversation._store.messages:TOOL_CALL_UID")
                        .await?,
                    new_2,
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.messages:_serialized_message_row`
fn serialized_message_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let msg = locals.take("msg");
        let message_timestamp = locals.take("message_timestamp");
        let role = world
            .call(&msg, "get", Args::new([text("role"), text("unknown")]))
            .await?;
        let params = call(
            world,
            "persistence.sqlite.conversation._store.messages:_message_row_params",
            Args::new([
                holder.clone(),
                session_id.clone(),
                role.clone(),
                msg.clone(),
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_parse_tool_calls",
                    Args::new([world
                        .call(&msg, "get", Args::new([text("tool_calls")]))
                        .await?]),
                )
                .await?,
                message_timestamp.clone(),
            ])
            .with(
                "keep_reasoning",
                Val::Bool(equal(world, &role, &text("assistant")).await?),
            ),
        )
        .await?;
        call(world, "builtins:dict", Args::new([call(world, "builtins:zip", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_MESSAGE_WRITE_COLUMNS").await?, params.clone()])).await?])).await
    })
}

/// `persistence.sqlite.conversation._store.messages:_decoded_repair_row`
fn decoded_repair_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let msg = {
            let new_1 = NewDict::default();
            new_1.put(text("role"), item(world, &row, &text("role")).await?);
            new_1.put(
                text("content"),
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_decode_content",
                    Args::new([item(world, &row, &text("content")).await?]),
                )
                .await?,
            );
            new_1.done()
        };
        let mut column = Val::None;
        let mut each_2 = Each::of(
            world,
            &Val::tuple([
                text("tool_call_id"),
                text("tool_name"),
                text("effect_disposition"),
                text("token_count"),
                text("finish_reason"),
            ]),
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            column = thing_3;
            if !item(world, &row, &column).await?.is_none() {
                put_item(world, &msg, &column, item(world, &row, &column).await?).await?;
            }
        }
        if world
            .is_true(&item(world, &row, &text("tool_calls")).await?)
            .await?
        {
            put_item(
                world,
                &msg,
                &text("tool_calls"),
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_json_or",
                    Args::new([
                        item(world, &row, &text("tool_calls")).await?,
                        list(vec![]),
                        text("Failed to deserialize repaired tool_calls, falling back to []"),
                    ]),
                )
                .await?,
            )
            .await?;
        }
        if !item(world, &row, &text("platform_message_id"))
            .await?
            .is_none()
        {
            put_item(
                world,
                &msg,
                &text("message_id"),
                item(world, &row, &text("platform_message_id")).await?,
            )
            .await?;
            put_item(
                world,
                &msg,
                &text("platform_message_id"),
                item(world, &row, &text("platform_message_id")).await?,
            )
            .await?;
        }
        if world
            .is_true(&item(world, &row, &text("observed")).await?)
            .await?
        {
            put_item(world, &msg, &text("observed"), Val::Bool(true)).await?;
        }
        if world
            .is_true(&item(world, &row, &text("_compressed_summary")).await?)
            .await?
        {
            put_item(world, &msg, &text("_compressed_summary"), Val::Bool(true)).await?;
        }
        call(
            world,
            "persistence.sqlite.conversation._store.messages:_restore_identity_columns",
            Args::new([row.clone(), msg.clone()]),
        )
        .await?;
        if !item(world, &row, &text("api_content")).await?.is_none() {
            put_item(
                world,
                &msg,
                &text("api_content"),
                item(world, &row, &text("api_content")).await?,
            )
            .await?;
        }
        if !item(world, &row, &text("display_kind")).await?.is_none() {
            put_item(
                world,
                &msg,
                &text("display_kind"),
                item(world, &row, &text("display_kind")).await?,
            )
            .await?;
        }
        if !item(world, &row, &text("display_metadata"))
            .await?
            .is_none()
        {
            let metadata = call(
                world,
                "persistence.sqlite.conversation._store.messages:_decode_display_metadata",
                Args::new([item(world, &row, &text("display_metadata")).await?]),
            )
            .await?;
            if !metadata.is_none() {
                put_item(world, &msg, &text("display_metadata"), metadata.clone()).await?;
            }
        }
        if equal(
            world,
            &item(world, &row, &text("role")).await?,
            &text("assistant"),
        )
        .await?
        {
            let mut each_4 = Each::of(
                world,
                &Val::tuple([text("reasoning"), text("reasoning_content")]),
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                column = thing_5;
                if !item(world, &row, &column).await?.is_none() {
                    put_item(world, &msg, &column, item(world, &row, &column).await?).await?;
                }
            }
            let mut each_6 = Each::of(
                world,
                &Val::tuple([
                    text("reasoning_details"),
                    text("codex_reasoning_items"),
                    text("codex_message_items"),
                ]),
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                column = thing_7;
                if world.is_true(&item(world, &row, &column).await?).await? {
                    put_item(
                        world,
                        &msg,
                        &column,
                        call(
                            world,
                            "persistence.sqlite.conversation._store.messages:_json_or",
                            Args::new([item(world, &row, &column).await?, Val::None, {
                                let mut shown_8 = String::new();
                                shown_8.push_str("Failed to deserialize repaired ");
                                shown_8 += &shown(world, &column, ' ', "").await?;
                                shown_8.push_str(", falling back to None");
                                Val::from(shown_8)
                            }]),
                        )
                        .await?,
                    )
                    .await?;
                }
            }
        }
        Ok(msg.clone())
    })
}

/// `persistence.sqlite.conversation._store.messages:_bump_session_counters`
fn bump_session_counters(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let inserted = locals.take("inserted");
        let tool_calls = locals.take("tool_calls");
        let unit = locals.take("unit");
        let [part_1, part_2] = unpack(
            world,
            &if world.is_true(&unit).await? {
                Val::tuple([text("1"), Val::tuple([])])
            } else {
                Val::tuple([text("?"), Val::tuple([inserted.clone()])])
            },
        )
        .await?;
        let inc = part_1;
        let params = part_2;
        if ordered(world, &tool_calls, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
            world.call(&conn, "execute", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("UPDATE sessions SET message_count = message_count + ");
shown_3 += &shown(world, &inc, ' ', "").await?;
shown_3.push_str(",\n                       tool_call_count = tool_call_count + ? WHERE id = ?");
Val::from(shown_3) }, Val::tuple({ let mut all_4 = Vec::new();
all_4.extend(world.items(&params).await?);
all_4.push(tool_calls.clone());
all_4.push(session_id.clone());
all_4 })])).await?;
        } else if ordered(world, &inserted, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        {
                            let mut shown_5 = String::new();
                            shown_5
                                .push_str("UPDATE sessions SET message_count = message_count + ");
                            shown_5 += &shown(world, &inc, ' ', "").await?;
                            shown_5.push_str(" WHERE id = ?");
                            Val::from(shown_5)
                        },
                        Val::tuple({
                            let mut all_6 = Vec::new();
                            all_6.extend(world.items(&params).await?);
                            all_6.push(session_id.clone());
                            all_6
                        }),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.messages:append_message`
fn append_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let role = locals.take("role");
        let content = locals.take("content");
        let tool_name = locals.take("tool_name");
        let tool_calls = locals.shared("tool_calls");
        let tool_call_id = locals.take("tool_call_id");
        let token_count = locals.take("token_count");
        let finish_reason = locals.take("finish_reason");
        let reasoning = locals.take("reasoning");
        let reasoning_content = locals.take("reasoning_content");
        let reasoning_details = locals.take("reasoning_details");
        let codex_reasoning_items = locals.take("codex_reasoning_items");
        let codex_message_items = locals.take("codex_message_items");
        let platform_message_id = locals.take("platform_message_id");
        let observed = locals.take("observed");
        let effect_disposition = locals.take("effect_disposition");
        let compressed_summary = locals.take("_compressed_summary");
        let timestamp = locals.take("timestamp");
        let api_content = locals.take("api_content");
        let display_kind = locals.take("display_kind");
        let display_metadata = locals.take("display_metadata");
        let compression_lock_holder = locals.shared("compression_lock_holder");
        let turn_lease_holder = locals.shared("turn_lease_holder");
        let turn_lease_ttl_seconds = locals.shared("turn_lease_ttl_seconds");
        let message_uid = locals.take("message_uid");
        let msg = call(
            world,
            "builtins:dict",
            Args::new([{
                let new_1 = NewDict::default();
                new_1.put(text("holder"), holder.get());
                new_1.put(text("session_id"), session_id.get());
                new_1.put(text("role"), role.clone());
                new_1.put(text("content"), content.clone());
                new_1.put(text("tool_name"), tool_name.clone());
                new_1.put(text("tool_calls"), tool_calls.get());
                new_1.put(text("tool_call_id"), tool_call_id.clone());
                new_1.put(text("token_count"), token_count.clone());
                new_1.put(text("finish_reason"), finish_reason.clone());
                new_1.put(text("reasoning"), reasoning.clone());
                new_1.put(text("reasoning_content"), reasoning_content.clone());
                new_1.put(text("reasoning_details"), reasoning_details.clone());
                new_1.put(text("codex_reasoning_items"), codex_reasoning_items.clone());
                new_1.put(text("codex_message_items"), codex_message_items.clone());
                new_1.put(text("platform_message_id"), platform_message_id.clone());
                new_1.put(text("observed"), observed.clone());
                new_1.put(text("effect_disposition"), effect_disposition.clone());
                new_1.put(text("_compressed_summary"), compressed_summary.clone());
                new_1.put(text("timestamp"), timestamp.clone());
                new_1.put(text("api_content"), api_content.clone());
                new_1.put(text("display_kind"), display_kind.clone());
                new_1.put(text("display_metadata"), display_metadata.clone());
                new_1.put(
                    text("compression_lock_holder"),
                    compression_lock_holder.get(),
                );
                new_1.put(text("turn_lease_holder"), turn_lease_holder.get());
                new_1.put(text("turn_lease_ttl_seconds"), turn_lease_ttl_seconds.get());
                new_1.put(text("message_uid"), message_uid.clone());
                new_1.done()
            }]),
        )
        .await?;
        put_item(
            world,
            &msg,
            &text("display_metadata"),
            call(
                world,
                "persistence.sqlite.conversation._store.messages:_encode_display_metadata",
                Args::new([display_metadata.clone()]),
            )
            .await?,
        )
        .await?;
        tool_calls.set(
            call(
                world,
                "persistence.sqlite.conversation._store.messages:_parse_tool_calls",
                Args::new([tool_calls.get()]),
            )
            .await?,
        );
        let message_timestamp = call(
            world,
            "persistence.sqlite.conversation._store.messages:_coerce_timestamp",
            Args::new([
                timestamp.clone(),
                call(world, "time:time", Args::default()).await?,
            ]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.messages:stamp_message_uid",
            Args::new([msg.clone()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.messages:_stamp_tool_call_uids",
            Args::new([msg.clone(), tool_calls.get(), NewDict::default().done()]),
        )
        .await?;
        let params = Shared::of(
            call(
                world,
                "persistence.sqlite.conversation._store.messages:_message_row_params",
                Args::new([
                    holder.get(),
                    session_id.get(),
                    role.clone(),
                    msg.clone(),
                    tool_calls.get(),
                    message_timestamp.clone(),
                ])
                .with("keep_reasoning", Val::Bool(true)),
            )
            .await?,
        );
        let do_ = world.closure(
            "persistence.sqlite.conversation._store.messages:append_message.<locals>._do",
            &[],
            append_message_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("compression_lock_holder", &compression_lock_holder),
                ("holder", &holder),
                ("params", &params),
                ("session_id", &session_id),
                ("tool_calls", &tool_calls),
                ("turn_lease_holder", &turn_lease_holder),
                ("turn_lease_ttl_seconds", &turn_lease_ttl_seconds),
            ],
        );
        world
            .call(
                &holder.get(),
                "_execute_write",
                Args::new([do_.clone()]).with(
                    "patience_s",
                    world
                        .get(&holder.get(), "_TRANSCRIPT_WRITE_PATIENCE_S")
                        .await?,
                ),
            )
            .await
    })
}

/// `persistence.sqlite.conversation._store.messages:append_message.<locals>._do`
fn append_message_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let compression_lock_holder = locals.shared("compression_lock_holder");
        let holder = locals.shared("holder");
        let params = locals.shared("params");
        let session_id = locals.shared("session_id");
        let tool_calls = locals.shared("tool_calls");
        let turn_lease_holder = locals.shared("turn_lease_holder");
        let turn_lease_ttl_seconds = locals.shared("turn_lease_ttl_seconds");
        call(
            world,
            "persistence.sqlite.conversation._store.messages:_check_transcript_write_guards",
            Args::new([
                holder.get(),
                conn.clone(),
                session_id.get(),
                compression_lock_holder.get(),
            ])
            .with("turn_lease_holder", turn_lease_holder.get())
            .with("turn_lease_ttl_seconds", turn_lease_ttl_seconds.get()),
        )
        .await?;
        let msg_id = world.get(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_INSERT_MESSAGE_SQL").await?, params.get()])).await?, "lastrowid").await?;
        call(
            world,
            "persistence.sqlite.conversation._store.messages:_new_occurrence_slot",
            Args::new([conn.clone(), msg_id.clone()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.messages:_bump_session_counters",
            Args::new([
                conn.clone(),
                session_id.get(),
                Val::Int(1),
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_tool_calls_count",
                    Args::new([tool_calls.get()]),
                )
                .await?,
            ])
            .with("unit", Val::Bool(true)),
        )
        .await?;
        Ok(msg_id.clone())
    })
}

/// `persistence.sqlite.conversation._store.messages:append_messages_batch`
fn append_messages_batch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let messages = locals.shared("messages");
        let compression_lock_holder = locals.shared("compression_lock_holder");
        let turn_lease_holder = locals.shared("turn_lease_holder");
        let chunk_rows = locals.take("chunk_rows");
        let turn_lease_ttl_seconds = locals.shared("turn_lease_ttl_seconds");
        if !world.is_true(&messages.get()).await? {
            return Ok(Val::Int(0));
        }
        if !chunk_rows.is_none()
            && (ordered(
                world,
                &call(world, "builtins:len", Args::new([messages.get()])).await?,
                &chunk_rows,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            let tool_uid_index = NewDict::default().done();
            let mut each_1 = Each::of(world, &messages.get()).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let msg = thing_2;
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_stamp_tool_call_uids",
                    Args::new([
                        msg.clone(),
                        call(
                            world,
                            "persistence.sqlite.conversation._store.messages:_parse_tool_calls",
                            Args::new([world
                                .call(&msg, "get", Args::new([text("tool_calls")]))
                                .await?]),
                        )
                        .await?,
                        tool_uid_index.clone(),
                    ]),
                )
                .await?;
            }
            return call(world, "builtins:sum", Args::new([list({ let mut all_3 = Vec::new();
let mut each_4 = Each::of(world, &call(world, "builtins:range", Args::new([Val::Int(0), call(world, "builtins:len", Args::new([messages.get()])).await?, chunk_rows.clone()])).await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
let start = thing_5;
all_3.push(call(world, "persistence.sqlite.conversation._store.messages:append_messages_batch", Args::new([holder.get(), session_id.get(), item(world, &messages.get(), &slice(world, start.clone(), op(world, Op::Add, &start, &chunk_rows).await?, Val::None).await?).await?]).with("compression_lock_holder", compression_lock_holder.get()).with("turn_lease_holder", turn_lease_holder.get()).with("turn_lease_ttl_seconds", turn_lease_ttl_seconds.get())).await?);
}
all_3 })])).await;
        }
        call(world, "persistence.sqlite.conversation._store.messages:_execute_transcript_write", Args::new([holder.get(), world.closure("persistence.sqlite.conversation._store.messages:append_messages_batch.<locals>.<lambda>", &[], append_messages_batch_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("compression_lock_holder", &compression_lock_holder), ("holder", &holder), ("messages", &messages), ("session_id", &session_id), ("turn_lease_holder", &turn_lease_holder), ("turn_lease_ttl_seconds", &turn_lease_ttl_seconds)]), messages.get()]).with("patience_s", world.get(&holder.get(), "_TRANSCRIPT_WRITE_PATIENCE_S").await?)).await
    })
}

/// `persistence.sqlite.conversation._store.messages:append_messages_batch.<locals>.<lambda>`
fn append_messages_batch_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let compression_lock_holder = locals.shared("compression_lock_holder");
        let holder = locals.shared("holder");
        let messages = locals.shared("messages");
        let session_id = locals.shared("session_id");
        let turn_lease_holder = locals.shared("turn_lease_holder");
        let turn_lease_ttl_seconds = locals.shared("turn_lease_ttl_seconds");
        Ok(call(
            world,
            "persistence.sqlite.conversation._store.messages:_append_messages_in_transaction",
            Args::new([holder.get(), conn.clone(), session_id.get(), messages.get()])
                .with("compression_lock_holder", compression_lock_holder.get())
                .with("turn_lease_holder", turn_lease_holder.get())
                .with("turn_lease_ttl_seconds", turn_lease_ttl_seconds.get()),
        )
        .await?)
    })
}

/// `persistence.sqlite.conversation._store.messages:_append_messages_in_transaction`
fn append_messages_in_transaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let conn = locals.take("conn");
        let session_id = locals.shared("session_id");
        let messages = locals.take("messages");
        let compression_lock_holder = locals.take("compression_lock_holder");
        let turn_lease_holder = locals.take("turn_lease_holder");
        let turn_lease_ttl_seconds = locals.take("turn_lease_ttl_seconds");
        call(
            world,
            "persistence.sqlite.conversation._store.messages:_check_transcript_write_guards",
            Args::new([
                holder.get(),
                conn.clone(),
                session_id.get(),
                compression_lock_holder.clone(),
            ])
            .with("turn_lease_holder", turn_lease_holder.clone())
            .with("turn_lease_ttl_seconds", turn_lease_ttl_seconds.clone()),
        )
        .await?;
        let resolve_and_repair_transcript_batch = world.look_up("persistence.sqlite.conversation._store.transcript_repair:resolve_and_repair_transcript_batch").await?;
        let inserted_rows = world.call(&resolve_and_repair_transcript_batch, "__call__", Args::new([conn.clone(), session_id.get(), messages.clone()]).with("encode_content_fn", world.look_up("persistence.sqlite.conversation._store.messages:_encode_content").await?).with("decode_content_fn", world.look_up("persistence.sqlite.conversation._store.messages:_decode_content").await?).with("serialize_message_fn", world.closure("persistence.sqlite.conversation._store.messages:_append_messages_in_transaction.<locals>.<lambda>", &[], append_messages_in_transaction_lambda, vec![Param { name: "msg", kind: "", default: None }, Param { name: "timestamp", kind: "", default: None }], &[("holder", &holder), ("session_id", &session_id)])).with("decode_row_fn", call(world, "persistence.sqlite.conversation._store.messages:partial", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_decoded_repair_row").await?, holder.get()])).await?)).await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.messages:_insert_message_rows",
                Args::new([
                    holder.get(),
                    conn.clone(),
                    session_id.get(),
                    inserted_rows.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        let inserted = part_1;
        let tool_calls_total = part_2;
        let mut each_3 = Each::of(world, &inserted_rows).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let msg = thing_4;
            call(
                world,
                "persistence.sqlite.conversation._store.messages:_new_occurrence_slot",
                Args::new([conn.clone(), item(world, &msg, &text("_row_id")).await?]),
            )
            .await?;
        }
        call(
            world,
            "persistence.sqlite.conversation._store.messages:_bump_session_counters",
            Args::new([
                conn.clone(),
                session_id.get(),
                inserted.clone(),
                tool_calls_total.clone(),
            ])
            .with("unit", Val::Bool(false)),
        )
        .await?;
        Ok(inserted.clone())
    })
}

/// `persistence.sqlite.conversation._store.messages:_append_messages_in_transaction.<locals>.<lambda>`
fn append_messages_in_transaction_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let timestamp = locals.take("timestamp");
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        Ok(call(
            world,
            "persistence.sqlite.conversation._store.messages:_serialized_message_row",
            Args::new([
                holder.get(),
                session_id.get(),
                msg.clone(),
                timestamp.clone(),
            ]),
        )
        .await?)
    })
}

/// `persistence.sqlite.conversation._store.messages:_execute_transcript_write`
fn execute_transcript_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let fn_ = locals.shared("fn");
        let messages = locals.shared("messages");
        let kwargs = locals.take("kwargs");
        let absent = Shared::of(call(world, "builtins:object", Args::default()).await?);
        let pre_state = Shared::of(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &messages.get()).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let m = thing_3;
                all_1.push(call(world, "builtins:tuple", Args::new([list({ let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &world.look_up("persistence.sqlite.conversation._store.messages:_ROW_STATE_KEYS").await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let k = thing_6;
all_4.push(world.call(&m, "get", Args::new([k.clone(), absent.get()])).await?);
}
all_4 })])).await?);
            }
            all_1
        }));
        let restore = Shared::of(world.closure("persistence.sqlite.conversation._store.messages:_execute_transcript_write.<locals>._restore", &[], execute_transcript_write_restore, vec![], &[("_absent", &absent), ("messages", &messages), ("pre_state", &pre_state)]));
        let attempt = world.closure("persistence.sqlite.conversation._store.messages:_execute_transcript_write.<locals>._attempt", &[], execute_transcript_write_attempt, vec![Param { name: "conn", kind: "", default: None }], &[("_restore", &restore), ("fn", &fn_)]);
        let mut done_7 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &holder,
                        "_execute_write",
                        Args::new([attempt.clone()])
                            .all_named(&kwargs, world)
                            .await?,
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:BaseException")?).await? {
                done_7 = block(async {
                    world
                        .call(&restore.get(), "__call__", Args::default())
                        .await?;
                    return Err(error_8.clone());
                })
                .await;
            }
        }
        match done_7? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.messages:_execute_transcript_write.<locals>._restore`
fn execute_transcript_write_restore(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let absent = locals.shared("_absent");
        let messages = locals.shared("messages");
        let pre_state = locals.shared("pre_state");
        let mut key = Val::None;
        let mut value = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:zip",
                Args::new([messages.get(), pre_state.get()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let msg = part_3;
            let state = part_4;
            world
                .call(
                    &msg,
                    "pop",
                    Args::new([
                        world
                            .look_up(
                                "persistence.sqlite.conversation._store.messages:CANONICAL_ROW",
                            )
                            .await?,
                        Val::None,
                    ]),
                )
                .await?;
            let mut each_5 = Each::of(
                world,
                &call(
                    world,
                    "builtins:zip",
                    Args::new([
                        world
                            .look_up(
                                "persistence.sqlite.conversation._store.messages:_ROW_STATE_KEYS",
                            )
                            .await?,
                        state.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let [part_7, part_8] = unpack(world, &thing_6).await?;
                key = part_7;
                value = part_8;
                if is_same(&value, &absent.get()) {
                    world
                        .call(&msg, "pop", Args::new([key.clone(), Val::None]))
                        .await?;
                } else {
                    put_item(world, &msg, &key, value.clone()).await?;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.messages:_execute_transcript_write.<locals>._attempt`
fn execute_transcript_write_attempt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let restore = locals.shared("_restore");
        let fn_ = locals.shared("fn");
        world
            .call(&restore.get(), "__call__", Args::default())
            .await?;
        world
            .call(&fn_.get(), "__call__", Args::new([conn.clone()]))
            .await
    })
}

/// `persistence.sqlite.conversation._store.messages:set_latest_matching_message_display_kind`
fn set_latest_matching_message_display_kind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.shared("session_id");
        let role = locals.shared("role");
        let content = locals.shared("content");
        let display_kind = locals.shared("display_kind");
        let display_metadata = locals.shared("display_metadata");
        if !world.is_true(&session_id.get()).await?
            || !world.is_true(&content.get()).await?
            || !(world.is_true(&display_kind.get()).await?
                || world.is_true(&display_metadata.get()).await?)
        {
            return Ok(Val::Bool(false));
        }
        let do_ = world.closure("persistence.sqlite.conversation._store.messages:set_latest_matching_message_display_kind.<locals>._do", &[], set_latest_matching_message_display_kind_do, vec![Param { name: "conn", kind: "", default: None }], &[("content", &content), ("display_kind", &display_kind), ("display_metadata", &display_metadata), ("role", &role), ("session_id", &session_id)]);
        world
            .call(&holder, "_execute_write", Args::new([do_.clone()]))
            .await
    })
}

/// `persistence.sqlite.conversation._store.messages:set_latest_matching_message_display_kind.<locals>._do`
fn set_latest_matching_message_display_kind_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let content = locals.shared("content");
        let display_kind = locals.shared("display_kind");
        let display_metadata = locals.shared("display_metadata");
        let role = locals.shared("role");
        let session_id = locals.shared("session_id");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id FROM messages WHERE session_id = ? AND role = ? AND content = ? AND active = 1 ORDER BY id DESC LIMIT 1"), Val::tuple([session_id.get(), role.get(), call(world, "persistence.sqlite.conversation._store.messages:_encode_content", Args::new([content.get()])).await?])])).await?, "fetchone", Args::default()).await?;
        if row.is_none() {
            return Ok(Val::Bool(false));
        }
        if world.is_true(&display_kind.get()).await? {
            world.call(&conn, "execute", Args::new([text("UPDATE messages SET display_kind = ?, display_metadata = ? WHERE id = ?"), Val::tuple([call(world, "persistence.sqlite.conversation._store.messages:_scrub_surrogates", Args::new([display_kind.get()])).await?, call(world, "persistence.sqlite.conversation._store.messages:_encode_display_metadata", Args::new([display_metadata.get()])).await?, item(world, &row, &Val::Int(0)).await?])])).await?;
        } else {
            world.call(&conn, "execute", Args::new([text("UPDATE messages SET display_metadata = ? WHERE id = ?"), Val::tuple([call(world, "persistence.sqlite.conversation._store.messages:_encode_display_metadata", Args::new([display_metadata.get()])).await?, item(world, &row, &Val::Int(0)).await?])])).await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.conversation._store.messages:_reaction_list`
fn reaction_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let meta = locals.take("meta");
        let reactions = world
            .call(
                &{
                    let first_1 = meta.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                },
                "get",
                Args::new([world
                    .look_up(
                        "persistence.sqlite.conversation._store.messages:REACTIONS_METADATA_KEY",
                    )
                    .await?]),
            )
            .await?;
        Ok(
            if world
                .is_instance(&reactions, &world.name("builtins:list")?)
                .await?
            {
                list({
                    let mut all_2 = Vec::new();
                    let mut each_3 = Each::of(world, &reactions).await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let r = thing_4;
                        if !(world.is_instance(&r, &world.name("builtins:dict")?).await?) {
                            continue;
                        }
                        all_2.push(r.clone());
                    }
                    all_2
                })
            } else {
                list(vec![])
            },
        )
    })
}

/// `persistence.sqlite.conversation._store.messages:set_message_reaction`
fn set_message_reaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.take("session_id");
        let message_row_id = locals.shared("message_row_id");
        let emoji = locals.shared("emoji");
        let author = locals.shared("author");
        if !world.is_true(&session_id).await? || message_row_id.get().is_none() {
            return Ok(Val::None);
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.messages:_reaction_row_query",
                Args::new([holder.get(), session_id.clone(), message_row_id.get()]),
            )
            .await?,
        )
        .await?;
        let sql = Shared::of(part_1);
        let params = Shared::of(part_2);
        let do_ = world.closure(
            "persistence.sqlite.conversation._store.messages:set_message_reaction.<locals>._do",
            &[],
            set_message_reaction_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("author", &author),
                ("emoji", &emoji),
                ("holder", &holder),
                ("message_row_id", &message_row_id),
                ("params", &params),
                ("sql", &sql),
            ],
        );
        world
            .call(&holder.get(), "_execute_write", Args::new([do_.clone()]))
            .await
    })
}

/// `persistence.sqlite.conversation._store.messages:set_message_reaction.<locals>._do`
fn set_message_reaction_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let author = locals.shared("author");
        let emoji = locals.shared("emoji");
        let holder = locals.shared("holder");
        let message_row_id = locals.shared("message_row_id");
        let params = locals.shared("params");
        let sql = locals.shared("sql");
        let row = world
            .call(
                &world
                    .call(&conn, "execute", Args::new([sql.get(), params.get()]))
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none() {
            return Ok(Val::None);
        }
        let meta = {
            let first_1 = call(
                world,
                "persistence.sqlite.conversation._store.messages:_decode_display_metadata",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let existing = call(
            world,
            "persistence.sqlite.conversation._store.messages:_reaction_list",
            Args::new([holder.get(), meta.clone()]),
        )
        .await?;
        let reactions = list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &existing).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let r = thing_4;
                if !(!equal(
                    world,
                    &world.call(&r, "get", Args::new([text("author")])).await?,
                    &author.get(),
                )
                .await?)
                {
                    continue;
                }
                all_2.push(r.clone());
            }
            all_2
        });
        let previous = {
            let mut found_5 = None;
            let mut each_7 = Each::of(world, &existing).await?;
            'search_6: while let Some(thing_8) = each_7.next(world).await? {
                let r = thing_8;
                if !(equal(
                    world,
                    &world.call(&r, "get", Args::new([text("author")])).await?,
                    &author.get(),
                )
                .await?)
                {
                    continue;
                }
                found_5 = Some(r.clone());
                break 'search_6;
            }
            match found_5 {
                Some(found_5) => found_5,
                None => Val::None,
            }
        };
        if world.is_true(&emoji.get()).await?
            && (previous.is_none()
                || (!equal(
                    world,
                    &world
                        .call(&previous, "get", Args::new([text("emoji")]))
                        .await?,
                    &emoji.get(),
                )
                .await?))
        {
            world
                .call(
                    &reactions,
                    "append",
                    Args::new([{
                        let new_9 = NewDict::default();
                        new_9.put(
                            text("emoji"),
                            call(
                                world,
                                "persistence.sqlite.conversation._store.messages:_scrub_surrogates",
                                Args::new([emoji.get()]),
                            )
                            .await?,
                        );
                        new_9.put(text("author"), author.get());
                        new_9.put(text("at"), call(world, "time:time", Args::default()).await?);
                        new_9.done()
                    }]),
                )
                .await?;
        }
        if world.is_true(&reactions).await? {
            let new_10 = reactions.clone();
            put_item(
                world,
                &meta,
                &world
                    .look_up(
                        "persistence.sqlite.conversation._store.messages:REACTIONS_METADATA_KEY",
                    )
                    .await?,
                new_10,
            )
            .await?;
        } else {
            world.call(&meta, "pop", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:REACTIONS_METADATA_KEY").await?, Val::None])).await?;
        }
        world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_SET_DISPLAY_META_SQL").await?, Val::tuple([if world.is_true(&meta).await? { call(world, "persistence.sqlite.conversation._store.messages:_encode_display_metadata", Args::new([meta.clone()])).await? } else { Val::None }, message_row_id.get()])])).await?;
        Ok(reactions.clone())
    })
}

/// `persistence.sqlite.conversation._store.messages:_reaction_row_query`
fn reaction_row_query(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let message_row_id = locals.take("message_row_id");
        let lineage = call(
            world,
            "persistence.sqlite.conversation._store.messages:_resume_lineage_ids",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        Ok(Val::tuple([
            world
                .call(
                    &world
                        .look_up(
                            "persistence.sqlite.conversation._store.messages:_DISPLAY_META_ROW_SQL",
                        )
                        .await?,
                    "format",
                    Args::default().with(
                        "ids",
                        call(
                            world,
                            "persistence.sqlite.conversation._store.messages:_placeholders",
                            Args::new([lineage.clone()]),
                        )
                        .await?,
                    ),
                )
                .await?,
            Val::tuple({
                let mut all_1 = Vec::new();
                all_1.push(message_row_id.clone());
                all_1.extend(world.items(&lineage).await?);
                all_1
            }),
        ]))
    })
}

/// `persistence.sqlite.conversation._store.messages:take_unseen_reactions`
fn take_unseen_reactions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let author = locals.shared("author");
        if !world.is_true(&session_id).await? {
            return Ok(list(vec![]));
        }
        let lineage = Shared::of(
            call(
                world,
                "persistence.sqlite.conversation._store.messages:_resume_lineage_ids",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?,
        );
        let do_ = world.closure(
            "persistence.sqlite.conversation._store.messages:take_unseen_reactions.<locals>._do",
            &[],
            take_unseen_reactions_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[("author", &author), ("lineage", &lineage)],
        );
        world
            .call(&holder, "_execute_write", Args::new([do_.clone()]))
            .await
    })
}

/// `persistence.sqlite.conversation._store.messages:take_unseen_reactions.<locals>._do`
fn take_unseen_reactions_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let author = locals.shared("author");
        let lineage = locals.shared("lineage");
        let pending = list(vec![]);
        let mut reaction = Val::None;
        let mut content = Val::None;
        let mut each_1 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("SELECT id, role, content, display_metadata FROM messages WHERE session_id IN (");
shown_3 += &shown(world, &call(world, "persistence.sqlite.conversation._store.messages:_placeholders", Args::new([lineage.get()])).await?, ' ', "").await?;
shown_3.push_str(")");
shown_3 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.messages:_DISPLAY_ACTIVE_CLAUSE").await?, ' ', "").await?;
shown_3.push_str(" AND ");
shown_3 += &shown(world, &call(world, "persistence.sqlite.conversation._store.messages:_sql_json_extract", Args::new([text("display_metadata"), op(world, Op::Add, &text("$."), &world.look_up("persistence.sqlite.conversation._store.messages:REACTIONS_METADATA_KEY").await?).await?])).await?, ' ', "").await?;
shown_3.push_str(" IS NOT NULL ORDER BY id");
Val::from(shown_3) }, call(world, "builtins:tuple", Args::new([lineage.get()])).await?])).await?, "fetchall", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            let meta = call(
                world,
                "persistence.sqlite.conversation._store.messages:_decode_display_metadata",
                Args::new([item(world, &row, &text("display_metadata")).await?]),
            )
            .await?;
            let reactions = if world.is_true(&meta).await? {
                world.call(&meta, "get", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:REACTIONS_METADATA_KEY").await?])).await?
            } else {
                Val::None
            };
            if !(world
                .is_instance(&reactions, &world.name("builtins:list")?)
                .await?)
            {
                continue;
            }
            let mut changed = Val::Bool(false);
            let mut each_4 = Each::of(world, &reactions).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                reaction = thing_5;
                if !(world
                    .is_instance(&reaction, &world.name("builtins:dict")?)
                    .await?)
                    || (!equal(
                        world,
                        &world
                            .call(&reaction, "get", Args::new([text("author")]))
                            .await?,
                        &author.get(),
                    )
                    .await?)
                    || world
                        .is_true(
                            &world
                                .call(&reaction, "get", Args::new([text("seen")]))
                                .await?,
                        )
                        .await?
                {
                    continue;
                }
                put_item(world, &reaction, &text("seen"), Val::Bool(true)).await?;
                changed = Val::Bool(true);
                content = call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_decode_content",
                    Args::new([item(world, &row, &text("content")).await?]),
                )
                .await?;
                world
                    .call(
                        &pending,
                        "append",
                        Args::new([{
                            let new_6 = NewDict::default();
                            new_6.put(text("row_id"), item(world, &row, &text("id")).await?);
                            new_6.put(text("role"), item(world, &row, &text("role")).await?);
                            new_6.put(text("emoji"), {
                                let first_7 = world
                                    .call(&reaction, "get", Args::new([text("emoji")]))
                                    .await?;
                                if world.is_true(&first_7).await? {
                                    first_7
                                } else {
                                    text("")
                                }
                            });
                            new_6.put(
                                text("text"),
                                if world
                                    .is_instance(&content, &world.name("builtins:str")?)
                                    .await?
                                {
                                    content.clone()
                                } else {
                                    text("")
                                },
                            );
                            new_6.done()
                        }]),
                    )
                    .await?;
            }
            if world.is_true(&changed).await? {
                world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_SET_DISPLAY_META_SQL").await?, Val::tuple([call(world, "persistence.sqlite.conversation._store.messages:_encode_display_metadata", Args::new([meta.clone()])).await?, item(world, &row, &text("id")).await?])])).await?;
            }
        }
        Ok(pending.clone())
    })
}

/// `persistence.sqlite.conversation._store.messages:latest_message_row_id`
fn latest_message_row_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let role = locals.take("role");
        let offset = locals.take("offset");
        let require_text = locals.take("require_text");
        if !world.is_true(&session_id).await?
            || (!contains(
                world,
                &set(world, vec![text("user"), text("assistant")]).await?,
                &role,
            )
            .await?)
            || (ordered(world, &offset, &Val::Int(0), std::cmp::Ordering::is_lt).await?)
        {
            return Ok(Val::None);
        }
        let text_filter = if world.is_true(&require_text).await? {
            text("AND content IS NOT NULL AND TRIM(content) != '' ")
        } else {
            text("")
        };
        let row = world.call(&holder, "_read_one", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT id FROM messages WHERE session_id = ? AND role = ? AND active = 1 ");
shown_1 += &shown(world, &text_filter, ' ', "").await?;
shown_1.push_str("ORDER BY id DESC LIMIT 1 OFFSET ?");
Val::from(shown_1) }, Val::tuple([session_id.clone(), role.clone(), call(world, "builtins:int", Args::new([offset.clone()])).await?])])).await?;
        Ok(if world.is_true(&row).await? {
            item(world, &row, &Val::Int(0)).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation._store.messages:latest_conversation_role`
fn latest_conversation_role(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let row = world.call(&holder, "_read_one", Args::new([text("SELECT role FROM messages WHERE session_id = ? AND active = 1 AND role NOT IN ('session_meta', 'system') ORDER BY id DESC LIMIT 1"), Val::tuple([session_id.clone()])])).await?;
        Ok(if world.is_true(&row).await? {
            item(world, &row, &Val::Int(0)).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation._store.messages:get_message_role`
fn get_message_role(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let row_id = locals.take("row_id");
        if !world.is_true(&session_id).await? {
            return Ok(Val::None);
        }
        let row = world
            .call(
                &holder,
                "_read_one",
                Args::new([
                    text(
                        "SELECT role FROM messages WHERE id = ? AND session_id = ? AND active = 1",
                    ),
                    Val::tuple([
                        call(world, "builtins:int", Args::new([row_id.clone()])).await?,
                        session_id.clone(),
                    ]),
                ]),
            )
            .await?;
        Ok(if world.is_true(&row).await? {
            item(world, &row, &Val::Int(0)).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation._store.messages:_insert_message_rows`
fn insert_message_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let messages = locals.take("messages");
        let originals = locals.take("originals");
        let prune_checkpoints = locals.take("prune_checkpoints");
        let mut now_ts = call(world, "time:time", Args::default()).await?;
        let value_1 = Val::Int(0);
        let mut inserted = value_1.clone();
        let mut tool_calls_total = value_1.clone();
        let batch_tool_index = NewDict::default().done();
        let mut each_2 = Each::of(world, &messages).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let msg = thing_3;
            let role = world
                .call(&msg, "get", Args::new([text("role"), text("unknown")]))
                .await?;
            let tool_calls = call(
                world,
                "persistence.sqlite.conversation._store.messages:_parse_tool_calls",
                Args::new([world
                    .call(&msg, "get", Args::new([text("tool_calls")]))
                    .await?]),
            )
            .await?;
            let message_timestamp = call(
                world,
                "persistence.sqlite.conversation._store.messages:_coerce_timestamp",
                Args::new([
                    world
                        .call(&msg, "get", Args::new([text("timestamp")]))
                        .await?,
                    now_ts.clone(),
                ]),
            )
            .await?;
            call(
                world,
                "persistence.sqlite.conversation._store.messages:stamp_message_uid",
                Args::new([msg.clone()]),
            )
            .await?;
            call(
                world,
                "persistence.sqlite.conversation._store.messages:_stamp_tool_call_uids",
                Args::new([msg.clone(), tool_calls.clone(), batch_tool_index.clone()]),
            )
            .await?;
            let stored = if world.is_true(&originals).await? {
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages:durable_copy",
                    Args::new([msg.clone(), originals.clone(), message_timestamp.clone()]),
                )
                .await?
            } else {
                msg.clone()
            };
            let cur = world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_INSERT_MESSAGE_SQL").await?, call(world, "persistence.sqlite.conversation._store.messages:_message_row_params", Args::new([holder.clone(), session_id.clone(), role.clone(), stored.clone(), tool_calls.clone(), message_timestamp.clone()]).with("keep_reasoning", Val::Bool(equal(world, &role, &text("assistant")).await?))).await?])).await?;
            put_item(world, &msg, &text("timestamp"), message_timestamp.clone()).await?;
            if !world.get(&cur, "lastrowid").await?.is_none() {
                put_item(
                    world,
                    &msg,
                    &text("_row_id"),
                    world.get(&cur, "lastrowid").await?,
                )
                .await?;
            }
            inserted = change(world, Op::Add, &inserted, &Val::Int(1)).await?;
            tool_calls_total = change(
                world,
                Op::Add,
                &tool_calls_total,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_tool_calls_count",
                    Args::new([tool_calls.clone()]),
                )
                .await?,
            )
            .await?;
            now_ts = op(
                world,
                Op::Add,
                &call(
                    world,
                    "builtins:max",
                    Args::new([now_ts.clone(), message_timestamp.clone()]),
                )
                .await?,
                &world
                    .look_up("persistence.sqlite.conversation._store.messages:_TIMESTAMP_EPS")
                    .await?,
            )
            .await?;
        }
        if world.is_true(&prune_checkpoints).await? {
            call(
                world,
                "persistence.sqlite.conversation._store.messages:_prune_shadowed_checkpoints",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    messages.clone(),
                ]),
            )
            .await?;
        }
        let stamp_inserted_row_snapshots = world.look_up("persistence.sqlite.conversation._store.transcript_repair:stamp_inserted_row_snapshots").await?;
        world
            .call(
                &stamp_inserted_row_snapshots,
                "__call__",
                Args::new([conn.clone(), session_id.clone(), messages.clone()]),
            )
            .await?;
        Ok(Val::tuple([inserted.clone(), tool_calls_total.clone()]))
    })
}

/// `persistence.sqlite.conversation._store.messages:_prune_shadowed_checkpoints`
fn prune_shadowed_checkpoints(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let live_messages = locals.take("live_messages");
        let carrier = call(
            world,
            "persistence.sqlite.conversation._store.messages:_newest_checkpoint_carrier",
            Args::new([live_messages.clone(), text("codex_reasoning_items")]),
        )
        .await?;
        if (ordered(world, &carrier, &Val::Int(0), std::cmp::Ordering::is_ge).await?)
            && world
                .is_instance(
                    &world
                        .call(
                            &item(world, &live_messages, &carrier).await?,
                            "get",
                            Args::new([text("_row_id")]),
                        )
                        .await?,
                    &world.name("builtins:int")?,
                )
                .await?
        {
            call(
                world,
                "persistence.sqlite.conversation._store.messages:_drop_shadowed_checkpoint_rows",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    item(
                        world,
                        &item(world, &live_messages, &carrier).await?,
                        &text("_row_id"),
                    )
                    .await?,
                ]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.messages:_drop_shadowed_checkpoint_rows`
fn drop_shadowed_checkpoint_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let carrier_row_id = locals.take("carrier_row_id");
        let mut rewritten = Val::Int(0);
        let mut each_1 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_SHADOWED_CHECKPOINT_ROWS_SQL").await?, Val::tuple([session_id.clone(), carrier_row_id.clone()])])).await?, "fetchall", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let row_id = part_3;
            let raw = part_4;
            let items = call(
                world,
                "persistence.sqlite.conversation._store.messages:_json_or",
                Args::new([
                    raw.clone(),
                    Val::None,
                    text("Ignoring malformed codex_reasoning_items on message row"),
                ]),
            )
            .await?;
            let kept = call(
                world,
                "persistence.sqlite.conversation._store.messages:without_checkpoints",
                Args::new([items.clone()]),
            )
            .await?;
            if kept.is_none() {
                continue;
            }
            world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_SET_CODEX_REASONING_SQL").await?, Val::tuple([call(world, "persistence.sqlite.conversation._store.messages:_reasoning_json_text", Args::new([kept.clone()])).await?, row_id.clone()])])).await?;
            rewritten = change(world, Op::Add, &rewritten, &Val::Int(1)).await?;
        }
        Ok(rewritten.clone())
    })
}

/// `persistence.sqlite.conversation._store.messages:replace_messages`
fn replace_messages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let messages = locals.shared("messages");
        let active_only = locals.shared("active_only");
        let archive_dropped = locals.shared("archive_dropped");
        let reject_active_turn_lease = locals.shared("reject_active_turn_lease");
        let do_ = world.closure(
            "persistence.sqlite.conversation._store.messages:replace_messages.<locals>._do",
            &[],
            replace_messages_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("active_only", &active_only),
                ("archive_dropped", &archive_dropped),
                ("holder", &holder),
                ("messages", &messages),
                ("reject_active_turn_lease", &reject_active_turn_lease),
                ("session_id", &session_id),
            ],
        );
        call(
            world,
            "persistence.sqlite.conversation._store.messages:_execute_transcript_write",
            Args::new([holder.get(), do_.clone(), messages.get()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.messages:replace_messages.<locals>._do`
fn replace_messages_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let active_only = locals.shared("active_only");
        let archive_dropped = locals.shared("archive_dropped");
        let holder = locals.shared("holder");
        let messages = locals.shared("messages");
        let reject_active_turn_lease = locals.shared("reject_active_turn_lease");
        let session_id = locals.shared("session_id");
        call(
            world,
            "persistence.sqlite.conversation._store.messages:replace_messages_in_transaction",
            Args::new([holder.get(), conn.clone(), session_id.get(), messages.get()])
                .with("active_only", active_only.get())
                .with("archive_dropped", archive_dropped.get())
                .with("reject_active_turn_lease", reject_active_turn_lease.get()),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.messages:clear_messages`
fn clear_messages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.shared("session_id");
        let do_ = world.closure(
            "persistence.sqlite.conversation._store.messages:clear_messages.<locals>._do",
            &[],
            clear_messages_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[("session_id", &session_id)],
        );
        world
            .call(&holder, "_execute_write", Args::new([do_.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.messages:clear_messages.<locals>._do`
fn clear_messages_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.shared("session_id");
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("DELETE FROM messages WHERE session_id = ?"),
                    Val::tuple([session_id.get()]),
                ]),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    world
                        .look_up(
                            "persistence.sqlite.conversation._store.messages:_RESET_COUNTERS_SQL",
                        )
                        .await?,
                    Val::tuple([session_id.get()]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.messages:replace_messages_in_transaction`
fn replace_messages_in_transaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let messages = locals.take("messages");
        let active_only = locals.take("active_only");
        let archive_dropped = locals.take("archive_dropped");
        let reject_active_turn_lease = locals.take("reject_active_turn_lease");
        let expected_active_ids = locals.take("expected_active_ids");
        let compressionsessionclosederror = world
            .look_up("persistence.sqlite._state.errors:CompressionSessionClosedError")
            .await?;
        if world.is_true(&reject_active_turn_lease).await? {
call(world, "persistence.sqlite.conversation._store.messages:_check_transcript_write_guards", Args::new([holder.clone(), conn.clone(), session_id.clone(), Val::None]).with("reject_active_turn_lease", Val::Bool(true)).with("reject_active_compression_lock", Val::Bool(true))).await?;
} else if world.is_true(&call(world, "persistence.sqlite.conversation._store.messages:_ended_by_compression", Args::new([world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_ENDED_ROW_SQL").await?, Val::tuple([session_id.clone()])])).await?, "fetchone", Args::default()).await?])).await?).await? {
return Err(raised(world, &world.call(&compressionsessionclosederror, "__call__", Args::new([session_id.clone()])).await?).await);
}
        if !expected_active_ids.is_none() && (!equal(world, &list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_ACTIVE_IDS_SQL").await?, Val::tuple([session_id.clone()])])).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let row = thing_3;
all_1.push(call(world, "builtins:int", Args::new([item(world, &row, &Val::Int(0)).await?])).await?);
}
all_1 }), &expected_active_ids).await?) {
return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([text("active transcript changed before the rewrite could be persisted")])).await?).await);
}
        let links = if world.is_true(&active_only).await? || world.is_true(&archive_dropped).await?
        {
            call(
                world,
                "persistence.sqlite.conversation._store.messages:snapshot_display_links",
                Args::new([conn.clone(), session_id.clone()]),
            )
            .await?
        } else {
            NewDict::default().done()
        };
        let value_4 = Val::Int(0);
        let mut kept = value_4.clone();
        let mut kept_tool_calls = value_4.clone();
        if world.is_true(&archive_dropped).await? {
            let live = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_LIVE_IDENTITY_SQL").await?, Val::tuple([session_id.clone(), op(world, Op::Add, &call(world, "builtins:len", Args::new([messages.clone()])).await?, &Val::Int(1)).await?])])).await?, "fetchall", Args::default()).await?;
            kept = call(
                world,
                "persistence.sqlite.conversation._store.messages:_stamp_kept_live_prefix",
                Args::new([holder.clone(), live.clone(), messages.clone()]),
            )
            .await?;
            kept_tool_calls = call(
                world,
                "builtins:sum",
                Args::new([list({
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(
                        world,
                        &item(
                            world,
                            &live,
                            &slice(world, Val::None, kept.clone(), Val::None).await?,
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let row = thing_7;
                        all_5.push(
                            call(
                                world,
                                "persistence.sqlite.conversation._store.messages:_tool_calls_len",
                                Args::new([item(world, &row, &Val::Int(4)).await?])
                                    .with("scalar", Val::Int(1)),
                            )
                            .await?,
                        );
                    }
                    all_5
                })]),
            )
            .await?;
            if ordered(
                world,
                &kept,
                &call(world, "builtins:len", Args::new([live.clone()])).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                world.call(&conn, "execute", Args::new([text("UPDATE messages SET active = 0 WHERE session_id = ? AND active = 1 AND id >= ?"), Val::tuple([session_id.clone(), item(world, &item(world, &live, &kept).await?, &Val::Int(0)).await?])])).await?;
            }
        } else {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        {
                            let mut shown_8 = String::new();
                            shown_8.push_str("DELETE FROM messages WHERE session_id = ?");
                            shown_8 += &shown(
                                world,
                                &if world.is_true(&active_only).await? {
                                    text(" AND active = 1")
                                } else {
                                    text("")
                                },
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_8)
                        },
                        Val::tuple([session_id.clone()]),
                    ]),
                )
                .await?;
        }
        let [part_9, part_10] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.messages:_insert_message_rows",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    item(
                        world,
                        &messages,
                        &slice(world, kept.clone(), Val::None, Val::None).await?,
                    )
                    .await?,
                ]),
            )
            .await?,
        )
        .await?;
        let inserted = part_9;
        let inserted_tool_calls = part_10;
        let mut each_11 = Each::of(
            world,
            &item(
                world,
                &messages,
                &slice(world, kept.clone(), Val::None, Val::None).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_12) = each_11.next(world).await? {
            let msg = thing_12;
            call(
                world,
                "persistence.sqlite.conversation._store.messages:_new_occurrence_slot",
                Args::new([conn.clone(), item(world, &msg, &text("_row_id")).await?]),
            )
            .await?;
        }
        call(
            world,
            "persistence.sqlite.conversation._store.messages:link_legacy_display_copies",
            Args::new([
                conn.clone(),
                session_id.clone(),
                Val::tuple([links.clone(), list(vec![])]),
            ]),
        )
        .await?;
        world.call(&conn, "execute", Args::new([{ let mut shown_13 = String::new();
shown_13 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.messages:_SET_COUNTERS_SQL").await?, ' ', "").await?;
shown_13.push_str(" WHERE id = ?");
Val::from(shown_13) }, Val::tuple([op(world, Op::Add, &kept, &inserted).await?, op(world, Op::Add, &kept_tool_calls, &inserted_tool_calls).await?, session_id.clone()])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.messages:_row_identity`
fn row_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let role = locals.take("role");
        let content = locals.take("content");
        let tool_call_id = locals.take("tool_call_id");
        let tool_calls = locals.take("tool_calls");
        Ok(Val::tuple([
            role.clone(),
            call(
                world,
                "persistence.sqlite.conversation._store.messages:_encode_content",
                Args::new([call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_loaded_view_content",
                    Args::new([role.clone(), content.clone()]),
                )
                .await?]),
            )
            .await?,
            tool_call_id.clone(),
            if world.is_true(&tool_calls).await? {
                call(world, "json:dumps", Args::new([tool_calls.clone()])).await?
            } else {
                Val::None
            },
        ]))
    })
}

/// `persistence.sqlite.conversation._store.messages:_stamp_kept_live_prefix`
fn stamp_kept_live_prefix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let live = locals.take("live");
        let messages = locals.take("messages");
        let mut kept = Val::Int(0);
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:zip",
                Args::new([live.clone(), messages.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let row = part_3;
            let msg = part_4;
            let role = world
                .call(&msg, "get", Args::new([text("role"), text("unknown")]))
                .await?;
            if (!equal(world, &item(world, &row, &Val::Int(1)).await?, &role).await?)
                || (!equal(
                    world,
                    &item(world, &row, &Val::Int(3)).await?,
                    &world
                        .call(&msg, "get", Args::new([text("tool_call_id")]))
                        .await?,
                )
                .await?)
            {
                break;
            }
            let identity = call(
                world,
                "persistence.sqlite.conversation._store.messages:_row_identity",
                Args::new([
                    role.clone(),
                    world
                        .call(&msg, "get", Args::new([text("content")]))
                        .await?,
                    world
                        .call(&msg, "get", Args::new([text("tool_call_id")]))
                        .await?,
                    call(
                        world,
                        "persistence.sqlite.conversation._store.messages:_parse_tool_calls",
                        Args::new([world
                            .call(&msg, "get", Args::new([text("tool_calls")]))
                            .await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
            if !equal(
                world,
                &identity,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_row_identity",
                    Args::new([
                        item(world, &row, &Val::Int(1)).await?,
                        call(
                            world,
                            "persistence.sqlite.conversation._store.messages:_decode_content",
                            Args::new([item(world, &row, &Val::Int(2)).await?]),
                        )
                        .await?,
                        item(world, &row, &Val::Int(3)).await?,
                        call(
                            world,
                            "persistence.sqlite.conversation._store.messages:_parse_tool_calls",
                            Args::new([item(world, &row, &Val::Int(4)).await?]),
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await?
            {
                break;
            }
            put_item(
                world,
                &msg,
                &text("_row_id"),
                item(world, &row, &Val::Int(0)).await?,
            )
            .await?;
            if world
                .is_true(&item(world, &row, &Val::Int(5)).await?)
                .await?
            {
                let new_5 = item(world, &row, &Val::Int(5)).await?;
                put_item(
                    world,
                    &msg,
                    &world
                        .look_up("persistence.sqlite.conversation._store.messages:MESSAGE_UID")
                        .await?,
                    new_5,
                )
                .await?;
            }
            kept = change(world, Op::Add, &kept, &Val::Int(1)).await?;
        }
        Ok(kept.clone())
    })
}

/// `persistence.sqlite.conversation._store.messages:_loaded_view_content`
fn loaded_view_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let role = locals.take("role");
        let content = locals.take("content");
        if (contains(
            world,
            &set(world, vec![text("user"), text("assistant")]).await?,
            &role,
        )
        .await?)
            && world
                .is_instance(&content, &world.name("builtins:str")?)
                .await?
        {
            return world
                .call(
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.messages:sanitize_context",
                        Args::new([content.clone()]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await;
        }
        Ok(content.clone())
    })
}

/// `persistence.sqlite.conversation._store.messages:get_active_message_watermark`
fn get_active_message_watermark(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        if !world.is_true(&session_id).await? {
            return Ok(Val::Int(0));
        }
        let row = world.call(&holder, "_read_one", Args::new([text("SELECT COALESCE(MAX(id), 0) FROM messages WHERE session_id = ? AND active = 1"), Val::tuple([session_id.clone()])])).await?;
        Ok(if !row.is_none() {
            call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::Int(0)
        })
    })
}

/// `persistence.sqlite.conversation._store.messages:_tail_rows_after_watermark`
fn tail_rows_after_watermark(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sql = locals.take("sql");
        let params = locals.take("params");
        let rows = world
            .call(
                &world
                    .call(&conn, "execute", Args::new([sql.clone(), params.clone()]))
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await?;
        Ok(Val::tuple([
            list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &rows).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let r = thing_3;
                    all_1.push(
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &r, &text("id")).await?]),
                        )
                        .await?,
                    );
                }
                all_1
            }),
            call(
                world,
                "builtins:sum",
                Args::new([list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(world, &rows).await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let r = thing_6;
                        all_4.push(
                            call(
                                world,
                                "persistence.sqlite.conversation._store.messages:_tool_calls_len",
                                Args::new([item(world, &r, &text("tool_calls")).await?]),
                            )
                            .await?,
                        );
                    }
                    all_4
                })]),
            )
            .await?,
        ]))
    })
}

/// `persistence.sqlite.conversation._store.messages:_clone_message_rows`
fn clone_message_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let tail_ids = locals.take("tail_ids");
        let session_id = locals.take("session_id");
        let retarget = Val::Bool(!session_id.is_none());
        let skip = op(
            world,
            Op::Add,
            &Val::tuple([
                text("id"),
                text("active"),
                text("compacted"),
                text("display_order"),
            ]),
            &if world.is_true(&retarget).await? {
                Val::tuple([text("session_id")])
            } else {
                Val::tuple([])
            },
        )
        .await?;
        let col_list = world
            .call(
                &text(", "),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.conversation._store.messages:_message_column_names",
                            Args::new([holder.clone(), conn.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let c = thing_3;
                        if !(!contains(world, &skip, &c).await?) {
                            continue;
                        }
                        all_1.push(c.clone());
                    }
                    all_1
                })]),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    {
                        let mut shown_4 = String::new();
                        shown_4.push_str("INSERT INTO messages (");
                        shown_4 += &shown(world, &col_list, ' ', "").await?;
                        shown_4.push_str(", ");
                        shown_4 += &shown(
                            world,
                            &if world.is_true(&retarget).await? {
                                text("session_id, ")
                            } else {
                                text("")
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        shown_4.push_str("active, compacted) SELECT ");
                        shown_4 += &shown(world, &col_list, ' ', "").await?;
                        shown_4.push_str(", ");
                        shown_4 += &shown(
                            world,
                            &if world.is_true(&retarget).await? {
                                text("?, ")
                            } else {
                                text("")
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        shown_4.push_str("1, 0 FROM messages WHERE id IN (");
                        shown_4 += &shown(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.conversation._store.messages:_placeholders",
                                Args::new([tail_ids.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_4.push_str(") ORDER BY id");
                        Val::from(shown_4)
                    },
                    if world.is_true(&retarget).await? {
                        list({
                            let mut all_5 = Vec::new();
                            all_5.push(session_id.clone());
                            all_5.extend(world.items(&tail_ids).await?);
                            all_5
                        })
                    } else {
                        tail_ids.clone()
                    },
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.messages:_archive_named_rows`
fn archive_named_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let compacted_messages = locals.take("compacted_messages");
        let covered = locals.take("covered");
        let tail_count = locals.take("tail_count");
        let carried_messages = locals.take("carried_messages");
        let patched_model_config = locals.take("patched_model_config");
        let patch = locals.take("patch");
        let merged_away = locals.take("merged_away");
        let originals = locals.take("originals");
        let legacy = locals.take("legacy");
        let replacements = locals.take("replacements");
        let carried_tail_ids = world
            .look_up("persistence.sqlite.conversation._store.coverage:_carried_tail_ids")
            .await?;
        let carried_tail_slots = world
            .look_up("persistence.sqlite.conversation._store.coverage:_carried_tail_slots")
            .await?;
        let resolve_carried_row_ids = world
            .look_up("persistence.sqlite.conversation._store.coverage:_resolve_carried_row_ids")
            .await?;
        let tail_originals = world
            .look_up("persistence.sqlite.conversation._store.coverage:_tail_originals")
            .await?;
        let active_ids = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_ACTIVE_IDS_SQL").await?, Val::tuple([session_id.clone()])])).await?, "fetchall", Args::default()).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &row, &text("id")).await?]),
                    )
                    .await?,
                );
            }
            all_1
        });
        let covered_set = call(world, "builtins:set", Args::new([covered.clone()])).await?;
        let carried_ids = world
            .call(
                &resolve_carried_row_ids,
                "__call__",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    {
                        let first_4 = carried_messages.clone();
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            list(vec![])
                        }
                    },
                    compacted_messages.clone(),
                ]),
            )
            .await?;
        world
            .call(&covered_set, "update", Args::new([carried_ids.clone()]))
            .await?;
        let unseen = list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &active_ids).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let row_id = thing_7;
                if !(!contains(world, &covered_set, &row_id).await?) {
                    continue;
                }
                all_5.push(row_id.clone());
            }
            all_5
        });
        let covered_active = list({
            let mut all_8 = Vec::new();
            let mut each_9 = Each::of(world, &active_ids).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let row_id = thing_10;
                if !(contains(world, &covered_set, &row_id).await?) {
                    continue;
                }
                all_8.push(row_id.clone());
            }
            all_8
        });
        let [part_11, part_12] = unpack(
            world,
            &world
                .call(
                    &carried_tail_ids,
                    "__call__",
                    Args::new([
                        holder.clone(),
                        conn.clone(),
                        unseen.clone(),
                        compacted_messages.clone(),
                    ]),
                )
                .await?,
        )
        .await?;
        let carried_unseen = part_11;
        let weak_claims = part_12;
        let clone_ids = list({
            let mut all_13 = Vec::new();
            let mut each_14 = Each::of(world, &unseen).await?;
            while let Some(thing_15) = each_14.next(world).await? {
                let row_id = thing_15;
                if !(!contains(world, &carried_unseen, &row_id).await?) {
                    continue;
                }
                all_13.push(row_id.clone());
            }
            all_13
        });
        let tail_below = op(
            world,
            Op::Sub,
            &tail_count,
            &world
                .call(
                    &carried_tail_slots,
                    "__call__",
                    Args::new([
                        carried_unseen.clone(),
                        call(
                            world,
                            "builtins:len",
                            Args::new([compacted_messages.clone()]),
                        )
                        .await?,
                        tail_count.clone(),
                    ]),
                )
                .await?,
        )
        .await?;
        let mut rewind_ids = call(world, "builtins:list", Args::new([carried_ids.clone()])).await?;
        if ordered(world, &tail_below, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
            rewind_ids = change(
                world,
                Op::Add,
                &rewind_ids,
                &world
                    .call(
                        &tail_originals,
                        "__call__",
                        Args::new([
                            covered_active.clone(),
                            tail_below.clone(),
                            merged_away.clone(),
                        ]),
                    )
                    .await?,
            )
            .await?;
        }
        rewind_ids = change(
            world,
            Op::Add,
            &rewind_ids,
            &list({
                let mut all_16 = Vec::new();
                let mut each_17 = Each::of(world, &unseen).await?;
                while let Some(thing_18) = each_17.next(world).await? {
                    let row_id = thing_18;
                    if !(!contains(world, &weak_claims, &row_id).await?) {
                        continue;
                    }
                    all_16.push(row_id.clone());
                }
                all_16
            }),
        )
        .await?;
        rewind_ids = call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([rewind_ids.clone()]),
                )
                .await?]),
        )
        .await?;
        let last_summarised_ts = call(
            world,
            "persistence.sqlite.conversation._store.messages:_max_active_timestamp",
            Args::new([conn.clone(), session_id.clone(), rewind_ids.clone()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.messages:_carry_uid_timestamps",
            Args::new([
                holder.clone(),
                conn.clone(),
                session_id.clone(),
                compacted_messages.clone(),
            ])
            .with("exclude_ids", clone_ids.clone())
            .with("replacements", replacements.clone()),
        )
        .await?;
        if world.is_true(&rewind_ids).await? {
            let placeholders = call(
                world,
                "persistence.sqlite.conversation._store.messages:_placeholders",
                Args::new([rewind_ids.clone()]),
            )
            .await?;
            world.call(&conn, "execute", Args::new([{ let mut shown_19 = String::new();
shown_19.push_str("UPDATE messages SET active = 0, compacted = 0 WHERE session_id = ? AND id IN (");
shown_19 += &shown(world, &placeholders, ' ', "").await?;
shown_19.push_str(")");
Val::from(shown_19) }, list({ let mut all_20 = Vec::new();
all_20.push(session_id.clone());
all_20.extend(world.items(&rewind_ids).await?);
all_20 })])).await?;
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    world
                        .look_up(
                            "persistence.sqlite.conversation._store.messages:_ARCHIVE_ACTIVE_SQL",
                        )
                        .await?,
                    Val::tuple([session_id.clone()]),
                ]),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.messages:_stamp_compaction_summary_timestamps",
            Args::new([
                compacted_messages.clone(),
                last_summarised_ts.clone(),
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_min_timestamp",
                    Args::new([conn.clone(), clone_ids.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        let [part_21, part_22] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.messages:_insert_message_rows",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    compacted_messages.clone(),
                ])
                .with("originals", originals.clone()),
            )
            .await?,
        )
        .await?;
        let mut inserted = part_21;
        let mut tool_calls_total = part_22;
        if world.is_true(&clone_ids).await? {
            let [part_24, part_25] = unpack(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_tail_rows_after_watermark",
                    Args::new([
                        holder.clone(),
                        conn.clone(),
                        {
                            let mut shown_23 = String::new();
                            shown_23.push_str("SELECT id, tool_calls FROM messages WHERE id IN (");
                            shown_23 += &shown(
                                world,
                                &call(
                                    world,
                                    "persistence.sqlite.conversation._store.messages:_placeholders",
                                    Args::new([clone_ids.clone()]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_23.push_str(") ORDER BY id");
                            Val::from(shown_23)
                        },
                        call(world, "builtins:tuple", Args::new([clone_ids.clone()])).await?,
                    ]),
                )
                .await?,
            )
            .await?;
            let _ids = part_24;
            let unseen_tool_calls = part_25;
            call(
                world,
                "persistence.sqlite.conversation._store.messages:_clone_message_rows",
                Args::new([holder.clone(), conn.clone(), clone_ids.clone()]),
            )
            .await?;
            inserted = change(
                world,
                Op::Add,
                &inserted,
                &call(world, "builtins:len", Args::new([clone_ids.clone()])).await?,
            )
            .await?;
            tool_calls_total =
                change(world, Op::Add, &tool_calls_total, &unseen_tool_calls).await?;
        }
        call(
            world,
            "persistence.sqlite.conversation._store.messages:_reconcile_display_orders",
            Args::new([holder.clone(), conn.clone(), session_id.clone()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.messages:link_legacy_display_copies",
            Args::new([conn.clone(), session_id.clone(), legacy.clone()]),
        )
        .await?;
        world.call(&conn, "execute", Args::new([{ let mut shown_26 = String::new();
shown_26 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.messages:_SET_COUNTERS_SQL").await?, ' ', "").await?;
shown_26 += &shown(world, &if world.is_true(&patch).await? { text(", model_config = ?") } else { text("") }, ' ', "").await?;
shown_26.push_str(" WHERE id = ?");
Val::from(shown_26) }, Val::tuple({ let mut all_27 = Vec::new();
all_27.push(inserted.clone());
all_27.push(tool_calls_total.clone());
all_27.extend(world.items(&if world.is_true(&patch).await? { Val::tuple([patched_model_config.clone()]) } else { Val::tuple([]) }).await?);
all_27.push(session_id.clone());
all_27 })])).await?;
        Ok(inserted.clone())
    })
}

/// `persistence.sqlite.conversation._store.messages:archive_and_compact`
fn archive_and_compact(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let compacted_messages = locals.shared("compacted_messages");
        let model_config_patch = locals.shared("model_config_patch");
        let watermark = locals.shared("watermark");
        let lock_holder = locals.shared("lock_holder");
        let tail_count = locals.shared("tail_count");
        let carried_messages = locals.shared("carried_messages");
        let covered_ids = locals.shared("covered_ids");
        let unresolved_held = locals.shared("unresolved_held");
        let held_for_cas = locals.shared("held_for_cas");
        call(world, "persistence.sqlite.conversation._store.messages:_execute_transcript_write", Args::new([holder.get(), world.closure("persistence.sqlite.conversation._store.messages:archive_and_compact.<locals>.<lambda>", &[], archive_and_compact_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("carried_messages", &carried_messages), ("compacted_messages", &compacted_messages), ("covered_ids", &covered_ids), ("held_for_cas", &held_for_cas), ("holder", &holder), ("lock_holder", &lock_holder), ("model_config_patch", &model_config_patch), ("session_id", &session_id), ("tail_count", &tail_count), ("unresolved_held", &unresolved_held), ("watermark", &watermark)]), compacted_messages.get()])).await
    })
}

/// `persistence.sqlite.conversation._store.messages:archive_and_compact.<locals>.<lambda>`
fn archive_and_compact_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let carried_messages = locals.shared("carried_messages");
        let compacted_messages = locals.shared("compacted_messages");
        let covered_ids = locals.shared("covered_ids");
        let held_for_cas = locals.shared("held_for_cas");
        let holder = locals.shared("holder");
        let lock_holder = locals.shared("lock_holder");
        let model_config_patch = locals.shared("model_config_patch");
        let session_id = locals.shared("session_id");
        let tail_count = locals.shared("tail_count");
        let unresolved_held = locals.shared("unresolved_held");
        let watermark = locals.shared("watermark");
        Ok(call(
            world,
            "persistence.sqlite.conversation._store.messages:_archive_and_compact_on_conn",
            Args::new([
                holder.get(),
                conn.clone(),
                session_id.get(),
                compacted_messages.get(),
            ])
            .with("model_config_patch", model_config_patch.get())
            .with("watermark", watermark.get())
            .with("lock_holder", lock_holder.get())
            .with("tail_count", tail_count.get())
            .with("carried_messages", carried_messages.get())
            .with("covered_ids", covered_ids.get())
            .with("unresolved_held", unresolved_held.get())
            .with("held_for_cas", held_for_cas.get()),
        )
        .await?)
    })
}

/// `persistence.sqlite.conversation._store.messages:_archive_and_compact_on_conn`
fn archive_and_compact_on_conn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let compacted_messages = locals.take("compacted_messages");
        let model_config_patch = locals.take("model_config_patch");
        let watermark = locals.take("watermark");
        let lock_holder = locals.take("lock_holder");
        let tail_count = locals.take("tail_count");
        let carried_messages = locals.take("carried_messages");
        let covered_ids = locals.take("covered_ids");
        let unresolved_held = locals.take("unresolved_held");
        let held_for_cas = locals.take("held_for_cas");
        let sessioncompressioninprogresserror = world
            .look_up("persistence.sqlite._state.errors:SessionCompressionInProgressError")
            .await?;
        let carried_tail_ids = world
            .look_up("persistence.sqlite.conversation._store.coverage:_carried_tail_ids")
            .await?;
        let carried_tail_slots = world
            .look_up("persistence.sqlite.conversation._store.coverage:_carried_tail_slots")
            .await?;
        let proved_coverage = world
            .look_up("persistence.sqlite.conversation._store.coverage:_proved_coverage")
            .await?;
        let resolve_carried_row_ids = world
            .look_up("persistence.sqlite.conversation._store.coverage:_resolve_carried_row_ids")
            .await?;
        let uncounted_merged_rows = world
            .look_up("persistence.sqlite.conversation._store.coverage:_uncounted_merged_rows")
            .await?;
        let refuse_stale_replacements = world
            .look_up("persistence.sqlite.conversation._store.coverage:refuse_stale_replacements")
            .await?;
        let held_row_mismatches = world
            .look_up("persistence.sqlite.conversation._store.prune_rewrite:held_row_mismatches")
            .await?;
        let merge_model_config_json = world
            .look_up("persistence.sqlite.conversation._store.sessions:_merge_model_config_json")
            .await?;
        if !lock_holder.is_none() {
            let lock_row = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_COMPRESSION_LOCK_ROW_SQL").await?, Val::tuple([session_id.clone()])])).await?, "fetchone", Args::default()).await?;
            if lock_row.is_none()
                || (!equal(
                    world,
                    &item(world, &lock_row, &text("holder")).await?,
                    &lock_holder,
                )
                .await?)
                || (ordered(
                    world,
                    &call(
                        world,
                        "builtins:float",
                        Args::new([item(world, &lock_row, &text("expires_at")).await?]),
                    )
                    .await?,
                    &call(world, "time:time", Args::default()).await?,
                    std::cmp::Ordering::is_le,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &world
                        .call(
                            &sessioncompressioninprogresserror,
                            "__call__",
                            Args::new([{
                                let mut shown_1 = String::new();
                                shown_1.push_str("Compression lease for ");
                                shown_1 += &shown(world, &session_id, 'r', "").await?;
                                shown_1.push_str(
                                    " lost before commit; refusing to publish a stale compaction",
                                );
                                Val::from(shown_1)
                            }]),
                        )
                        .await?,
                )
                .await);
            }
        }
        let patch = Val::Bool(!model_config_patch.is_none());
        let patched_model_config = if world.is_true(&patch).await? {
            world
                .call(
                    &merge_model_config_json,
                    "__call__",
                    Args::new([
                        holder.clone(),
                        conn.clone(),
                        session_id.clone(),
                        model_config_patch.clone(),
                    ])
                    .with("on_missing", text("raise")),
                )
                .await?
        } else {
            Val::None
        };
        if world.is_true(&held_for_cas).await? {
            let mismatches = call(
                world,
                "persistence.sqlite.conversation._store.messages:partial",
                Args::new([held_row_mismatches.clone(), holder.clone()]),
            )
            .await?;
            if world
                .is_true(&call(world, "builtins:callable", Args::new([mismatches.clone()])).await?)
                .await?
                && world
                    .is_true(
                        &world
                            .call(
                                &mismatches,
                                "__call__",
                                Args::new([conn.clone(), session_id.clone(), held_for_cas.clone()]),
                            )
                            .await?,
                    )
                    .await?
            {
                let heldrowrewrittenerror = world
                    .look_up("persistence.sqlite._state.errors:HeldRowRewrittenError")
                    .await?;
                return Err(raised(
                    world,
                    &world
                        .call(
                            &heldrowrewrittenerror,
                            "__call__",
                            Args::new([{
                                let mut shown_2 = String::new();
                                shown_2.push_str("a held row of session ");
                                shown_2 += &shown(world, &session_id, ' ', "").await?;
                                shown_2.push_str(" was rewritten in place before the commit");
                                Val::from(shown_2)
                            }]),
                        )
                        .await?,
                )
                .await);
            }
        }
        let replacements = world
            .call(
                &refuse_stale_replacements,
                "__call__",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    list({
                        let mut all_3 = Vec::new();
                        all_3.extend(world.items(&compacted_messages).await?);
                        all_3.extend(
                            world
                                .items(&{
                                    let first_4 = held_for_cas.clone();
                                    if world.is_true(&first_4).await? {
                                        first_4
                                    } else {
                                        Val::tuple([])
                                    }
                                })
                                .await?,
                        );
                        all_3.extend(
                            world
                                .items(&{
                                    let first_5 = carried_messages.clone();
                                    if world.is_true(&first_5).await? {
                                        first_5
                                    } else {
                                        Val::tuple([])
                                    }
                                })
                                .await?,
                        );
                        all_3
                    }),
                ]),
            )
            .await?;
        let proved = world
            .call(
                &proved_coverage,
                "__call__",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    covered_ids.clone(),
                    unresolved_held.clone(),
                    watermark.clone(),
                ]),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.messages:recover_legacy_carry_uids",
            Args::new([
                holder.clone(),
                conn.clone(),
                session_id.clone(),
                compacted_messages.clone(),
                watermark.clone(),
            ]),
        )
        .await?;
        let legacy = call(
            world,
            "persistence.sqlite.conversation._store.messages:legacy_display_copies",
            Args::new([
                holder.clone(),
                conn.clone(),
                session_id.clone(),
                compacted_messages.clone(),
                watermark.clone(),
                if world.is_true(&proved).await? {
                    call(
                        world,
                        "builtins:set",
                        Args::new([item(world, &proved, &Val::Int(0)).await?]),
                    )
                    .await?
                } else {
                    Val::None
                },
            ]),
        )
        .await?;
        let originals = call(
            world,
            "persistence.sqlite.conversation._store.messages:carried_text",
            Args::new([conn.clone(), session_id.clone(), compacted_messages.clone()]),
        )
        .await?;
        if !proved.is_none() {
            return call(
                world,
                "persistence.sqlite.conversation._store.messages:_archive_named_rows",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    compacted_messages.clone(),
                    item(world, &proved, &Val::Int(0)).await?,
                ])
                .with("tail_count", tail_count.clone())
                .with("carried_messages", carried_messages.clone())
                .with("patched_model_config", patched_model_config.clone())
                .with("patch", patch.clone())
                .with("merged_away", item(world, &proved, &Val::Int(1)).await?)
                .with("originals", originals.clone())
                .with("legacy", legacy.clone())
                .with("replacements", replacements.clone()),
            )
            .await;
        }
        let tail_ids = if watermark.is_none() {
            list(vec![])
        } else {
            list({
                let mut all_6 = Vec::new();
                let mut each_7 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT id FROM messages WHERE session_id = ? AND active = 1 AND id > ? ORDER BY id"), Val::tuple([session_id.clone(), call(world, "builtins:int", Args::new([watermark.clone()])).await?])])).await?, "fetchall", Args::default()).await?).await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let row = thing_8;
                    all_6.push(
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &row, &text("id")).await?]),
                        )
                        .await?,
                    );
                }
                all_6
            })
        };
        let [part_9, part_10] = unpack(
            world,
            &world
                .call(
                    &carried_tail_ids,
                    "__call__",
                    Args::new([
                        holder.clone(),
                        conn.clone(),
                        tail_ids.clone(),
                        compacted_messages.clone(),
                    ]),
                )
                .await?,
        )
        .await?;
        let carried_tail = part_9;
        let weak_claims = part_10;
        let clone_ids = list({
            let mut all_11 = Vec::new();
            let mut each_12 = Each::of(world, &tail_ids).await?;
            while let Some(thing_13) = each_12.next(world).await? {
                let row_id = thing_13;
                if !(!contains(world, &carried_tail, &row_id).await?) {
                    continue;
                }
                all_11.push(row_id.clone());
            }
            all_11
        });
        let [part_15, part_16] = unpack(
            world,
            &if !world.is_true(&clone_ids).await? {
                Val::tuple([list(vec![]), Val::Int(0)])
            } else {
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_tail_rows_after_watermark",
                    Args::new([
                        holder.clone(),
                        conn.clone(),
                        {
                            let mut shown_14 = String::new();
                            shown_14.push_str("SELECT id, tool_calls FROM messages WHERE id IN (");
                            shown_14 += &shown(
                                world,
                                &call(
                                    world,
                                    "persistence.sqlite.conversation._store.messages:_placeholders",
                                    Args::new([clone_ids.clone()]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_14.push_str(") ORDER BY id");
                            Val::from(shown_14)
                        },
                        call(world, "builtins:tuple", Args::new([clone_ids.clone()])).await?,
                    ]),
                )
                .await?
            },
        )
        .await?;
        let _ids = part_15;
        let tail_tool_calls = part_16;
        let tail_below = op(
            world,
            Op::Sub,
            &tail_count,
            &world
                .call(
                    &carried_tail_slots,
                    "__call__",
                    Args::new([
                        carried_tail.clone(),
                        call(
                            world,
                            "builtins:len",
                            Args::new([compacted_messages.clone()]),
                        )
                        .await?,
                        tail_count.clone(),
                    ]),
                )
                .await?,
        )
        .await?;
        let mut rewind_ids = world
            .call(
                &resolve_carried_row_ids,
                "__call__",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    {
                        let first_17 = carried_messages.clone();
                        if world.is_true(&first_17).await? {
                            first_17
                        } else {
                            list(vec![])
                        }
                    },
                    compacted_messages.clone(),
                ]),
            )
            .await?;
        if ordered(world, &tail_below, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
            let bound = Val::Bool(!watermark.is_none());
            rewind_ids = change(world, Op::Add, &rewind_ids, &list({ let mut all_18 = Vec::new();
let mut each_19 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_21 = String::new();
shown_21.push_str("SELECT id FROM messages WHERE session_id = ? AND active = 1");
shown_21 += &shown(world, &if world.is_true(&bound).await? { text(" AND id <= ?") } else { text("") }, ' ', "").await?;
shown_21.push_str(" ORDER BY id DESC LIMIT ?");
Val::from(shown_21) }, Val::tuple({ let mut all_22 = Vec::new();
all_22.push(session_id.clone());
all_22.extend(world.items(&if world.is_true(&bound).await? { Val::tuple([call(world, "builtins:int", Args::new([watermark.clone()])).await?]) } else { Val::tuple([]) }).await?);
all_22.push(op(world, Op::Add, &call(world, "builtins:int", Args::new([tail_below.clone()])).await?, &world.call(&uncounted_merged_rows, "__call__", Args::new([item(world, &compacted_messages, &slice(world, negative(world, &call(world, "builtins:int", Args::new([tail_count.clone()])).await?).await?, Val::None, Val::None).await?).await?])).await?).await?);
all_22 })])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_20) = each_19.next(world).await? {
let row = thing_20;
all_18.push(call(world, "builtins:int", Args::new([item(world, &row, &text("id")).await?])).await?);
}
all_18 })).await?;
        }
        rewind_ids = change(
            world,
            Op::Add,
            &rewind_ids,
            &list({
                let mut all_23 = Vec::new();
                let mut each_24 = Each::of(world, &tail_ids).await?;
                while let Some(thing_25) = each_24.next(world).await? {
                    let row_id = thing_25;
                    if !(!contains(world, &weak_claims, &row_id).await?) {
                        continue;
                    }
                    all_23.push(row_id.clone());
                }
                all_23
            }),
        )
        .await?;
        rewind_ids = call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([rewind_ids.clone()]),
                )
                .await?]),
        )
        .await?;
        let last_summarised_ts = call(
            world,
            "persistence.sqlite.conversation._store.messages:_max_active_timestamp",
            Args::new([conn.clone(), session_id.clone(), rewind_ids.clone()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.messages:_carry_uid_timestamps",
            Args::new([
                holder.clone(),
                conn.clone(),
                session_id.clone(),
                compacted_messages.clone(),
            ])
            .with("exclude_ids", clone_ids.clone())
            .with("replacements", replacements.clone()),
        )
        .await?;
        if world.is_true(&rewind_ids).await? {
            let placeholders = call(
                world,
                "persistence.sqlite.conversation._store.messages:_placeholders",
                Args::new([rewind_ids.clone()]),
            )
            .await?;
            world.call(&conn, "execute", Args::new([{ let mut shown_26 = String::new();
shown_26.push_str("UPDATE messages SET active = 0, compacted = 0 WHERE session_id = ? AND id IN (");
shown_26 += &shown(world, &placeholders, ' ', "").await?;
shown_26.push_str(")");
Val::from(shown_26) }, list({ let mut all_27 = Vec::new();
all_27.push(session_id.clone());
all_27.extend(world.items(&rewind_ids).await?);
all_27 })])).await?;
            world.call(&conn, "execute", Args::new([{ let mut shown_28 = String::new();
shown_28 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.messages:_ARCHIVE_ACTIVE_SQL").await?, ' ', "").await?;
shown_28.push_str(" AND id NOT IN (");
shown_28 += &shown(world, &placeholders, ' ', "").await?;
shown_28.push_str(")");
Val::from(shown_28) }, list({ let mut all_29 = Vec::new();
all_29.push(session_id.clone());
all_29.extend(world.items(&rewind_ids).await?);
all_29 })])).await?;
        } else {
            world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_ARCHIVE_ACTIVE_SQL").await?, Val::tuple([session_id.clone()])])).await?;
        }
        call(
            world,
            "persistence.sqlite.conversation._store.messages:_stamp_compaction_summary_timestamps",
            Args::new([
                compacted_messages.clone(),
                last_summarised_ts.clone(),
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_min_timestamp",
                    Args::new([conn.clone(), clone_ids.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        let [part_30, part_31] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.messages:_insert_message_rows",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    compacted_messages.clone(),
                ])
                .with("originals", originals.clone()),
            )
            .await?,
        )
        .await?;
        let mut inserted = part_30;
        let mut tool_calls_total = part_31;
        if world.is_true(&clone_ids).await? {
            call(
                world,
                "persistence.sqlite.conversation._store.messages:_clone_message_rows",
                Args::new([holder.clone(), conn.clone(), clone_ids.clone()]),
            )
            .await?;
            inserted = change(
                world,
                Op::Add,
                &inserted,
                &call(world, "builtins:len", Args::new([clone_ids.clone()])).await?,
            )
            .await?;
            tool_calls_total = change(world, Op::Add, &tool_calls_total, &tail_tool_calls).await?;
        }
        call(
            world,
            "persistence.sqlite.conversation._store.messages:_reconcile_display_orders",
            Args::new([holder.clone(), conn.clone(), session_id.clone()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.messages:link_legacy_display_copies",
            Args::new([conn.clone(), session_id.clone(), legacy.clone()]),
        )
        .await?;
        world.call(&conn, "execute", Args::new([{ let mut shown_32 = String::new();
shown_32 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.messages:_SET_COUNTERS_SQL").await?, ' ', "").await?;
shown_32 += &shown(world, &if world.is_true(&patch).await? { text(", model_config = ?") } else { text("") }, ' ', "").await?;
shown_32.push_str(" WHERE id = ?");
Val::from(shown_32) }, Val::tuple({ let mut all_33 = Vec::new();
all_33.push(inserted.clone());
all_33.push(tool_calls_total.clone());
all_33.extend(world.items(&if world.is_true(&patch).await? { Val::tuple([patched_model_config.clone()]) } else { Val::tuple([]) }).await?);
all_33.push(session_id.clone());
all_33 })])).await?;
        Ok(inserted.clone())
    })
}

/// `persistence.sqlite.conversation._store.messages:_message_column_names`
fn message_column_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let mut cached = call(
            world,
            "builtins:getattr",
            Args::new([holder.clone(), text("_message_columns_cache"), Val::None]),
        )
        .await?;
        if !world.is_true(&cached).await? {
            cached = list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([text("PRAGMA table_info(messages)")]),
                                )
                                .await?,
                            "fetchall",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let r = thing_3;
                    all_1.push(item(world, &r, &Val::Int(1)).await?);
                }
                all_1
            });
            world
                .set(&holder, "_message_columns_cache", cached.clone())
                .await?;
        }
        Ok(cached.clone())
    })
}

/// `persistence.sqlite.conversation._store.messages:set_user_message_content`
fn set_user_message_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let row_id = locals.take("row_id");
        let content = locals.take("content");
        let display_metadata = locals.take("display_metadata");
        if !world.is_true(&session_id).await?
            || world
                .is_instance(&row_id, &world.name("builtins:bool")?)
                .await?
            || !(world
                .is_instance(&row_id, &world.name("builtins:int")?)
                .await?)
            || (ordered(world, &row_id, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Ok(Val::Int(0));
        }
        if display_metadata.is_none() {
            return world.call(&holder, "_write_rowcount", Args::new([text("UPDATE messages SET content = ? WHERE id = ? AND session_id = ? AND role = 'user' AND active = 1"), Val::tuple([call(world, "persistence.sqlite.conversation._store.messages:_encode_content", Args::new([content.clone()])).await?, row_id.clone(), session_id.clone()])])).await;
        }
        world.call(&holder, "_write_rowcount", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("UPDATE messages SET content = ?, api_content = NULL, display_metadata = ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.messages:_MERGE_DISPLAY_META").await?, ' ', "").await?;
shown_1.push_str(" WHERE id = ? AND session_id = ? AND role = 'user' AND active = 1");
Val::from(shown_1) }, Val::tuple([call(world, "persistence.sqlite.conversation._store.messages:_encode_content", Args::new([content.clone()])).await?, call(world, "persistence.sqlite.conversation._store.messages:_encode_display_metadata", Args::new([display_metadata.clone()])).await?, row_id.clone(), session_id.clone()])])).await
    })
}

/// `persistence.sqlite.conversation._store.messages:deactivate_message`
fn deactivate_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let row_id = locals.take("row_id");
        if !world.is_true(&session_id).await?
            || world
                .is_instance(&row_id, &world.name("builtins:bool")?)
                .await?
            || !(world
                .is_instance(&row_id, &world.name("builtins:int")?)
                .await?)
            || (ordered(world, &row_id, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Ok(Val::Int(0));
        }
        world
            .call(
                &holder,
                "_write_rowcount",
                Args::new([
                    text("UPDATE messages SET active = 0 WHERE id = ? AND session_id = ?"),
                    Val::tuple([row_id.clone(), session_id.clone()]),
                ]),
            )
            .await
    })
}

/// `persistence.sqlite.conversation._store.messages:resolve_active_row_id`
fn resolve_active_row_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let row_id = locals.take("row_id");
        if !world.is_true(&session_id).await?
            || world
                .is_instance(&row_id, &world.name("builtins:bool")?)
                .await?
            || !(world
                .is_instance(&row_id, &world.name("builtins:int")?)
                .await?)
            || (ordered(world, &row_id, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Ok(Val::None);
        }
        let origin = world
            .call(
                &holder,
                "_read_one",
                Args::new([
                    text("SELECT active FROM messages WHERE id = ? AND session_id = ?"),
                    Val::tuple([row_id.clone(), session_id.clone()]),
                ]),
            )
            .await?;
        if origin.is_none() {
            return Ok(Val::None);
        }
        if world
            .is_true(&item(world, &origin, &Val::Int(0)).await?)
            .await?
        {
            return Ok(row_id.clone());
        }
        let clones = world.call(&holder, "_read_all", Args::new([text("SELECT c.id FROM messages c JOIN messages o ON o.id = ? WHERE c.session_id = ? AND c.active = 1 AND c.id > o.id AND c.role = o.role AND c.content IS o.content AND c.timestamp = o.timestamp"), Val::tuple([row_id.clone(), session_id.clone()])])).await?;
        Ok(
            if equal(
                world,
                &call(world, "builtins:len", Args::new([clones.clone()])).await?,
                &Val::Int(1),
            )
            .await?
            {
                call(
                    world,
                    "builtins:int",
                    Args::new([item(
                        world,
                        &item(world, &clones, &Val::Int(0)).await?,
                        &Val::Int(0),
                    )
                    .await?]),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.conversation._store.messages:deactivate_messages_by_display_kind`
fn deactivate_messages_by_display_kind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let display_kind = locals.take("display_kind");
        if !world.is_true(&session_id).await? || !world.is_true(&display_kind).await? {
            return Ok(Val::Int(0));
        }
        world.call(&holder, "_write_rowcount", Args::new([text("UPDATE messages SET active = 0 WHERE session_id = ? AND display_kind = ? AND active = 1"), Val::tuple([session_id.clone(), call(world, "persistence.sqlite.conversation._store.messages:_scrub_surrogates", Args::new([display_kind.clone()])).await?])])).await
    })
}

/// `persistence.sqlite.conversation._store.messages:_display_dedupe_key`
fn display_dedupe_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let mut dedupe_content = item(world, &row, &text("content")).await?;
        let mut steer = Val::None;
        if (equal(world, &item(world, &row, &text("role")).await?, &text("user")).await?) && (equal(world, &item(world, &row, &text("display_kind")).await?, &world.look_up("persistence.sqlite.conversation._store.messages:STEER_DISPLAY_KIND").await?).await?) && world.is_true(&{ steer = call(world, "persistence.sqlite.conversation._store.messages:sidecar_steer_text", Args::new([{ let new_1 = NewDict::default();
new_1.put(text("role"), text("user"));
new_1.put(text("content"), call(world, "persistence.sqlite.conversation._store.messages:_decode_content", Args::new([item(world, &row, &text("content")).await?])).await?);
new_1.put(text("display_kind"), item(world, &row, &text("display_kind")).await?);
new_1.put(text("api_content"), item(world, &row, &text("api_content")).await?);
new_1.done() }])).await?; steer.clone() }).await? {
dedupe_content = call(world, "persistence.sqlite.conversation._store.messages:_encode_content", Args::new([steer.clone()])).await?;
} else if equal(world, &item(world, &row, &text("role")).await?, &text("user")).await? {
let [part_3, part_4] = unpack(world, &call(world, "persistence.sqlite.conversation._store.messages:split_user_originated_turn", Args::new([{ let new_2 = NewDict::default();
new_2.put(text("role"), text("user"));
new_2.put(text("content"), call(world, "persistence.sqlite.conversation._store.messages:_decode_content", Args::new([item(world, &row, &text("content")).await?])).await?);
new_2.put(text("display_kind"), item(world, &row, &text("display_kind")).await?);
new_2.put(text("display_metadata"), call(world, "persistence.sqlite.conversation._store.messages:_decode_display_metadata", Args::new([item(world, &row, &text("display_metadata")).await?])).await?);
new_2.done() }])).await?).await?;
let handoff = part_3;
let live_view = part_4;
if !handoff.is_none() && !live_view.is_none() {
dedupe_content = call(world, "persistence.sqlite.conversation._store.messages:_encode_content", Args::new([world.call(&live_view, "get", Args::new([text("content")])).await?])).await?;
}
}
        Ok({
            let first_5 = call(
                world,
                "persistence.sqlite.conversation._store.messages:_stable_tool_key",
                Args::new([row.clone()]),
            )
            .await?;
            if world.is_true(&first_5).await? {
                first_5
            } else {
                Val::tuple([
                    item(world, &row, &text("role")).await?,
                    dedupe_content.clone(),
                    item(world, &row, &text("timestamp")).await?,
                    item(world, &row, &text("tool_call_id")).await?,
                    item(world, &row, &text("tool_calls")).await?,
                    item(world, &row, &text("tool_name")).await?,
                ])
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.messages:_is_model_only_row`
fn is_model_only_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        call(world, "builtins:bool", Args::new([world.call(&{ let first_1 = call(world, "persistence.sqlite.conversation._store.messages:_decode_display_metadata", Args::new([item(world, &row, &text("display_metadata")).await?])).await?;
if world.is_true(&first_1).await? { first_1 } else { NewDict::default().done() } }, "get", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:MODEL_ONLY_DISPLAY_METADATA_KEY").await?])).await?])).await
    })
}

/// `persistence.sqlite.conversation._store.messages:_display_identity`
fn display_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        world
            .call(
                &call(
                    world,
                    "hashlib:sha256",
                    Args::new([world
                        .call(
                            &call(world, "builtins:repr", Args::new([key.clone()])).await?,
                            "encode",
                            Args::new([text("utf-8"), text("surrogatepass")]),
                        )
                        .await?]),
                )
                .await?,
                "digest",
                Args::default(),
            )
            .await
    })
}

/// `persistence.sqlite.conversation._store.messages:_restated_uids`
fn restated_uids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        if world
            .is_true(&item(world, &row, &text("_compressed_summary")).await?)
            .await?
        {
            let carrier = {
                let new_1 = NewDict::default();
                new_1.put(text("role"), item(world, &row, &text("role")).await?);
                new_1.put(
                    text("content"),
                    call(
                        world,
                        "persistence.sqlite.conversation._store.messages:_decode_content",
                        Args::new([item(world, &row, &text("content")).await?]),
                    )
                    .await?,
                );
                new_1.put(world.look_up("persistence.sqlite.conversation._store.messages:COMPRESSED_SUMMARY_METADATA_KEY").await?, Val::Bool(true));
                new_1.done()
            };
            return Ok(if world.is_true(&call(world, "persistence.sqlite.conversation._store.messages:restates_inflight_request", Args::new([carrier.clone()])).await?).await? { call(world, "builtins:tuple", Args::new([call(world, "persistence.sqlite.conversation._store.messages:_uid_list", Args::new([item(world, &row, &text("absorbed_message_uids")).await?])).await?])).await? } else { Val::tuple([]) });
        }
        let [part_2, part_3] = unpack(
            world,
            &Val::tuple([
                item(world, &row, &text("content")).await?,
                item(world, &row, &text("display_metadata")).await?,
            ]),
        )
        .await?;
        let raw = part_2;
        let metadata = part_3;
        if (!equal(world, &item(world, &row, &text("role")).await?, &text("user")).await?) || !((world.is_instance(&raw, &world.name("builtins:str")?).await? && (contains(world, &item(world, &raw, &slice(world, Val::None, world.look_up("persistence.sqlite.conversation._store.messages:_REPLAY_FRAME_SCAN").await?, Val::None).await?).await?, &world.look_up("persistence.sqlite.conversation._store.messages:_REPLAY_FRAME_GATE").await?).await?)) || (world.is_true(&metadata).await? && (contains(world, &metadata, &world.look_up("persistence.sqlite.conversation._store.messages:INFLIGHT_TASK_RESTATEMENT").await?).await?))) {
return Ok(Val::tuple([]));
}
        let restated = call(
            world,
            "persistence.sqlite.conversation._store.messages:restates_inflight_request",
            Args::new([{
                let new_4 = NewDict::default();
                new_4.put(text("role"), text("user"));
                new_4.put(
                    text("content"),
                    call(
                        world,
                        "persistence.sqlite.conversation._store.messages:_decode_content",
                        Args::new([raw.clone()]),
                    )
                    .await?,
                );
                new_4.put(
                    text("display_metadata"),
                    call(
                        world,
                        "persistence.sqlite.conversation._store.messages:_decode_display_metadata",
                        Args::new([metadata.clone()]),
                    )
                    .await?,
                );
                new_4.done()
            }]),
        )
        .await?;
        Ok(if world.is_true(&restated).await? {
            Val::tuple([item(world, &row, &text("message_uid")).await?])
        } else {
            Val::tuple([])
        })
    })
}

/// `persistence.sqlite.conversation._store.messages:_fold_summary_carrier`
fn fold_summary_carrier(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let key = locals.take("key");
        let first_by_uid = locals.take("first_by_uid");
        let uid = item(world, &row, &text("message_uid")).await?;
        if !world.is_true(&uid).await? {
            return Ok(key.clone());
        }
        let restated = world
            .iterator(&list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.messages:_restated_uids",
                        Args::new([row.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let u = thing_3;
                    if !(contains(world, &first_by_uid, &u).await?) {
                        continue;
                    }
                    all_1.push(item(world, &first_by_uid, &u).await?);
                }
                all_1
            }))
            .await?;
        let mut folded = Val::None;
        if !{
            folded = call(
                world,
                "builtins:next",
                Args::new([restated.clone(), Val::None]),
            )
            .await?;
            folded.clone()
        }
        .is_none()
        {
            return Ok(folded.clone());
        }
        if world
            .is_true(&item(world, &row, &text("_compressed_summary")).await?)
            .await?
        {
            return world
                .call(&first_by_uid, "get", Args::new([uid.clone(), key.clone()]))
                .await;
        }
        world
            .call(
                &first_by_uid,
                "setdefault",
                Args::new([uid.clone(), key.clone()]),
            )
            .await?;
        Ok(key.clone())
    })
}

/// `persistence.sqlite.conversation._store.messages:_dedupe_display_generations`
fn dedupe_display_generations(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let mut rows = locals.take("rows");
        let mut drop_removed = locals.take("drop_removed");
        let first_ids = locals.take("first_ids");
        let sort_positions = locals.take("sort_positions");
        let members = locals.take("members");
        let seen = NewDict::default().done();
        let first_id = NewDict::default().done();
        let uid_key = NewDict::default().done();
        let removed = NewDict::default().done();
        let identities = NewDict::default().done();
        let mut removed_ts = call(world, "builtins:set", Args::default()).await?;
        let removed_first = NewDict::default().done();
        rows = if world
            .is_instance(&rows, &world.name("builtins:list")?)
            .await?
        {
            rows.clone()
        } else {
            call(world, "builtins:list", Args::new([rows.clone()])).await?
        };
        let later_copies = call(
            world,
            "persistence.sqlite.conversation._store.messages:later_copy_ids",
            Args::new([holder.clone(), rows.clone()]).with("display", drop_removed.clone()),
        )
        .await?;
        let uid_groups = call(
            world,
            "persistence.sqlite.conversation._store.messages:UidGroups",
            Args::new([rows.clone(), later_copies.clone()]),
        )
        .await?;
        if world.is_true(&drop_removed).await? {
            removed_ts = set(world, {
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &rows).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let row_2 = thing_3;
                    if !(!(world
                        .is_true(&item(world, &row_2, &text("active")).await?)
                        .await?)
                        && !(world
                            .is_true(&item(world, &row_2, &text("compacted")).await?)
                            .await?))
                    {
                        continue;
                    }
                    all_1.push(item(world, &row_2, &text("timestamp")).await?);
                }
                all_1
            })
            .await?;
            drop_removed = call(world, "builtins:bool", Args::new([removed_ts.clone()])).await?;
        }
        let mut gone = Val::None;
        let mut stored = Val::None;
        let mut hashed = Val::None;
        let mut legacy = Val::None;
        let mut copy = Val::None;
        let mut each_4 = Each::of(world, &rows).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let row = thing_5;
            let [part_6, part_7] = unpack(world, &Val::tuple([Val::None, Val::None])).await?;
            let mut copies = part_6;
            let mut key = part_7;
            if world.is_true(&drop_removed).await? {
                gone = Val::Bool(
                    !(world
                        .is_true(&item(world, &row, &text("active")).await?)
                        .await?)
                        && !(world
                            .is_true(&item(world, &row, &text("compacted")).await?)
                            .await?),
                );
                stored = if world.is_true(&gone).await? && (!equal(world, &item(world, &row, &text("display_kind")).await?, &world.look_up("persistence.sqlite.conversation._store.messages:STEER_DISPLAY_KIND").await?).await?) { item(world, &row, &text("display_identity")).await? } else { Val::None };
                key = if world.is_true(&stored).await? {
                    Val::None
                } else {
                    call(
                        world,
                        "persistence.sqlite.conversation._store.messages:_display_dedupe_key",
                        Args::new([holder.clone(), row.clone()]),
                    )
                    .await?
                };
                hashed = {
                    let first_8 = stored.clone();
                    if world.is_true(&first_8).await? {
                        first_8
                    } else {
                        if !key.is_none()
                            && (world.is_true(&gone).await?
                                || (contains(
                                    world,
                                    &removed_ts,
                                    &item(world, &row, &text("timestamp")).await?,
                                )
                                .await?))
                        {
                            call(
                                world,
                                "persistence.sqlite.conversation._store.messages:_display_identity",
                                Args::new([key.clone()]),
                            )
                            .await?
                        } else {
                            Val::None
                        }
                    }
                };
                legacy = {
                    let first_10 = hashed.clone();
                    if world.is_true(&first_10).await? {
                        {
                            let first_9 = world.get(&uid_groups, "lineage").await?;
                            if world.is_true(&first_9).await? {
                                first_9
                            } else {
                                Val::Bool(
                                    !(world
                                        .is_true(&item(world, &row, &text("message_uid")).await?)
                                        .await?),
                                )
                            }
                        }
                    } else {
                        first_10
                    }
                };
                copies = list({
                    let mut all_11 = Vec::new();
                    all_11.extend(
                        world
                            .items(&if world.is_true(&legacy).await? {
                                Val::tuple([hashed.clone()])
                            } else {
                                Val::tuple([])
                            })
                            .await?,
                    );
                    all_11.extend(world.items(&world.iterator(&list({ let mut all_12 = Vec::new();
let mut each_13 = Each::of(world, &Val::tuple({ let mut all_15 = Vec::new();
all_15.push(item(world, &row, &text("message_uid")).await?);
all_15.extend(world.items(&call(world, "persistence.sqlite.conversation._store.messages:_uid_list", Args::new([item(world, &row, &text("absorbed_message_uids")).await?])).await?).await?);
all_15 })).await?;
while let Some(thing_14) = each_13.next(world).await? {
let uid = thing_14;
if !world.is_true(&uid).await? { continue; }
all_12.push(Val::tuple([text("uid"), uid.clone()]));
}
all_12 })).await?).await?);
                    all_11
                });
                world
                    .call(
                        &removed,
                        "update",
                        Args::new([world
                            .call(
                                &world.name("builtins:dict")?,
                                "fromkeys",
                                Args::new([copies.clone(), gone.clone()]),
                            )
                            .await?]),
                    )
                    .await?;
                if world.is_true(&gone).await? {
                    let mut each_16 = Each::of(
                        world,
                        &Val::tuple({
                            let mut all_18 = Vec::new();
                            all_18.extend(world.items(&copies).await?);
                            all_18.push(hashed.clone());
                            all_18
                        }),
                    )
                    .await?;
                    while let Some(thing_17) = each_16.next(world).await? {
                        copy = thing_17;
                        world
                            .call(
                                &removed_first,
                                "setdefault",
                                Args::new([copy.clone(), item(world, &row, &text("id")).await?]),
                            )
                            .await?;
                    }
                    continue;
                }
            }
            if world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.messages:_is_model_only_row",
                        Args::new([holder.clone(), row.clone()]),
                    )
                    .await?,
                )
                .await?
                || (contains(world, &later_copies, &item(world, &row, &text("id")).await?).await?)
            {
                continue;
            }
            let mut slot = world
                .call(
                    &uid_groups,
                    "slot",
                    Args::new([row.clone(), members.clone()]),
                )
                .await?;
            if slot.is_none() {
                continue;
            }
            if world
                .is_true(&world.get(&uid_groups, "lineage").await?)
                .await?
                && world.is_true(&slot).await?
                && (equal(
                    world,
                    &item(world, &slot, &Val::Int(0)).await?,
                    &text("uid"),
                )
                .await?)
                && (equal(
                    world,
                    &world
                        .get(
                            &item(
                                world,
                                &world.get(&uid_groups, "groups").await?,
                                &world
                                    .call(&uid_groups, "key", Args::new([row.clone()]))
                                    .await?,
                            )
                            .await?,
                            "count",
                        )
                        .await?,
                    &Val::Int(1),
                )
                .await?)
            {
                slot = world.call(&uid_groups, "handoff", Args::new([row.clone(), slot.clone(), { let first_19 = key.clone();
if world.is_true(&first_19).await? { first_19 } else { call(world, "persistence.sqlite.conversation._store.messages:_display_dedupe_key", Args::new([holder.clone(), row.clone()])).await? } }])).await?;
            }
            key = {
                let first_21 = slot.clone();
                if world.is_true(&first_21).await? {
                    first_21
                } else {
                    {
                        let first_20 = key.clone();
                        if world.is_true(&first_20).await? {
                            first_20
                        } else {
                            call(world, "persistence.sqlite.conversation._store.messages:_display_dedupe_key", Args::new([holder.clone(), row.clone()])).await?
                        }
                    }
                }
            };
            key = call(
                world,
                "persistence.sqlite.conversation._store.messages:_fold_summary_carrier",
                Args::new([row.clone(), key.clone(), uid_key.clone()]),
            )
            .await?;
            if !members.is_none() {
                world
                    .call(
                        &world
                            .call(
                                &members,
                                "setdefault",
                                Args::new([key.clone(), list(vec![])]),
                            )
                            .await?,
                        "append",
                        Args::new([item(world, &row, &text("id")).await?]),
                    )
                    .await?;
            }
            let cur = world.call(&seen, "get", Args::new([key.clone()])).await?;
            if cur.is_none()
                || (ordered(
                    world,
                    &Val::tuple([
                        item(world, &row, &text("active")).await?,
                        item(world, &row, &text("id")).await?,
                    ]),
                    &Val::tuple([
                        item(world, &cur, &text("active")).await?,
                        item(world, &cur, &text("id")).await?,
                    ]),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                put_item(world, &seen, &key, row.clone()).await?;
                put_item(world, &identities, &key, copies.clone()).await?;
            }
            let prior = if world.is_true(&drop_removed).await?
                && world.is_true(&hashed).await?
                && world
                    .is_true(&item(world, &row, &text("message_uid")).await?)
                    .await?
            {
                world
                    .call(&removed_first, "get", Args::new([hashed.clone()]))
                    .await?
            } else {
                Val::None
            };
            let position = if world.is_true(&prior).await?
                && (equal(
                    world,
                    &prior,
                    &item(world, &row, &text("display_order")).await?,
                )
                .await?)
            {
                prior.clone()
            } else {
                world
                    .call(
                        &world.get(&uid_groups, "legacy_slots").await?,
                        "get",
                        Args::new([
                            item(world, &row, &text("id")).await?,
                            item(world, &row, &text("id")).await?,
                        ]),
                    )
                    .await?
            };
            put_item(
                world,
                &first_id,
                &key,
                call(
                    world,
                    "builtins:min",
                    Args::new([
                        world
                            .call(&first_id, "get", Args::new([key.clone(), position.clone()]))
                            .await?,
                        position.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
        }
        let mut keys = call(
            world,
            "builtins:sorted",
            Args::new([seen.clone()]).with("key", world.get(&first_id, "__getitem__").await?),
        )
        .await?;
        if world.is_true(&drop_removed).await? {
            keys = list({
                let mut all_22 = Vec::new();
                let mut each_23 = Each::of(world, &keys).await?;
                while let Some(thing_24) = each_23.next(world).await? {
                    let key_2 = thing_24;
                    if !(!({
                        let mut found_25 = false;
                        let mut each_27 = Each::of(world, &{
                            let first_29 = item(world, &identities, &key_2).await?;
                            if world.is_true(&first_29).await? {
                                first_29
                            } else {
                                Val::tuple([])
                            }
                        })
                        .await?;
                        'search_26: while let Some(thing_28) = each_27.next(world).await? {
                            let copy_2 = thing_28;
                            if world
                                .is_true(&item(world, &removed, &copy_2).await?)
                                .await?
                            {
                                found_25 = true;
                                break 'search_26;
                            }
                        }
                        found_25
                    })) {
                        continue;
                    }
                    all_22.push(key_2.clone());
                }
                all_22
            });
        }
        let shown_ = {
            let new_30 = NewDict::default();
            let mut each_31 = Each::of(world, &keys).await?;
            while let Some(thing_32) = each_31.next(world).await? {
                let key_2 = thing_32;
                new_30.put(
                    key_2.clone(),
                    world
                        .call(
                            &uid_groups,
                            "shown",
                            Args::new([key_2.clone(), item(world, &seen, &key_2).await?]),
                        )
                        .await?,
                );
            }
            new_30.done()
        };
        if !first_ids.is_none() {
            world
                .call(
                    &first_ids,
                    "update",
                    Args::new([list({
                        let mut all_33 = Vec::new();
                        let mut each_34 = Each::of(world, &keys).await?;
                        while let Some(thing_35) = each_34.next(world).await? {
                            let key_2 = thing_35;
                            all_33.push(Val::tuple([
                                item(world, &item(world, &shown_, &key_2).await?, &text("id"))
                                    .await?,
                                call(
                                    world,
                                    "builtins:min",
                                    Args::new([list({
                                        let mut all_36 = Vec::new();
                                        all_36.push(item(world, &first_id, &key_2).await?);
                                        all_36.extend(
                                            world
                                                .items(
                                                    &world
                                                        .iterator(&list({
                                                            let mut all_37 = Vec::new();
                                                            let mut each_38 = Each::of(world, &{
                                                                let first_40 = item(
                                                                    world,
                                                                    &identities,
                                                                    &key_2,
                                                                )
                                                                .await?;
                                                                if world.is_true(&first_40).await? {
                                                                    first_40
                                                                } else {
                                                                    Val::tuple([])
                                                                }
                                                            })
                                                            .await?;
                                                            while let Some(thing_39) =
                                                                each_38.next(world).await?
                                                            {
                                                                let copy_2 = thing_39;
                                                                if !(contains(
                                                                    world,
                                                                    &removed_first,
                                                                    &copy_2,
                                                                )
                                                                .await?)
                                                                {
                                                                    continue;
                                                                }
                                                                all_37.push(
                                                                    item(
                                                                        world,
                                                                        &removed_first,
                                                                        &copy_2,
                                                                    )
                                                                    .await?,
                                                                );
                                                            }
                                                            all_37
                                                        }))
                                                        .await?,
                                                )
                                                .await?,
                                        );
                                        all_36
                                    })]),
                                )
                                .await?,
                            ]));
                        }
                        all_33
                    })]),
                )
                .await?;
        }
        if !sort_positions.is_none() {
            world
                .call(
                    &sort_positions,
                    "update",
                    Args::new([list({
                        let mut all_41 = Vec::new();
                        let mut each_42 = Each::of(world, &keys).await?;
                        while let Some(thing_43) = each_42.next(world).await? {
                            let key_2 = thing_43;
                            all_41.push(Val::tuple([
                                item(world, &item(world, &shown_, &key_2).await?, &text("id"))
                                    .await?,
                                item(world, &first_id, &key_2).await?,
                            ]));
                        }
                        all_41
                    })]),
                )
                .await?;
        }
        Ok(list({
            let mut all_44 = Vec::new();
            let mut each_45 = Each::of(world, &keys).await?;
            while let Some(thing_46) = each_45.next(world).await? {
                let key_2 = thing_46;
                all_44.push(item(world, &shown_, &key_2).await?);
            }
            all_44
        }))
    })
}

/// `persistence.sqlite.conversation._store.messages:_reconcile_display_orders`
fn reconcile_display_orders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let first_id = NewDict::default().done();
        let uid_identity = NewDict::default().done();
        let uid_slots = NewDict::default().done();
        let multiple = set(world, { let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT message_uid FROM messages WHERE session_id = ? AND active = 1 AND message_uid IS NOT NULL GROUP BY message_uid HAVING COUNT(*) > 1"), Val::tuple([session_id.clone()])])).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let r = thing_3;
all_1.push(item(world, &r, &Val::Int(0)).await?);
}
all_1 }).await?;
        let owners = NewDict::default().done();
        let mut last_id = Val::Int(0);
        let mut row = Val::None;
        let mut identity = Val::None;
        let mut kept = Val::None;
        let mut order = Val::None;
        let mut uid = Val::None;
        loop {
            let rows = world.call(&conn, "execute", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("SELECT id, role, content, timestamp, tool_call_id, tool_calls, tool_name, api_content, display_kind, display_metadata, display_order, display_identity, message_uid, absorbed_message_uids, _compressed_summary, active, compacted FROM messages INDEXED BY idx_messages_session_id WHERE session_id = ? AND id > ? AND (active = 1 OR compacted = 1 OR display_kind = '");
shown_4 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.messages:STEER_DISPLAY_KIND").await?, ' ', "").await?;
shown_4.push_str("') ORDER BY id LIMIT 1000");
Val::from(shown_4) }, Val::tuple([session_id.clone(), last_id.clone()])])).await?;
            let batch_start = last_id.clone();
            let updates = list(vec![]);
            let mut each_5 = Each::of(world, &rows).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                row = thing_6;
                last_id = item(world, &row, &text("id")).await?;
                if !(world
                    .is_true(&item(world, &row, &text("active")).await?)
                    .await?)
                    && !(world
                        .is_true(&item(world, &row, &text("compacted")).await?)
                        .await?)
                {
                    identity = call(
                        world,
                        "persistence.sqlite.conversation._store.messages:_display_identity",
                        Args::new([call(
                            world,
                            "persistence.sqlite.conversation._store.messages:_display_dedupe_key",
                            Args::new([holder.clone(), row.clone()]),
                        )
                        .await?]),
                    )
                    .await?;
                    if !equal(
                        world,
                        &identity,
                        &item(world, &row, &text("display_identity")).await?,
                    )
                    .await?
                    {
                        world
                            .call(
                                &updates,
                                "append",
                                Args::new([Val::tuple([
                                    item(world, &row, &text("display_order")).await?,
                                    identity.clone(),
                                    last_id.clone(),
                                ])]),
                            )
                            .await?;
                    }
                    continue;
                }
                identity = call(world, "persistence.sqlite.conversation._store.messages:_fold_summary_carrier", Args::new([row.clone(), call(world, "persistence.sqlite.conversation._store.messages:_display_identity", Args::new([call(world, "persistence.sqlite.conversation._store.messages:_display_dedupe_key", Args::new([holder.clone(), row.clone()])).await?])).await?, uid_identity.clone()])).await?;
                if !(world
                    .is_true(&item(world, &row, &text("active")).await?)
                    .await?)
                    && (ordered(
                        world,
                        &{
                            let first_7 = item(world, &row, &text("display_order")).await?;
                            if world.is_true(&first_7).await? {
                                first_7
                            } else {
                                Val::Int(0)
                            }
                        },
                        &last_id,
                        std::cmp::Ordering::is_gt,
                    )
                    .await?)
                {
                    continue;
                }
                kept = if equal(
                    world,
                    &item(world, &row, &text("display_identity")).await?,
                    &identity,
                )
                .await?
                {
                    item(world, &row, &text("display_order")).await?
                } else {
                    Val::None
                };
                order = world
                    .call(
                        &first_id,
                        "setdefault",
                        Args::new([
                            identity.clone(),
                            if kept.is_none() {
                                last_id.clone()
                            } else {
                                kept.clone()
                            },
                        ]),
                    )
                    .await?;
                if world
                    .is_true(&{
                        uid = item(world, &row, &text("message_uid")).await?;
                        uid.clone()
                    })
                    .await?
                {
                    if (contains(world, &owners, &order).await?) && (!equal(world, &item(world, &owners, &order).await?, &uid).await?) && !(world.is_true(&call(world, "persistence.sqlite.conversation._store.messages:_restated_uids", Args::new([row.clone()])).await?).await?) {
order = last_id.clone();
}
                    order = world
                        .call(
                            &uid_slots,
                            "setdefault",
                            Args::new([Val::tuple([uid.clone(), identity.clone()]), order.clone()]),
                        )
                        .await?;
                    world
                        .call(
                            &owners,
                            "setdefault",
                            Args::new([order.clone(), uid.clone()]),
                        )
                        .await?;
                }
                if !world.is_true(&uid).await?
                    || (world
                        .is_true(&item(world, &row, &text("active")).await?)
                        .await?
                        && (contains(world, &multiple, &uid).await?))
                {
                    order = last_id.clone();
                }
                if (!equal(
                    world,
                    &order,
                    &item(world, &row, &text("display_order")).await?,
                )
                .await?)
                    || (!equal(
                        world,
                        &identity,
                        &item(world, &row, &text("display_identity")).await?,
                    )
                    .await?)
                {
                    world
                        .call(
                            &updates,
                            "append",
                            Args::new([Val::tuple([
                                order.clone(),
                                identity.clone(),
                                last_id.clone(),
                            ])]),
                        )
                        .await?;
                }
            }
            world.call(&rows, "close", Args::default()).await?;
            if equal(world, &last_id, &batch_start).await? {
                break;
            }
            world.call(&conn, "executemany", Args::new([text("UPDATE messages SET display_order = ?, display_identity = ? WHERE id = ?"), updates.clone()])).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.messages:_ensure_display_order`
fn ensure_display_order(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let mut columns = Val::None;
        let scope_1 = world
            .call(&holder.get(), "_read_ctx", Args::default())
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            columns = call(
                world,
                "builtins:set",
                Args::new([call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_message_column_names",
                    Args::new([holder.get(), conn.clone()]),
                )
                .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if !(ordered(
            world,
            &set(
                world,
                vec![
                    text("display_order"),
                    text("display_identity"),
                    text("message_uid"),
                ],
            )
            .await?,
            &columns,
            std::cmp::Ordering::is_le,
        )
        .await?)
        {
            return Ok(Val::Bool(false));
        }
        if world.call(&holder.get(), "_read_one", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_DISPLAY_INDEX_MISSING_SQL").await?, Val::tuple([session_id.get()])])).await?.is_none() {
return Ok(Val::Bool(true));
}
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([holder.get(), text("read_only"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        let do_ = world.closure(
            "persistence.sqlite.conversation._store.messages:_ensure_display_order.<locals>._do",
            &[],
            ensure_display_order_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[("holder", &holder), ("session_id", &session_id)],
        );
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(&holder.get(), "_execute_write", Args::new([do_.clone()]))
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.messages:_ensure_display_order.<locals>._do`
fn ensure_display_order_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let missing = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_DISPLAY_INDEX_MISSING_SQL").await?, Val::tuple([session_id.get()])])).await?, "fetchone", Args::default()).await?;
        if missing.is_none() {
            return Ok(Val::Bool(true));
        }
        call(
            world,
            "persistence.sqlite.conversation._store.messages:_reconcile_display_orders",
            Args::new([holder.get(), conn.clone(), session_id.get()]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.conversation._store.messages:_row_to_message_dict`
fn row_to_message_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let warn_context = locals.take("warn_context");
        let summary_flag = locals.take("summary_flag");
        let msg = call(world, "builtins:dict", Args::new([row.clone()])).await?;
        world
            .call(
                &msg,
                "pop",
                Args::new([text("display_identity"), Val::None]),
            )
            .await?;
        world
            .call(&msg, "pop", Args::new([text("display_order"), Val::None]))
            .await?;
        let truncated = call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &msg,
                    "pop",
                    Args::new([text("_content_truncated"), Val::Int(0)]),
                )
                .await?]),
        )
        .await?;
        let content_bytes = world
            .call(&msg, "pop", Args::new([text("_content_bytes"), Val::None]))
            .await?;
        let content_chars = world
            .call(&msg, "pop", Args::new([text("_content_chars"), Val::None]))
            .await?;
        if world.is_true(&summary_flag).await?
            && world
                .is_true(
                    &world
                        .call(
                            &msg,
                            "pop",
                            Args::new([text("_compressed_summary"), Val::Int(0)]),
                        )
                        .await?,
                )
                .await?
        {
            put_item(world, &msg, &text("_compressed_summary"), Val::Bool(true)).await?;
        }
        put_item(
            world,
            &msg,
            &text("content"),
            call(
                world,
                "persistence.sqlite.conversation._store.messages:_decode_content",
                Args::new([item(world, &msg, &text("content")).await?]),
            )
            .await?,
        )
        .await?;
        if world.is_true(&truncated).await? {
            put_item(world, &msg, &text("content_truncated"), Val::Bool(true)).await?;
            if !content_bytes.is_none() {
                put_item(
                    world,
                    &msg,
                    &text("content_bytes"),
                    call(world, "builtins:int", Args::new([content_bytes.clone()])).await?,
                )
                .await?;
            }
            if !content_chars.is_none() {
                put_item(
                    world,
                    &msg,
                    &text("content_chars"),
                    call(world, "builtins:int", Args::new([content_chars.clone()])).await?,
                )
                .await?;
            }
        }
        if world
            .is_true(
                &world
                    .call(&msg, "get", Args::new([text("tool_calls")]))
                    .await?,
            )
            .await?
        {
            put_item(
                world,
                &msg,
                &text("tool_calls"),
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_json_or",
                    Args::new([
                        item(world, &msg, &text("tool_calls")).await?,
                        list(vec![]),
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("Failed to deserialize tool_calls in ");
                            shown_1 += &shown(world, &warn_context, ' ', "").await?;
                            shown_1.push_str(", falling back to []");
                            Val::from(shown_1)
                        },
                    ]),
                )
                .await?,
            )
            .await?;
        }
        if !world
            .call(&msg, "get", Args::new([text("display_metadata")]))
            .await?
            .is_none()
        {
            put_item(
                world,
                &msg,
                &text("display_metadata"),
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_decode_display_metadata",
                    Args::new([item(world, &msg, &text("display_metadata")).await?]),
                )
                .await?,
            )
            .await?;
        }
        let mut each_2 = Each::of(
            world,
            &call(
                world,
                "builtins:list",
                Args::new([world.call(&msg, "items", Args::default()).await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let key = part_4;
            let value = part_5;
            if (!contains(
                world,
                &world
                    .look_up("persistence.sqlite.conversation._store.messages:_MESSAGE_SCHEMA_KEYS")
                    .await?,
                &key,
            )
            .await?)
                && world
                    .is_instance(
                        &value,
                        &Val::tuple([
                            world.name("builtins:bytes")?,
                            world.name("builtins:bytearray")?,
                        ]),
                    )
                    .await?
            {
                world.call(&msg, "pop", Args::new([key.clone()])).await?;
            }
        }
        Ok(msg.clone())
    })
}

/// `persistence.sqlite.conversation._store.messages:_display_rows_from_conn`
fn display_rows_from_conn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.shared("conn");
        let session_id = locals.take("session_id");
        let limit = locals.take("limit");
        let offset = locals.take("offset");
        let latest = locals.take("latest");
        let after = locals.take("after");
        let tool_preview_chars = locals.take("tool_preview_chars");
        let extra_whole_tool_names = locals.take("extra_whole_tool_names");
        let direction = if world.is_true(&latest).await? {
            text("DESC")
        } else {
            text("ASC")
        };
        let slot = call(
            world,
            "persistence.sqlite.conversation._store.messages:slot_sql",
            Args::new([text("messages")]),
        )
        .await?;
        let keyset_params = if after.is_none() {
            list(vec![])
        } else {
            list(vec![
                call(world, "builtins:int", Args::new([after.clone()])).await?,
            ])
        };
        let keyset = if after.is_none() {
            text("")
        } else {
            {
                let mut shown_1 = String::new();
                shown_1.push_str(" AND id ");
                shown_1 += &shown(
                    world,
                    &if world.is_true(&latest).await? {
                        text("<")
                    } else {
                        text(">")
                    },
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" ?2");
                Val::from(shown_1)
            }
        };
        let select_cols = Shared::of(Val::None);
        let preview_params = Shared::of(Val::None);
        if !tool_preview_chars.is_none() {
            let [part_2, part_3] = unpack(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.messages:build_tool_preview_select",
                    Args::new([conn.get(), text("chosen")])
                        .with("limit", tool_preview_chars.clone())
                        .with("extra_whole_tool_names", extra_whole_tool_names.clone()),
                )
                .await?,
            )
            .await?;
            select_cols.set(part_2);
            preview_params.set(part_3);
        } else {
            let [part_4, part_5] =
                unpack(world, &Val::tuple([text("chosen.*"), list(vec![])])).await?;
            select_cols.set(part_4);
            preview_params.set(part_5);
        }
        let filters = {
            let mut shown_6 = String::new();
            shown_6 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite.conversation._store.messages:DISPLAY_VISIBLE_SQL")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_6 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.messages:not_a_later_copy_sql",
                    Args::new([text("messages")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_6 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.messages:uid_admit_sql",
                    Args::new([conn.get(), text("messages")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_6 += &shown(world, &keyset, ' ', "").await?;
            shown_6.push_str(" AND ");
            shown_6 += &shown(world, &slot, ' ', "").await?;
            shown_6.push_str(" = id");
            Val::from(shown_6)
        };
        let source = text(
            "SELECT display_order, id AS position FROM messages INDEXED BY {} WHERE session_id = ?1 AND (active = 1 OR compacted = 1)",
        );
        let mut candidates = op(
            world,
            Op::Add,
            &world
                .call(
                    &source,
                    "format",
                    Args::new([text("idx_messages_session_id")]),
                )
                .await?,
            &filters,
        )
        .await?;
        if !after.is_none() && world.is_true(&latest).await? {
            candidates = op(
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
                            &op(
                                world,
                                Op::Add,
                                &op(
                                    world,
                                    Op::Add,
                                    &world
                                        .call(
                                            &source,
                                            "format",
                                            Args::new([text("idx_messages_display_page")]),
                                        )
                                        .await?,
                                    &text(" AND display_order < ?2"),
                                )
                                .await?,
                                &filters,
                            )
                            .await?,
                            &text(" UNION ALL "),
                        )
                        .await?,
                        &world
                            .call(
                                &source,
                                "format",
                                Args::new([text("idx_messages_session_id")]),
                            )
                            .await?,
                    )
                    .await?,
                    &text(" AND display_order >= ?2"),
                )
                .await?,
                &filters,
            )
            .await?;
        }
        let rows = world.call(&world.call(&conn.get(), "execute", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("WITH page AS (\n                   ");
shown_7 += &shown(world, &candidates, ' ', "").await?;
shown_7.push_str(" ORDER BY position ");
shown_7 += &shown(world, &direction, ' ', "").await?;
shown_7.push_str("\n                   LIMIT ? OFFSET ?\n               )\n               SELECT page.position AS display_order, ");
shown_7 += &shown(world, &select_cols.get(), ' ', "").await?;
shown_7.push_str(" FROM page\n               JOIN messages AS chosen ON chosen.id = (\n                   SELECT candidate.id FROM messages AS candidate\n                   WHERE candidate.session_id = ?\n                     AND candidate.display_order = page.display_order AND ");
shown_7 += &shown(world, &call(world, "persistence.sqlite.conversation._store.messages:slot_sql", Args::new([text("candidate")])).await?, ' ', "").await?;
shown_7.push_str(" = page.position\n                     AND (candidate.active = 1 OR candidate.compacted = 1)");
shown_7 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.messages:DISPLAY_VISIBLE_SQL").await?, ' ', "").await?;
shown_7 += &shown(world, &call(world, "persistence.sqlite.conversation._store.messages:not_a_later_copy_sql", Args::new([text("candidate")])).await?, ' ', "").await?;
shown_7 += &shown(world, &call(world, "persistence.sqlite.conversation._store.messages:uid_admit_sql", Args::new([conn.get(), text("candidate")])).await?, ' ', "").await?;
shown_7.push_str("\n                   ORDER BY ");
shown_7 += &shown(world, &call(world, "persistence.sqlite.conversation._store.messages:display_copy_order_sql", Args::new([text("candidate")])).await?, ' ', "").await?;
shown_7.push_str(" LIMIT 1\n               )\n               ORDER BY page.position ASC");
Val::from(shown_7) }, Val::tuple({ let mut all_8 = Vec::new();
all_8.push(session_id.clone());
all_8.extend(world.items(&keyset_params).await?);
all_8.push(if limit.is_none() { Val::Int(-1) } else { limit.clone() });
all_8.push(offset.clone());
all_8.extend(world.items(&preview_params.get()).await?);
all_8.push(session_id.clone());
all_8 })])).await?, "fetchall", Args::default()).await?;
        call(world, "persistence.sqlite.conversation._store.messages:resolve_uid_rows", Args::new([conn.get(), session_id.clone(), rows.clone(), world.closure("persistence.sqlite.conversation._store.messages:_display_rows_from_conn.<locals>.<lambda>", &[], display_rows_from_conn_lambda, vec![Param { name: "ids", kind: "", default: None }], &[("conn", &conn), ("preview_params", &preview_params), ("select_cols", &select_cols)])])).await
    })
}

/// `persistence.sqlite.conversation._store.messages:_display_rows_from_conn.<locals>.<lambda>`
fn display_rows_from_conn_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ids = locals.take("ids");
        let conn = locals.shared("conn");
        let preview_params = locals.shared("preview_params");
        let select_cols = locals.shared("select_cols");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_id_chunks",
                    Args::new([ids.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let chunk = thing_3;
                let mut each_4 = Each::of(world, &world.call(&world.call(&conn.get(), "execute", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("SELECT ");
shown_6 += &shown(world, &select_cols.get(), ' ', "").await?;
shown_6.push_str(" FROM messages AS chosen WHERE chosen.id IN (");
shown_6 += &shown(world, &call(world, "persistence.sqlite.conversation._store.messages:_placeholders", Args::new([chunk.clone()])).await?, ' ', "").await?;
shown_6.push_str(")");
Val::from(shown_6) }, Val::tuple({ let mut all_7 = Vec::new();
all_7.extend(world.items(&preview_params.get()).await?);
all_7.extend(world.items(&chunk).await?);
all_7 })])).await?, "fetchall", Args::default()).await?).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let row = thing_5;
                    new_1.put(item(world, &row, &text("id")).await?, row.clone());
                }
            }
            new_1.done()
        })
    })
}

/// `persistence.sqlite.conversation._store.messages:display_message_count`
fn display_message_count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.shared("session_id");
        let count = world.closure(
            "persistence.sqlite.conversation._store.messages:display_message_count.<locals>.count",
            &[],
            display_message_count_count,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[("session_id", &session_id)],
        );
        let row = world
            .call(&holder, "_read_retrying_ioerr", Args::new([count.clone()]))
            .await?;
        Ok(if !row.is_none() {
            call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::Int(0)
        })
    })
}

/// `persistence.sqlite.conversation._store.messages:display_message_count.<locals>.count`
fn display_message_count_count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.shared("session_id");
        world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT COUNT(*) FROM (SELECT DISTINCT ");
shown_1 += &shown(world, &call(world, "persistence.sqlite.conversation._store.messages:slot_sql", Args::new([text("messages")])).await?, ' ', "").await?;
shown_1.push_str(" FROM messages WHERE session_id = ?");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.messages:_DISPLAY_ACTIVE_CLAUSE").await?, ' ', "").await?;
shown_1 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.messages:DISPLAY_VISIBLE_SQL").await?, ' ', "").await?;
shown_1 += &shown(world, &call(world, "persistence.sqlite.conversation._store.messages:not_a_later_copy_sql", Args::new([text("messages")])).await?, ' ', "").await?;
shown_1 += &shown(world, &call(world, "persistence.sqlite.conversation._store.messages:uid_admit_sql", Args::new([conn.clone(), text("messages")])).await?, ' ', "").await?;
shown_1.push_str(")");
Val::from(shown_1) }, Val::tuple([session_id.get()])])).await?, "fetchone", Args::default()).await
    })
}

/// `persistence.sqlite.conversation._store.messages:_display_messages_from_conn`
fn display_messages_from_conn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        if world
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
            .await?
            .is_none()
        {
            return Ok(Val::None);
        }
        if world.is_true(&world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_DISPLAY_INDEX_MISSING_SQL").await?, Val::tuple([session_id.clone()])])).await?, "fetchone", Args::default()).await?).await? {
return Ok(Val::None);
}
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_display_rows_from_conn",
                    Args::new([conn.clone(), session_id.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(
                    call(
                        world,
                        "persistence.sqlite.conversation._store.messages:_row_to_message_dict",
                        Args::new([holder.clone(), row.clone()])
                            .with("warn_context", text("verified delete"))
                            .with("summary_flag", Val::Bool(true)),
                    )
                    .await?,
                );
            }
            all_1
        }))
    })
}

/// `persistence.sqlite.conversation._store.messages:_active_clause`
fn active_clause(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let include_inactive = locals.take("include_inactive");
        let include_compacted = locals.take("include_compacted");
        Ok(if world.is_true(&include_inactive).await? {
            text("")
        } else {
            if world.is_true(&include_compacted).await? {
                world
                    .look_up(
                        "persistence.sqlite.conversation._store.messages:_DISPLAY_ACTIVE_CLAUSE",
                    )
                    .await?
            } else {
                text(" AND active = 1")
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.messages:get_messages`
fn get_messages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let include_inactive = locals.take("include_inactive");
        let include_compacted = locals.take("include_compacted");
        let limit = locals.take("limit");
        let offset = locals.take("offset");
        let latest = locals.take("latest");
        let after_id = locals.take("after_id");
        let include_ancestors = locals.take("include_ancestors");
        let tool_preview_chars = locals.take("tool_preview_chars");
        let extra_whole_tool_names = locals.take("extra_whole_tool_names");
        let get_messages_page = world
            .look_up("persistence.sqlite.conversation._store.transcript_paging:get_messages_page")
            .await?;
        let [part_1, part_2, part_3] = unpack(
            world,
            &world
                .call(
                    &get_messages_page,
                    "__call__",
                    Args::new([holder.clone(), session_id.clone()])
                        .with("include_inactive", include_inactive.clone())
                        .with("include_compacted", include_compacted.clone())
                        .with("limit", limit.clone())
                        .with("offset", offset.clone())
                        .with("latest", latest.clone())
                        .with("after_id", after_id.clone())
                        .with("include_ancestors", include_ancestors.clone())
                        .with("tool_preview_chars", tool_preview_chars.clone())
                        .with("extra_whole_tool_names", extra_whole_tool_names.clone())
                        .with("with_pagination", Val::Bool(false)),
                )
                .await?,
        )
        .await?;
        let rows = part_1;
        let _has_more = part_2;
        let _next_cursor = part_3;
        Ok(rows.clone())
    })
}

/// `persistence.sqlite.conversation._store.messages:find_pr_url_messages`
fn find_pr_url_messages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_ids = locals.take("session_ids");
        let ids = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &session_ids).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let s = thing_3;
                if !world.is_true(&s).await? {
                    continue;
                }
                all_1.push(s.clone());
            }
            all_1
        });
        let chunks = world
            .iterator(&list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:range",
                        Args::new([
                            Val::Int(0),
                            call(world, "builtins:len", Args::new([ids.clone()])).await?,
                            Val::Int(900),
                        ]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let start = thing_6;
                    all_4.push(
                        item(
                            world,
                            &ids,
                            &slice(
                                world,
                                start.clone(),
                                op(world, Op::Add, &start, &Val::Int(900)).await?,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                    );
                }
                all_4
            }))
            .await?;
        Ok(list({
            let mut all_7 = Vec::new();
            let mut each_8 = Each::of(world, &chunks).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let chunk = thing_9;
                let mut each_10 = Each::of(world, &world.call(&holder, "_read_all", Args::new([{ let mut shown_12 = String::new();
shown_12.push_str("SELECT session_id, content FROM messages\n                    WHERE session_id IN (");
shown_12 += &shown(world, &call(world, "persistence.sqlite.conversation._store.messages:_placeholders", Args::new([chunk.clone()])).await?, ' ', "").await?;
shown_12.push_str(")\n                      AND role = 'tool' AND content LIKE '%/pull/%'\n                    ORDER BY id ASC");
Val::from(shown_12) }, chunk.clone()])).await?).await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let row = thing_11;
                    all_7.push({
                        let new_13 = NewDict::default();
                        new_13.put(text("session_id"), item(world, &row, &Val::Int(0)).await?);
                        new_13.put(text("content"), item(world, &row, &Val::Int(1)).await?);
                        new_13.done()
                    });
                }
            }
            all_7
        }))
    })
}

/// `persistence.sqlite.conversation._store.messages:get_messages_around`
fn get_messages_around(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let around_message_id = locals.take("around_message_id");
        let mut window = locals.take("window");
        window = call(
            world,
            "builtins:max",
            Args::new([window.clone(), Val::Int(0)]),
        )
        .await?;
        let mut before_rows = Val::None;
        let mut after_rows = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
if !(world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM messages WHERE id = ? AND session_id = ? LIMIT 1"), Val::tuple([around_message_id.clone(), session_id.clone()])])).await?, "fetchone", Args::default()).await?).await?) {
return Ok(Flow::Return({ let new_4 = NewDict::default();
new_4.put(text("window"), list(vec![]));
new_4.put(text("messages_before"), Val::Int(0));
new_4.put(text("messages_after"), Val::Int(0));
new_4.done() }));
}
before_rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM messages WHERE session_id = ? AND id <= ? ORDER BY id DESC LIMIT ?"), Val::tuple([session_id.clone(), around_message_id.clone(), op(world, Op::Add, &window, &Val::Int(1)).await?])])).await?, "fetchall", Args::default()).await?;
after_rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM messages WHERE session_id = ? AND id > ? ORDER BY id ASC LIMIT ?"), Val::tuple([session_id.clone(), around_message_id.clone(), window.clone()])])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let window_msgs = list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(
                world,
                &Val::tuple({
                    let mut all_8 = Vec::new();
                    all_8.extend(
                        world
                            .items(
                                &call(world, "builtins:reversed", Args::new([before_rows.clone()]))
                                    .await?,
                            )
                            .await?,
                    );
                    all_8.extend(world.items(&after_rows).await?);
                    all_8
                }),
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let r = thing_7;
                all_5.push(
                    call(
                        world,
                        "persistence.sqlite.conversation._store.messages:_row_to_message_dict",
                        Args::new([holder.clone(), r.clone()])
                            .with("warn_context", text("get_messages_around"))
                            .with("summary_flag", Val::Bool(false)),
                    )
                    .await?,
                );
            }
            all_5
        });
        Ok({
            let new_9 = NewDict::default();
            new_9.put(text("window"), window_msgs.clone());
            new_9.put(
                text("messages_before"),
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Int(0),
                        op(
                            world,
                            Op::Sub,
                            &call(world, "builtins:len", Args::new([before_rows.clone()])).await?,
                            &Val::Int(1),
                        )
                        .await?,
                    ]),
                )
                .await?,
            );
            new_9.put(
                text("messages_after"),
                call(world, "builtins:len", Args::new([after_rows.clone()])).await?,
            );
            new_9.done()
        })
    })
}

/// `persistence.sqlite.conversation._store.messages:resolve_resume_session_id`
fn resolve_resume_session_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let mut session_id = locals.take("session_id");
        let get_compression_tip = world
            .look_up("persistence.sqlite.conversation._store.compression:get_compression_tip")
            .await?;
        if !world.is_true(&session_id).await? {
            return Ok(session_id.clone());
        }
        let mut done_1 = block(async {
            session_id = {
                let first_2 = world
                    .call(
                        &get_compression_tip,
                        "__call__",
                        Args::new([holder.clone(), session_id.clone()]),
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    session_id.clone()
                }
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        done_1?;
        let scope_4 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_6 = enter(world, &scope_4).await?;
        let done_5 = block(async {
let conn = entered_6;
let mut current = session_id.clone();
let seen = set(world, vec![current.clone()]).await?;
let mut best = Val::None;
let mut child_sql = world.look_up("persistence.sqlite.conversation._store.messages:_RESUME_CHILD_SQL").await?;
let mut child_row = Val::None;
let mut exc = Val::None;
let mut each_7 = Each::of(world, &call(world, "builtins:range", Args::new([Val::Int(32)])).await?).await?;
while let Some(thing_8) = each_7.next(world).await? {
let _unused = thing_8;
let mut done_9 = block(async {
if !world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM messages WHERE session_id = ? LIMIT 1"), Val::tuple([current.clone()])])).await?, "fetchone", Args::default()).await?.is_none() {
best = current.clone();
}
let mut done_10 = block(async {
child_row = world.call(&world.call(&conn, "execute", Args::new([child_sql.clone(), Val::tuple([current.clone()])])).await?, "fetchone", Args::default()).await?;
Ok(Flow::Next)
}).await;
if let Err(error_11) = &done_10 {
let error_11 = error_11.clone();
if takes(world, &error_11, &world.look_up("sqlite3:OperationalError").await?).await? {
exc = Val::from(error_11.clone());
done_10 = block(async {
if !contains(world, &call(world, "builtins:str", Args::new([exc.clone()])).await?, &text("created_source")).await? {
return Err(error_11.clone());
}
child_sql = world.look_up("persistence.sqlite.conversation._store.messages:_RESUME_CHILD_SQL_WITHOUT_CREATED").await?;
child_row = world.call(&world.call(&conn, "execute", Args::new([child_sql.clone(), Val::tuple([current.clone()])])).await?, "fetchone", Args::default()).await?;
Ok(Flow::Next)
}).await;
}
}
done_10?;
Ok(Flow::Next)
}).await;
if let Err(error_12) = &done_9 {
let error_12 = error_12.clone();
if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
done_9 = block(async {
return Ok(Flow::Return(session_id.clone()));
}).await;
}
}
match done_9? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
if child_row.is_none() || !(world.is_true(&item(world, &child_row, &text("id")).await?).await?) || (contains(world, &seen, &item(world, &child_row, &text("id")).await?).await?) {
break;
}
current = item(world, &child_row, &text("id")).await?;
world.call(&seen, "add", Args::new([current.clone()])).await?;
}
return Ok(Flow::Return(if !best.is_none() { best.clone() } else { session_id.clone() }));
}).await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.messages:_fetch_conversation_rows`
fn fetch_conversation_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_ids = locals.take("session_ids");
        let active_clause = locals.take("active_clause");
        let with_session_id = locals.take("with_session_id");
        let with_compacted = locals.take("with_compacted");
        let columns = {
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &if world.is_true(&with_session_id).await? || world.is_true(&with_compacted).await?
                {
                    text("session_id, ")
                } else {
                    text("")
                },
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &if world.is_true(&with_compacted).await? {
                    text("compacted, display_order, ")
                } else {
                    text("")
                },
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &world
                    .look_up(
                        "persistence.sqlite.conversation._store.messages:_CONVERSATION_ROW_COLUMNS",
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        };
        let sql = call(world, "persistence.sqlite.conversation._store.messages:_lineage_rows_sql", Args::new([columns.clone(), session_ids.clone(), if world.is_true(&with_compacted).await? { world.look_up("persistence.sqlite.conversation._store.messages:_DISPLAY_ACTIVE_CLAUSE").await? } else { active_clause.clone() }])).await?;
        Ok(if world.is_true(&with_compacted).await? {
            call(
                world,
                "persistence.sqlite.conversation._store.messages:_display_set",
                Args::new([holder.clone(), sql.clone(), session_ids.clone()]),
            )
            .await?
        } else {
            world
                .call(
                    &holder,
                    "_read_all",
                    Args::new([
                        sql.clone(),
                        call(world, "builtins:tuple", Args::new([session_ids.clone()])).await?,
                    ]),
                )
                .await?
        })
    })
}

/// `persistence.sqlite.conversation._store.messages:_with_removed_identities`
fn with_removed_identities(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let rows = locals.take("rows");
        let session_ids = locals.take("session_ids");
        let conn = locals.take("conn");
        let sql = call(
            world,
            "persistence.sqlite.conversation._store.messages:_lineage_rows_sql",
            Args::new([
                world
                    .look_up(
                        "persistence.sqlite.conversation._store.messages:_REMOVED_IDENTITY_COLUMNS",
                    )
                    .await?,
                session_ids.clone(),
                text(" AND active = 0 AND compacted = 0"),
            ]),
        )
        .await?;
        let removed = if !conn.is_none() {
            world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                sql.clone(),
                                call(world, "builtins:tuple", Args::new([session_ids.clone()]))
                                    .await?,
                            ]),
                        )
                        .await?,
                    "fetchall",
                    Args::default(),
                )
                .await?
        } else {
            world
                .call(
                    &holder,
                    "_read_all",
                    Args::new([
                        sql.clone(),
                        call(world, "builtins:tuple", Args::new([session_ids.clone()])).await?,
                    ]),
                )
                .await?
        };
        Ok(if world.is_true(&removed).await? {
            call(world, "builtins:sorted", Args::new([list({ let mut all_1 = Vec::new();
all_1.extend(world.items(&rows).await?);
all_1.extend(world.items(&removed).await?);
all_1 })]).with("key", world.closure("persistence.sqlite.conversation._store.messages:_with_removed_identities.<locals>.<lambda>", &[], with_removed_identities_lambda, vec![Param { name: "row", kind: "", default: None }], &[]))).await?
        } else {
            call(world, "builtins:list", Args::new([rows.clone()])).await?
        })
    })
}

/// `persistence.sqlite.conversation._store.messages:_with_removed_identities.<locals>.<lambda>`
fn with_removed_identities_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        Ok(item(world, &row, &text("id")).await?)
    })
}

/// `persistence.sqlite.conversation._store.messages:_display_set`
fn display_set(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let sql = locals.shared("sql");
        let session_ids = locals.shared("session_ids");
        let read = world.closure(
            "persistence.sqlite.conversation._store.messages:_display_set.<locals>.read",
            &[],
            display_set_read,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("holder", &holder),
                ("session_ids", &session_ids),
                ("sql", &sql),
            ],
        );
        call(
            world,
            "persistence.sqlite.conversation._store.messages:_in_one_read",
            Args::new([holder.get(), read.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.messages:_display_set.<locals>.read`
fn display_set_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let holder = locals.shared("holder");
        let session_ids = locals.shared("session_ids");
        let sql = locals.shared("sql");
        call(
            world,
            "persistence.sqlite.conversation._store.messages:_with_removed_identities",
            Args::new([
                holder.get(),
                world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    sql.get(),
                                    call(world, "builtins:tuple", Args::new([session_ids.get()]))
                                        .await?,
                                ]),
                            )
                            .await?,
                        "fetchall",
                        Args::default(),
                    )
                    .await?,
                session_ids.get(),
                conn.clone(),
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.messages:get_messages_as_conversation`
fn get_messages_as_conversation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let include_ancestors = locals.take("include_ancestors");
        let include_inactive = locals.take("include_inactive");
        let repair_alternation = locals.take("repair_alternation");
        let include_row_ids = locals.take("include_row_ids");
        let include_compacted = locals.take("include_compacted");
        let display = {
            let first_1 = include_compacted.clone();
            if world.is_true(&first_1).await? {
                Val::Bool(!world.is_true(&include_inactive).await?)
            } else {
                first_1
            }
        };
        let segments = if world.is_true(&include_ancestors).await? {
            call(
                world,
                "persistence.sqlite.conversation._store.messages:_resume_lineage_ids",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?
        } else {
            list(vec![session_id.clone()])
        };
        let mut rows = call(
            world,
            "persistence.sqlite.conversation._store.messages:_fetch_conversation_rows",
            Args::new([
                holder.clone(),
                segments.clone(),
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_active_clause",
                    Args::new([include_inactive.clone(), include_compacted.clone()]),
                )
                .await?,
            ])
            .with("with_session_id", Val::Bool(false))
            .with("with_compacted", display.clone()),
        )
        .await?;
        if world.is_true(&include_compacted).await? {
            rows = call(
                world,
                "persistence.sqlite.conversation._store.messages:_dedupe_display_generations",
                Args::new([holder.clone(), rows.clone()]).with("drop_removed", display.clone()),
            )
            .await?;
        }
        call(
            world,
            "persistence.sqlite.conversation._store.messages:_rows_to_conversation",
            Args::new([holder.clone(), rows.clone()])
                .with("session_id", session_id.clone())
                .with("include_ancestors", {
                    let first_2 = include_ancestors.clone();
                    if world.is_true(&first_2).await? {
                        Val::Bool(
                            !world.is_true(&display).await?
                                || (ordered(
                                    world,
                                    &call(world, "builtins:len", Args::new([segments.clone()]))
                                        .await?,
                                    &Val::Int(1),
                                    std::cmp::Ordering::is_gt,
                                )
                                .await?),
                        )
                    } else {
                        first_2
                    }
                })
                .with("repair_alternation", repair_alternation.clone())
                .with("include_row_ids", include_row_ids.clone())
                .with("include_summary_markers", repair_alternation.clone()),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.messages:conversation_revision`
fn conversation_revision(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let include_ancestors = locals.take("include_ancestors");
        let ids = if world.is_true(&include_ancestors).await? {
            call(
                world,
                "persistence.sqlite.conversation._store.messages:_resume_lineage_ids",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?
        } else {
            list(vec![session_id.clone()])
        };
        let marks = call(
            world,
            "persistence.sqlite.conversation._store.messages:_placeholders",
            Args::new([ids.clone()]),
        )
        .await?;
        let row = world.call(&holder, "_read_one", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT COUNT(*), COALESCE(MAX(id), 0), (SELECT COALESCE(SUM(transcript_revision), 0) FROM sessions WHERE id IN (");
shown_1 += &shown(world, &marks, ' ', "").await?;
shown_1.push_str(")) FROM messages WHERE session_id IN (");
shown_1 += &shown(world, &marks, ' ', "").await?;
shown_1.push_str(") AND active = 1");
Val::from(shown_1) }, Val::tuple({ let mut all_2 = Vec::new();
all_2.extend(world.items(&ids).await?);
all_2.extend(world.items(&ids).await?);
all_2 })])).await?;
        if row.is_none() {
            return Ok(Val::tuple([
                call(world, "builtins:tuple", Args::new([ids.clone()])).await?,
                Val::Int(0),
                Val::Int(0),
                Val::Int(0),
            ]));
        }
        Ok(Val::tuple([
            call(world, "builtins:tuple", Args::new([ids.clone()])).await?,
            call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?,
            call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &Val::Int(1)).await?]),
            )
            .await?,
            call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &Val::Int(2)).await?]),
            )
            .await?,
        ]))
    })
}

/// `persistence.sqlite.conversation._store.messages:_RowIndex.__init__`
fn row_index_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let row = locals.take("row");
        let keys = locals.take("keys");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value(
                            "persistence.sqlite.conversation._store.messages:_RowIndex",
                        ),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([call(
                    world,
                    "builtins:zip",
                    Args::new([keys.clone(), row.clone()]),
                )
                .await?]),
            )
            .await?;
        world.set(&this, "_row", row.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.messages:_RowIndex.__missing__`
fn row_index_missing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        item(world, &world.get(&this, "_row").await?, &key).await
    })
}

/// `persistence.sqlite.conversation._store.messages:_restore_optional_columns`
fn restore_optional_columns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let msg = locals.take("msg");
        let include_summary_markers = locals.take("include_summary_markers");
        let mut col = Val::None;
        let mut value = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([text("api_content"), text("display_kind")]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            col = thing_2;
            if world
                .is_true(&{
                    value = item(world, &row, &col).await?;
                    value.clone()
                })
                .await?
            {
                put_item(world, &msg, &col, value.clone()).await?;
            }
        }
        let mut metadata = Val::None;
        let mut decoded = Val::None;
        if world
            .is_true(&{
                metadata = item(world, &row, &text("display_metadata")).await?;
                metadata.clone()
            })
            .await?
            && (!{
                decoded = call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_decode_display_metadata",
                    Args::new([metadata.clone()]),
                )
                .await?;
                decoded.clone()
            }
            .is_none())
        {
            put_item(world, &msg, &text("display_metadata"), decoded.clone()).await?;
            call(
                world,
                "persistence.sqlite.conversation._store.messages:lift_data_use",
                Args::new([msg.clone()]),
            )
            .await?;
        }
        if world.is_true(&include_summary_markers).await?
            && world
                .is_true(&item(world, &row, &text("_compressed_summary")).await?)
                .await?
        {
            put_item(world, &msg, &text("_compressed_summary"), Val::Bool(true)).await?;
        }
        let mut each_3 = Each::of(
            world,
            &Val::tuple([
                text("timestamp"),
                text("tool_call_id"),
                text("tool_name"),
                text("effect_disposition"),
            ]),
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            col = thing_4;
            if world
                .is_true(&{
                    value = item(world, &row, &col).await?;
                    value.clone()
                })
                .await?
            {
                put_item(world, &msg, &col, value.clone()).await?;
            }
        }
        let mut calls = Val::None;
        if world
            .is_true(&{
                calls = item(world, &row, &text("tool_calls")).await?;
                calls.clone()
            })
            .await?
        {
            put_item(world, &msg, &text("tool_calls"), call(world, "persistence.sqlite.conversation._store.messages:_json_or", Args::new([calls.clone(), list(vec![]), text("Failed to deserialize tool_calls in conversation replay, falling back to []")])).await?).await?;
        }
        let mut platform_id = Val::None;
        if world
            .is_true(&{
                platform_id = item(world, &row, &text("platform_message_id")).await?;
                platform_id.clone()
            })
            .await?
        {
            put_item(world, &msg, &text("message_id"), platform_id.clone()).await?;
        }
        if world
            .is_true(&item(world, &row, &text("observed")).await?)
            .await?
        {
            put_item(world, &msg, &text("observed"), Val::Bool(true)).await?;
        }
        if equal(
            world,
            &item(world, &msg, &text("role")).await?,
            &text("assistant"),
        )
        .await?
        {
            let mut each_5 = Each::of(
                world,
                &Val::tuple([text("finish_reason"), text("reasoning")]),
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                col = thing_6;
                if world
                    .is_true(&{
                        value = item(world, &row, &col).await?;
                        value.clone()
                    })
                    .await?
                {
                    put_item(world, &msg, &col, value.clone()).await?;
                }
            }
            let mut reasoning = Val::None;
            if !{
                reasoning = item(world, &row, &text("reasoning_content")).await?;
                reasoning.clone()
            }
            .is_none()
            {
                put_item(world, &msg, &text("reasoning_content"), reasoning.clone()).await?;
            }
            let mut each_7 = Each::of(
                world,
                &Val::tuple([
                    text("reasoning_details"),
                    text("codex_reasoning_items"),
                    text("codex_message_items"),
                ]),
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                col = thing_8;
                if world
                    .is_true(&{
                        value = item(world, &row, &col).await?;
                        value.clone()
                    })
                    .await?
                {
                    put_item(
                        world,
                        &msg,
                        &col,
                        call(
                            world,
                            "persistence.sqlite.conversation._store.messages:_json_or",
                            Args::new([value.clone(), Val::None, {
                                let mut shown_9 = String::new();
                                shown_9.push_str("Failed to deserialize ");
                                shown_9 += &shown(world, &col, ' ', "").await?;
                                shown_9.push_str(", falling back to None");
                                Val::from(shown_9)
                            }]),
                        )
                        .await?,
                    )
                    .await?;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.messages:_rows_to_conversation`
fn rows_to_conversation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let session_id = locals.take("session_id");
        let include_ancestors = locals.take("include_ancestors");
        let repair_alternation = locals.take("repair_alternation");
        let include_row_ids = locals.take("include_row_ids");
        let include_summary_markers = locals.take("include_summary_markers");
        let strip_background_review_harness = world
            .look_up("persistence.sqlite.conversation._store.core:_strip_background_review_harness")
            .await?;
        let strip_stale_tool_call_markers = world
            .look_up("persistence.sqlite.conversation._store.core:_strip_stale_tool_call_markers")
            .await?;
        let transcript_row_snapshot = world
            .look_up(
                "persistence.sqlite.conversation._store.transcript_repair:transcript_row_snapshot",
            )
            .await?;
        let stamp_snapshot = {
            let first_1 = repair_alternation.clone();
            if world.is_true(&first_1).await? {
                Val::Bool(!world.is_true(&include_row_ids).await?)
            } else {
                first_1
            }
        };
        let mut messages = list(vec![]);
        let replay_index = if world.is_true(&include_ancestors).await? {
            call(
                world,
                "persistence.sqlite.conversation._store.messages:ReplayUserIndex",
                Args::default(),
            )
            .await?
        } else {
            Val::None
        };
        let tool_uid_index = NewDict::default().done();
        let unindexed_tool_owners = list(vec![]);
        let mut shape = Val::None;
        let mut indexable = Val::Bool(false);
        let mut keys = Val::None;
        let mut owner = Val::None;
        let mut tool_uid = Val::None;
        let mut each_2 = Each::of(world, &rows).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let mut row = thing_3;
            if is_same(
                &call(world, "builtins:type", Args::new([row.clone()])).await?,
                &world.look_up("sqlite3:Row").await?,
            ) {
                if !equal(
                    world,
                    &{
                        keys = world.call(&row, "keys", Args::default()).await?;
                        keys.clone()
                    },
                    &shape,
                )
                .await?
                {
                    let [part_7, part_8] = unpack(
                        world,
                        &Val::tuple([
                            keys.clone(),
                            Val::Bool(
                                equal(
                                    world,
                                    &call(
                                        world,
                                        "builtins:len",
                                        Args::new([set(world, {
                                            let mut all_4 = Vec::new();
                                            let mut each_5 = Each::of(world, &keys).await?;
                                            while let Some(thing_6) = each_5.next(world).await? {
                                                let key = thing_6;
                                                all_4.push(
                                                    world
                                                        .call(&key, "lower", Args::default())
                                                        .await?,
                                                );
                                            }
                                            all_4
                                        })
                                        .await?]),
                                    )
                                    .await?,
                                    &call(world, "builtins:len", Args::new([keys.clone()])).await?,
                                )
                                .await?,
                            ),
                        ]),
                    )
                    .await?;
                    shape = part_7;
                    indexable = part_8;
                }
                if world.is_true(&indexable).await? {
                    row = call(
                        world,
                        "persistence.sqlite.conversation._store.messages:_RowIndex",
                        Args::new([row.clone(), keys.clone()]),
                    )
                    .await?;
                }
            }
            let role = item(world, &row, &text("role")).await?;
            let content = call(
                world,
                "persistence.sqlite.conversation._store.messages:_loaded_view_content",
                Args::new([
                    role.clone(),
                    call(
                        world,
                        "persistence.sqlite.conversation._store.messages:_decode_content",
                        Args::new([item(world, &row, &text("content")).await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
            let msg = {
                let new_9 = NewDict::default();
                new_9.put(text("role"), role.clone());
                new_9.put(text("content"), content.clone());
                new_9.put(world.look_up("persistence.sqlite.conversation._store.messages:_DB_PERSISTED_MARKER_KEY").await?, Val::Bool(true));
                new_9.done()
            };
            if world.is_true(&stamp_snapshot).await? {
                let new_10 = world
                    .call(
                        &transcript_row_snapshot,
                        "__call__",
                        Args::new([row.clone()]),
                    )
                    .await?;
                put_item(
                    world,
                    &msg,
                    &world
                        .look_up("persistence.sqlite.conversation._store.messages:DB_ROW_SNAPSHOT")
                        .await?,
                    new_10,
                )
                .await?;
            }
            if world.is_true(&include_row_ids).await?
                && (!item(world, &row, &text("id")).await?.is_none())
            {
                put_item(
                    world,
                    &msg,
                    &text("_row_id"),
                    item(world, &row, &text("id")).await?,
                )
                .await?;
            }
            call(
                world,
                "persistence.sqlite.conversation._store.messages:_restore_identity_columns",
                Args::new([row.clone(), msg.clone()]),
            )
            .await?;
            call(
                world,
                "persistence.sqlite.conversation._store.messages:_restore_optional_columns",
                Args::new([row.clone(), msg.clone(), include_summary_markers.clone()]),
            )
            .await?;
            if equal(world, &role, &text("assistant")).await? {
                if world
                    .is_true(
                        &world
                            .call(&msg, "get", Args::new([text("tool_calls")]))
                            .await?,
                    )
                    .await?
                {
                    world
                        .call(&unindexed_tool_owners, "append", Args::new([msg.clone()]))
                        .await?;
                }
            } else if equal(world, &role, &text("user")).await? {
                world
                    .call(&tool_uid_index, "clear", Args::default())
                    .await?;
                world
                    .call(&unindexed_tool_owners, "clear", Args::default())
                    .await?;
            } else if (equal(world, &role, &text("tool")).await?)
                && !(world
                    .is_true(&item(world, &row, &text("tool_call_uid")).await?)
                    .await?)
                && world
                    .is_true(&item(world, &row, &text("tool_call_id")).await?)
                    .await?
            {
                let mut each_11 = Each::of(world, &unindexed_tool_owners).await?;
                while let Some(thing_12) = each_11.next(world).await? {
                    owner = thing_12;
                    call(
                        world,
                        "persistence.sqlite.conversation._store.messages:index_tool_call_uids",
                        Args::new([tool_uid_index.clone(), owner.clone()]),
                    )
                    .await?;
                }
                world
                    .call(&unindexed_tool_owners, "clear", Args::default())
                    .await?;
                if world
                    .is_true(&{
                        tool_uid = call(
                            world,
                            "persistence.sqlite.conversation._store.messages:resolve_tool_call_uid",
                            Args::new([
                                tool_uid_index.clone(),
                                item(world, &row, &text("tool_call_id")).await?,
                            ]),
                        )
                        .await?;
                        tool_uid.clone()
                    })
                    .await?
                {
                    let new_13 = tool_uid.clone();
                    put_item(
                        world,
                        &msg,
                        &world
                            .look_up(
                                "persistence.sqlite.conversation._store.messages:TOOL_CALL_UID",
                            )
                            .await?,
                        new_13,
                    )
                    .await?;
                }
            }
            if !replay_index.is_none()
                && world
                    .is_true(
                        &world
                            .call(
                                &replay_index,
                                "skip",
                                Args::new([messages.clone(), msg.clone()]),
                            )
                            .await?,
                    )
                    .await?
            {
                continue;
            }
            world
                .call(&messages, "append", Args::new([msg.clone()]))
                .await?;
        }
        messages = world
            .call(
                &strip_stale_tool_call_markers,
                "__call__",
                Args::new([world
                    .call(
                        &strip_background_review_harness,
                        "__call__",
                        Args::new([messages.clone()]),
                    )
                    .await?]),
            )
            .await?;
        if world.is_true(&repair_alternation).await? && world.is_true(&messages).await? {
            let repair_message_sequence = world
                .look_up("session_rules.turns:repair_message_sequence")
                .await?;
            let repaired = world
                .call(
                    &repair_message_sequence,
                    "__call__",
                    Args::new([Val::None, messages.clone()]),
                )
                .await?;
            if world.is_true(&repaired).await? {
                world.call(&world.look_up("persistence.sqlite.conversation._store.messages:logger").await?, "info", Args::new([text("Repaired %d message-alternation violation(s) while restoring session %s — durable transcript kept them, see repair_message_sequence"), repaired.clone(), session_id.clone()])).await?;
            }
        }
        Ok(messages.clone())
    })
}

/// `persistence.sqlite.conversation._store.messages:get_resume_conversations`
fn get_resume_conversations(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        item(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.messages:resume_projections",
                Args::new([holder.clone(), session_id.clone()])
                    .with("with_ancestor_prefix", Val::Bool(false)),
            )
            .await?,
            &slice(world, Val::None, Val::Int(2), Val::None).await?,
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.messages:resume_projections`
fn resume_projections(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let with_ancestor_prefix = locals.take("with_ancestor_prefix");
        let segments = call(
            world,
            "persistence.sqlite.conversation._store.messages:_resume_lineage_ids",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        let rows = call(
            world,
            "persistence.sqlite.conversation._store.messages:_fetch_conversation_rows",
            Args::new([holder.clone(), segments.clone(), text("")])
                .with("with_session_id", Val::Bool(true))
                .with("with_compacted", Val::Bool(true)),
        )
        .await?;
        let model_history = call(
            world,
            "persistence.sqlite.conversation._store.messages:_rows_to_conversation",
            Args::new([
                holder.clone(),
                list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &rows).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let r = thing_3;
                        if !((equal(
                            world,
                            &item(world, &r, &text("session_id")).await?,
                            &session_id,
                        )
                        .await?)
                            && world
                                .is_true(&item(world, &r, &text("active")).await?)
                                .await?
                            && (!equal(
                                world,
                                &item(world, &r, &text("role")).await?,
                                &text("session_meta"),
                            )
                            .await?))
                        {
                            continue;
                        }
                        all_1.push(r.clone());
                    }
                    all_1
                }),
            ])
            .with("session_id", session_id.clone())
            .with("include_ancestors", Val::Bool(false))
            .with("repair_alternation", Val::Bool(true))
            .with("include_row_ids", Val::Bool(true))
            .with("include_summary_markers", Val::Bool(true)),
        )
        .await?;
        let display_rows = call(
            world,
            "persistence.sqlite.conversation._store.messages:_dedupe_display_generations",
            Args::new([holder.clone(), rows.clone()]).with("drop_removed", Val::Bool(true)),
        )
        .await?;
        let display_history = call(
            world,
            "persistence.sqlite.conversation._store.messages:_rows_to_conversation",
            Args::new([holder.clone(), display_rows.clone()])
                .with("session_id", session_id.clone())
                .with(
                    "include_ancestors",
                    Val::Bool(
                        ordered(
                            world,
                            &call(world, "builtins:len", Args::new([segments.clone()])).await?,
                            &Val::Int(1),
                            std::cmp::Ordering::is_gt,
                        )
                        .await?,
                    ),
                )
                .with("repair_alternation", Val::Bool(false))
                .with("include_row_ids", Val::Bool(true)),
        )
        .await?;
        Ok(Val::tuple([
            model_history.clone(),
            display_history.clone(),
            if world.is_true(&with_ancestor_prefix).await? {
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_ancestor_prefix_from_rows",
                    Args::new([holder.clone(), session_id.clone(), display_rows.clone()]),
                )
                .await?
            } else {
                Val::None
            },
        ]))
    })
}

/// `persistence.sqlite.conversation._store.messages:_resume_lineage_ids`
fn resume_lineage_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let is_compression_child_row = world
            .look_up("persistence.sqlite.conversation._store.compression:_is_compression_child_row")
            .await?;
        let get_session = world
            .look_up("persistence.sqlite.conversation._store.sessions:get_session")
            .await?;
        if !world.is_true(&session_id).await? {
            return Ok(list(vec![session_id.clone()]));
        }
        let session = world
            .call(
                &get_session,
                "__call__",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
        if !world.is_true(&session).await? || world.is_true(&call(world, "persistence.sqlite.conversation._store.messages:_is_explicit_fork_child_row", Args::new([holder.clone(), session.clone()])).await?).await? {
return Ok(list(vec![session_id.clone()]));
}
        let chain = list(vec![session_id.clone()]);
        let mut current = session.clone();
        let seen = set(world, vec![session_id.clone()]).await?;
        while ordered(
            world,
            &call(world, "builtins:len", Args::new([chain.clone()])).await?,
            &Val::Int(100),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            if !(world
                .is_true(
                    &world
                        .call(
                            &is_compression_child_row,
                            "__call__",
                            Args::new([holder.clone(), current.clone()]),
                        )
                        .await?,
                )
                .await?)
            {
                break;
            }
            let parent = world
                .call(
                    &get_session,
                    "__call__",
                    Args::new([
                        holder.clone(),
                        item(world, &current, &text("parent_session_id")).await?,
                    ]),
                )
                .await?;
            if !world.is_true(&parent).await?
                || (contains(world, &seen, &item(world, &parent, &text("id")).await?).await?)
            {
                break;
            }
            world
                .call(
                    &seen,
                    "add",
                    Args::new([item(world, &parent, &text("id")).await?]),
                )
                .await?;
            world
                .call(
                    &chain,
                    "append",
                    Args::new([item(world, &parent, &text("id")).await?]),
                )
                .await?;
            current = parent.clone();
        }
        call(
            world,
            "builtins:list",
            Args::new([call(world, "builtins:reversed", Args::new([chain.clone()])).await?]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.messages:_resume_count_scope`
fn resume_count_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let tip_only = locals.take("tip_only");
        if world.is_true(&tip_only).await? {
            return Ok(Val::tuple([
                list(vec![session_id.clone()]),
                text("active = 1"),
            ]));
        }
        Ok(Val::tuple([
            call(
                world,
                "persistence.sqlite.conversation._store.messages:_resume_lineage_ids",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?,
            text("(active = 1 OR compacted = 1)"),
        ]))
    })
}

/// `persistence.sqlite.conversation._store.messages:assert_resume_safe`
fn assert_resume_safe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let max_messages = locals.take("max_messages");
        let tip_only = locals.take("tip_only");
        let sessionresumetoolargeerror = world
            .look_up("persistence.sqlite.conversation._store.core:SessionResumeTooLargeError")
            .await?;
        if ordered(
            world,
            &max_messages,
            &Val::Int(0),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("max_messages must be non-negative")]),
                )
                .await?,
            )
            .await);
        }
        if equal(world, &max_messages, &Val::Int(0)).await? {
            return Ok(Val::Int(0));
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.messages:_resume_count_scope",
                Args::new([holder.clone(), session_id.clone(), tip_only.clone()]),
            )
            .await?,
        )
        .await?;
        let session_ids = part_1;
        let active_clause = part_2;
        let count_row = world
            .call(
                &holder,
                "_read_one",
                Args::new([
                    {
                        let mut shown_3 = String::new();
                        shown_3.push_str(
                            "SELECT COUNT(*) FROM (SELECT 1 FROM messages WHERE session_id IN (",
                        );
                        shown_3 += &shown(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.conversation._store.messages:_placeholders",
                                Args::new([session_ids.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_3.push_str(") AND ");
                        shown_3 += &shown(world, &active_clause, ' ', "").await?;
                        shown_3.push_str(" LIMIT ?)");
                        Val::from(shown_3)
                    },
                    Val::tuple({
                        let mut all_4 = Vec::new();
                        all_4.extend(world.items(&session_ids).await?);
                        all_4.push(op(world, Op::Add, &max_messages, &Val::Int(1)).await?);
                        all_4
                    }),
                ]),
            )
            .await?;
        let message_count = if !count_row.is_none() {
            call(
                world,
                "builtins:int",
                Args::new([item(world, &count_row, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::Int(0)
        };
        if ordered(
            world,
            &message_count,
            &max_messages,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &world
                    .call(
                        &sessionresumetoolargeerror,
                        "__call__",
                        Args::new([message_count.clone(), max_messages.clone()]).with(
                            "scope",
                            if world.is_true(&tip_only).await? {
                                text("in its tip segment")
                            } else {
                                text("across its lineage")
                            },
                        ),
                    )
                    .await?,
            )
            .await);
        }
        Ok(message_count.clone())
    })
}

/// `persistence.sqlite.conversation._store.messages:get_ancestor_display_prefix`
fn get_ancestor_display_prefix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let session_ids = call(
            world,
            "persistence.sqlite.conversation._store.messages:_resume_lineage_ids",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([session_ids.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(list(vec![]));
        }
        let rows = call(
            world,
            "persistence.sqlite.conversation._store.messages:_dedupe_display_generations",
            Args::new([
                holder.clone(),
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages:_fetch_conversation_rows",
                    Args::new([holder.clone(), session_ids.clone(), text("")])
                        .with("with_session_id", Val::Bool(true))
                        .with("with_compacted", Val::Bool(true)),
                )
                .await?,
            ])
            .with("drop_removed", Val::Bool(true)),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.messages:_ancestor_prefix_from_rows",
            Args::new([holder.clone(), session_id.clone(), rows.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.messages:_ancestor_prefix_from_rows`
fn ancestor_prefix_from_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let rows = locals.take("rows");
        let ancestor_ids = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &rows).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                if !((!equal(
                    world,
                    &item(world, &row, &text("session_id")).await?,
                    &session_id,
                )
                .await?)
                    && (!item(world, &row, &text("id")).await?.is_none()))
                {
                    continue;
                }
                all_1.push(
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &row, &text("id")).await?]),
                    )
                    .await?,
                );
            }
            all_1
        })
        .await?;
        if !world.is_true(&ancestor_ids).await? {
            return Ok(list(vec![]));
        }
        let lineage = call(
            world,
            "persistence.sqlite.conversation._store.messages:_rows_to_conversation",
            Args::new([holder.clone(), rows.clone()])
                .with("session_id", session_id.clone())
                .with("include_ancestors", Val::Bool(true))
                .with("repair_alternation", Val::Bool(false))
                .with("include_row_ids", Val::Bool(true)),
        )
        .await?;
        Ok(list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &lineage).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let message = thing_6;
                if !(contains(
                    world,
                    &ancestor_ids,
                    &world
                        .call(&message, "get", Args::new([text("_row_id")]))
                        .await?,
                )
                .await?)
                {
                    continue;
                }
                all_4.push({
                    let new_7 = NewDict::default();
                    let mut each_8 = Each::of(
                        world,
                        &world.call(&message, "items", Args::default()).await?,
                    )
                    .await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        let [part_10, part_11] = unpack(world, &thing_9).await?;
                        let k = part_10;
                        let v = part_11;
                        if !(!equal(world, &k, &text("_row_id")).await?) {
                            continue;
                        }
                        new_7.put(k.clone(), v.clone());
                    }
                    new_7.done()
                });
            }
            all_4
        }))
    })
}

/// `persistence.sqlite.conversation._store.messages:get_conversation_root`
fn get_conversation_root(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let session_lineage_root_to_tip = world
            .look_up("persistence.sqlite.conversation._store.sessions:_session_lineage_root_to_tip")
            .await?;
        let chain = world
            .call(
                &session_lineage_root_to_tip,
                "__call__",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
        Ok(
            if world.is_true(&chain).await?
                && world
                    .is_true(&item(world, &chain, &Val::Int(0)).await?)
                    .await?
            {
                item(world, &chain, &Val::Int(0)).await?
            } else {
                session_id.clone()
            },
        )
    })
}

/// `persistence.sqlite.conversation._store.messages:get_active_message_ids`
fn get_active_message_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.call(&holder, "_read_all", Args::new([world.look_up("persistence.sqlite.conversation._store.messages:_ACTIVE_IDS_SQL").await?, Val::tuple([session_id.clone()])])).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &row, &Val::Int(0)).await?]),
                    )
                    .await?,
                );
            }
            all_1
        }))
    })
}

/// `persistence.sqlite.conversation._store.messages:_active_transcript_counts`
fn active_transcript_counts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT tool_calls FROM messages WHERE session_id = ? AND active = 1"), Val::tuple([session_id.clone()])])).await?, "fetchall", Args::default()).await?;
        Ok(Val::tuple([
            call(world, "builtins:len", Args::new([rows.clone()])).await?,
            call(
                world,
                "builtins:sum",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &rows).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let row = thing_3;
                        all_1.push(
                            call(
                                world,
                                "persistence.sqlite.conversation._store.messages:_tool_calls_len",
                                Args::new([item(world, &row, &Val::Int(0)).await?])
                                    .with("scalar", Val::Int(1)),
                            )
                            .await?,
                        );
                    }
                    all_1
                })]),
            )
            .await?,
        ]))
    })
}

/// `persistence.sqlite.conversation._store.messages:_split_rewind_target`
fn split_rewind_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target_row = locals.take("target_row");
        let expected_target_content = locals.take("expected_target_content");
        let preserve_compaction_handoff = locals.take("preserve_compaction_handoff");
        if !(world
            .is_true(
                &world
                    .call(&target_row, "get", Args::new([text("active")]))
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("rewind target is not active")]),
                )
                .await?,
            )
            .await);
        }
        let [part_2, part_3] = unpack(world, &call(world, "persistence.sqlite.conversation._store.messages:split_user_originated_turn", Args::new([{ let new_1 = NewDict::default();
new_1.all(&target_row, world).await?;
new_1.put(text("content"), call(world, "persistence.sqlite.conversation._store.messages:_decode_content", Args::new([world.call(&target_row, "get", Args::new([text("content")])).await?])).await?);
new_1.put(text("display_metadata"), call(world, "persistence.sqlite.conversation._store.messages:_decode_display_metadata", Args::new([world.call(&target_row, "get", Args::new([text("display_metadata")])).await?])).await?);
new_1.done() }])).await?).await?;
        let handoff = part_2;
        let live_view = part_3;
        if live_view.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("rewind target is not a user-originated turn")]),
                )
                .await?,
            )
            .await);
        }
        let mut live_content = world
            .call(&live_view, "get", Args::new([text("content")]))
            .await?;
        if world
            .is_instance(&live_content, &world.name("builtins:str")?)
            .await?
        {
            live_content = world
                .call(
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.messages:sanitize_context",
                        Args::new([live_content.clone()]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
        }
        if !expected_target_content.is_none()
            && (!equal(world, &live_content, &expected_target_content).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("rewind target changed before it could be persisted")]),
                )
                .await?,
            )
            .await);
        }
        if world.is_true(&preserve_compaction_handoff).await? && handoff.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "preserve_compaction_handoff requires an active composite carrier",
                    )]),
                )
                .await?,
            )
            .await);
        }
        Ok(if world.is_true(&preserve_compaction_handoff).await? {
            handoff.clone()
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation._store.messages:rewind_to_message`
fn rewind_to_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let target_message_id = locals.shared("target_message_id");
        let preserve_compaction_handoff = locals.shared("preserve_compaction_handoff");
        let expected_active_ids = locals.shared("expected_active_ids");
        let expected_target_content = locals.shared("expected_target_content");
        let rewind_in_transaction = Shared::of(world.look_up("persistence.sqlite.conversation._store.mutation_transcript:rewind_in_transaction").await?);
        let do_ = world.closure(
            "persistence.sqlite.conversation._store.messages:rewind_to_message.<locals>._do",
            &[],
            rewind_to_message_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("expected_active_ids", &expected_active_ids),
                ("expected_target_content", &expected_target_content),
                ("holder", &holder),
                ("preserve_compaction_handoff", &preserve_compaction_handoff),
                ("rewind_in_transaction", &rewind_in_transaction),
                ("session_id", &session_id),
                ("target_message_id", &target_message_id),
            ],
        );
        let [part_1, part_2, part_3, part_4, part_5] = unpack(
            world,
            &world
                .call(&holder.get(), "_execute_write", Args::new([do_.clone()]))
                .await?,
        )
        .await?;
        let target_row = part_1;
        let rewound = part_2;
        let new_head_id = part_3;
        let replacement_message_id = part_4;
        let replacement_message_uid = part_5;
        put_item(
            world,
            &target_row,
            &text("content"),
            call(
                world,
                "persistence.sqlite.conversation._store.messages:_decode_content",
                Args::new([world
                    .call(&target_row, "get", Args::new([text("content")]))
                    .await?]),
            )
            .await?,
        )
        .await?;
        Ok({
            let new_6 = NewDict::default();
            new_6.put(
                text("rewound_count"),
                call(world, "builtins:len", Args::new([rewound.clone()])).await?,
            );
            new_6.put(text("target_message"), target_row.clone());
            new_6.put(text("new_head_id"), new_head_id.clone());
            new_6
                .all(
                    &if world.is_true(&preserve_compaction_handoff.get()).await? {
                        {
                            let new_7 = NewDict::default();
                            new_7.put(
                                text("replacement_message_id"),
                                replacement_message_id.clone(),
                            );
                            new_7.put(
                                text("replacement_message_uid"),
                                replacement_message_uid.clone(),
                            );
                            new_7.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_6.done()
        })
    })
}

/// `persistence.sqlite.conversation._store.messages:rewind_to_message.<locals>._do`
fn rewind_to_message_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let expected_active_ids = locals.shared("expected_active_ids");
        let expected_target_content = locals.shared("expected_target_content");
        let holder = locals.shared("holder");
        let preserve_compaction_handoff = locals.shared("preserve_compaction_handoff");
        let rewind_in_transaction = locals.shared("rewind_in_transaction");
        let session_id = locals.shared("session_id");
        let target_message_id = locals.shared("target_message_id");
        let [part_1, part_2, part_3, part_4] = unpack(
            world,
            &world
                .call(
                    &rewind_in_transaction.get(),
                    "__call__",
                    Args::new([
                        holder.get(),
                        conn.clone(),
                        session_id.get(),
                        target_message_id.get(),
                    ])
                    .with(
                        "preserve_compaction_handoff",
                        preserve_compaction_handoff.get(),
                    )
                    .with("expected_active_ids", expected_active_ids.get())
                    .with("expected_target_content", expected_target_content.get()),
                )
                .await?,
        )
        .await?;
        let target_row = part_1;
        let ids = part_2;
        let head_id = part_3;
        let replacement_id = part_4;
        let replacement_uid = {
            let first_5 = replacement_id.clone();
            if world.is_true(&first_5).await? {
                item(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([
                                        text("SELECT message_uid FROM messages WHERE id = ?"),
                                        Val::tuple([replacement_id.clone()]),
                                    ]),
                                )
                                .await?,
                            "fetchone",
                            Args::default(),
                        )
                        .await?,
                    &Val::Int(0),
                )
                .await?
            } else {
                first_5
            }
        };
        Ok(Val::tuple([
            target_row.clone(),
            ids.clone(),
            head_id.clone(),
            replacement_id.clone(),
            replacement_uid.clone(),
        ]))
    })
}

/// `persistence.sqlite.conversation._store.messages:message_count`
fn message_count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let sql = op(
            world,
            Op::Add,
            &text("SELECT COUNT(*) FROM messages"),
            &if world.is_true(&session_id).await? {
                text(" WHERE session_id = ?")
            } else {
                text("")
            },
        )
        .await?;
        let row = world
            .call(
                &holder,
                "_read_one",
                Args::new([
                    sql.clone(),
                    if world.is_true(&session_id).await? {
                        Val::tuple([session_id.clone()])
                    } else {
                        Val::tuple([])
                    },
                ]),
            )
            .await?;
        Ok(if !row.is_none() {
            call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::Int(0)
        })
    })
}

/// `persistence.sqlite.conversation._store.messages:has_gateway_input_owner`
fn has_gateway_input_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let owner = locals.take("owner");
        Ok(Val::Bool(!world.call(&holder, "_read_one", Args::new([text("SELECT 1 FROM messages WHERE session_id = ? AND role = 'user' AND observed = 0 AND (active = 1 OR compacted = 1) AND CASE WHEN json_valid(display_metadata) THEN json_extract(display_metadata, '$.gateway_input_owner') END = ? LIMIT 1"), Val::tuple([session_id.clone(), owner.clone()])])).await?.is_none()))
    })
}

/// `persistence.sqlite.conversation._store.messages:gateway_input_owner_row`
fn gateway_input_owner_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let owner = locals.take("owner");
        let row = world.call(&holder, "_read_one", Args::new([text("SELECT id FROM messages WHERE session_id = ? AND role = 'user' AND observed = 0 AND active = 1 AND CASE WHEN json_valid(display_metadata) THEN json_extract(display_metadata, '$.gateway_input_owner') END = ? ORDER BY id DESC LIMIT 1"), Val::tuple([session_id.clone(), owner.clone()])])).await?;
        Ok(if row.is_none() {
            Val::None
        } else {
            call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?
        })
    })
}

/// `persistence.sqlite.conversation._store.messages:has_platform_message_id`
fn has_platform_message_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let platform_message_id = locals.take("platform_message_id");
        Ok(Val::Bool(!world.call(&holder, "_read_one", Args::new([text("SELECT 1 FROM messages WHERE session_id = ? AND platform_message_id = ? LIMIT 1"), Val::tuple([session_id.clone(), platform_message_id.clone()])])).await?.is_none()))
    })
}

/// `persistence.sqlite.conversation._store.messages:_is_explicit_fork_child_row`
fn is_explicit_fork_child_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        let include_reset = locals.take("include_reset");
        if equal(
            world,
            &world
                .call(&session, "get", Args::new([text("source")]))
                .await?,
            &text("tool"),
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        let mut cfg = world
            .call(&session, "get", Args::new([text("model_config")]))
            .await?;
        if world
            .is_instance(&cfg, &world.name("builtins:str")?)
            .await?
        {
            let mut done_1 = block(async {
                cfg = call(world, "json:loads", Args::new([cfg.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(
                    world,
                    &error_2,
                    &world.look_up("json:JSONDecodeError").await?,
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
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        if !(world
            .is_instance(&cfg, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut markers = Val::tuple([
            world
                .call(&cfg, "get", Args::new([text("_branched_from")]))
                .await?,
            world
                .call(&cfg, "get", Args::new([text("_delegate_from")]))
                .await?,
        ]);
        if world.is_true(&include_reset).await? {
            markers = change(
                world,
                Op::Add,
                &markers,
                &Val::tuple([world
                    .call(&cfg, "get", Args::new([text("_reset_from")]))
                    .await?]),
            )
            .await?;
        }
        let parent_id = world
            .call(&session, "get", Args::new([text("parent_session_id")]))
            .await?;
        Ok(if world.is_true(&parent_id).await? {
            Val::Bool(contains(world, &markers, &parent_id).await?)
        } else {
            Val::Bool({
                let mut found_3 = false;
                let mut each_5 = Each::of(world, &markers).await?;
                'search_4: while let Some(thing_6) = each_5.next(world).await? {
                    let m = thing_6;
                    if !m.is_none() {
                        found_3 = true;
                        break 'search_4;
                    }
                }
                found_3
            })
        })
    })
}

/// `persistence.sqlite.conversation._store.messages:is_explicit_fork_child`
fn is_explicit_fork_child(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let get_session = world
            .look_up("persistence.sqlite.conversation._store.sessions:get_session")
            .await?;
        let session = world
            .call(
                &get_session,
                "__call__",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
        call(world, "builtins:bool", Args::new([{ let first_1 = session.clone();
if world.is_true(&first_1).await? { call(world, "persistence.sqlite.conversation._store.messages:_is_explicit_fork_child_row", Args::new([holder.clone(), session.clone()])).await? } else { first_1 } }])).await
    })
}

/// `persistence.sqlite.conversation._store.messages:latest_conversation_boundary`
fn latest_conversation_boundary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_key = locals.take("session_key");
        let source = locals.take("source");
        if !world.is_true(&session_key).await? || !world.is_true(&source).await? {
            return Ok(Val::None);
        }
        let row = world.call(&holder, "_read_one", Args::new([text("SELECT generation FROM conversation_generations WHERE source = ? AND session_key = ?"), Val::tuple([source.clone(), session_key.clone()])])).await?;
        let generation =
            if !row.is_none() && (!item(world, &row, &text("generation")).await?.is_none()) {
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &text("generation")).await?]),
                )
                .await?
            } else {
                Val::Int(0)
            };
        Ok(
            if ordered(world, &generation, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                generation.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.conversation._store.messages:purge_stale_tool_call_markers`
fn purge_stale_tool_call_markers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let dry_run = locals.shared("dry_run");
        let backup = locals.take("backup");
        let stale_tool_call_marker_re = Shared::of(
            world
                .look_up("persistence.sqlite.conversation._store.core:_STALE_TOOL_CALL_MARKER_RE")
                .await?,
        );
        let find_affected = Shared::of(world.closure("persistence.sqlite.conversation._store.messages:purge_stale_tool_call_markers.<locals>._find_affected", &[], purge_stale_tool_call_markers_find_affected, vec![Param { name: "conn", kind: "", default: None }], &[("_STALE_TOOL_CALL_MARKER_RE", &stale_tool_call_marker_re)]));
        let result = world.closure("persistence.sqlite.conversation._store.messages:purge_stale_tool_call_markers.<locals>._result", &[], purge_stale_tool_call_markers_result, vec![Param { name: "affected", kind: "", default: None }, Param { name: "backup_path", kind: "", default: Some(Val::None) }], &[("dry_run", &dry_run)]);
        let mut conn = Val::None;
        let mut affected_ids = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            conn = entered_3;
            affected_ids = world
                .call(&find_affected.get(), "__call__", Args::new([conn.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if world.is_true(&dry_run.get()).await? || !world.is_true(&affected_ids).await? {
            return world
                .call(&result, "__call__", Args::new([affected_ids.clone()]))
                .await;
        }
        let mut backup_path = Val::None;
        if world.is_true(&backup).await? {
            let datetime = world.look_up("datetime").await?;
            let stamp = world
                .call(
                    &world
                        .call(
                            &world.get(&datetime, "datetime").await?,
                            "now",
                            Args::default(),
                        )
                        .await?,
                    "strftime",
                    Args::new([text("%Y%m%d_%H%M%S")]),
                )
                .await?;
            backup_path = call(
                world,
                "builtins:str",
                Args::new([world
                    .call(
                        &world.get(&holder, "db_path").await?,
                        "with_name",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4 +=
                                &shown(world, &world.get(&holder, "db_path.name").await?, ' ', "")
                                    .await?;
                            shown_4.push_str(".pre-clean-markers-backup-");
                            shown_4 += &shown(world, &stamp, ' ', "").await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?]),
            )
            .await?;
            let scope_5 = world.get(&holder, "_lock").await?;
            enter(world, &scope_5).await?;
            let done_6 = block(async {
                conn = world.get(&holder, "_conn").await?;
                if conn.is_none() {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "sqlite3:ProgrammingError",
                            Args::new([{
                                let mut shown_7 = String::new();
                                shown_7.push_str("SessionDB for ");
                                shown_7 +=
                                    &shown(world, &world.get(&holder, "db_path").await?, ' ', "")
                                        .await?;
                                shown_7.push_str(" is closed");
                                Val::from(shown_7)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("VACUUM INTO ?"), Val::tuple([backup_path.clone()])]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_5, done_6).await?;
            world
                .call(
                    &world
                        .look_up("persistence.sqlite.conversation._store.messages:logger")
                        .await?,
                    "info",
                    Args::new([
                        text("Backed up state.db to %s before clean-markers write"),
                        backup_path.clone(),
                    ]),
                )
                .await?;
        }
        let do_ = world.closure("persistence.sqlite.conversation._store.messages:purge_stale_tool_call_markers.<locals>._do", &[], purge_stale_tool_call_markers_do, vec![Param { name: "conn", kind: "", default: None }], &[("_find_affected", &find_affected)]);
        affected_ids = world
            .call(&holder, "_execute_write", Args::new([do_.clone()]))
            .await?;
        if world.is_true(&affected_ids).await? {
            world.call(&world.look_up("persistence.sqlite.conversation._store.messages:logger").await?, "info", Args::new([text("Permanently cleared %d stale tool-call marker row(s) in state.db (#78148)"), call(world, "builtins:len", Args::new([affected_ids.clone()])).await?])).await?;
        }
        world
            .call(
                &result,
                "__call__",
                Args::new([affected_ids.clone(), backup_path.clone()]),
            )
            .await
    })
}

/// `persistence.sqlite.conversation._store.messages:purge_stale_tool_call_markers.<locals>._find_affected`
fn purge_stale_tool_call_markers_find_affected(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let stale_tool_call_marker_re = locals.shared("_STALE_TOOL_CALL_MARKER_RE");
        let cursor = world.call(&conn, "execute", Args::new([text("SELECT id, content FROM messages WHERE role = 'assistant' AND tool_calls IS NOT NULL AND tool_calls != ''")])).await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world.call(&cursor, "fetchall", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                if !(world
                    .is_instance(
                        &item(world, &row, &text("content")).await?,
                        &world.name("builtins:str")?,
                    )
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &stale_tool_call_marker_re.get(),
                                    "fullmatch",
                                    Args::new([world
                                        .call(
                                            &item(world, &row, &text("content")).await?,
                                            "strip",
                                            Args::default(),
                                        )
                                        .await?]),
                                )
                                .await?,
                        )
                        .await?)
                {
                    continue;
                }
                all_1.push(item(world, &row, &text("id")).await?);
            }
            all_1
        }))
    })
}

/// `persistence.sqlite.conversation._store.messages:purge_stale_tool_call_markers.<locals>._result`
fn purge_stale_tool_call_markers_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let affected = locals.take("affected");
        let backup_path = locals.take("backup_path");
        let dry_run = locals.shared("dry_run");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("dry_run"), dry_run.get());
            new_1.put(
                text("rows_affected"),
                call(world, "builtins:len", Args::new([affected.clone()])).await?,
            );
            new_1.put(text("row_ids"), affected.clone());
            new_1.put(text("backup_path"), backup_path.clone());
            new_1.done()
        })
    })
}

/// `persistence.sqlite.conversation._store.messages:purge_stale_tool_call_markers.<locals>._do`
fn purge_stale_tool_call_markers_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let find_affected = locals.shared("_find_affected");
        let ids = world
            .call(&find_affected.get(), "__call__", Args::new([conn.clone()]))
            .await?;
        if world.is_true(&ids).await? {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("UPDATE messages SET content = '' WHERE id IN (");
                            shown_1 += &shown(
                                world,
                                &call(
                                    world,
                                    "persistence.sqlite.conversation._store.messages:_placeholders",
                                    Args::new([ids.clone()]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_1.push_str(")");
                            Val::from(shown_1)
                        },
                        ids.clone(),
                    ]),
                )
                .await?;
        }
        Ok(ids.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.messages:_bump_conversation_generation",
        bump_conversation_generation
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_encode_content",
        encode_content
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_decode_content",
        decode_content
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_encode_display_metadata",
        encode_display_metadata
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_decode_display_metadata",
        decode_display_metadata
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_reasoning_json_text",
        reasoning_json_text
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_check_transcript_write_guards",
        check_transcript_write_guards
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_message_row_params",
        message_row_params
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_stamp_tool_call_uids",
        stamp_tool_call_uids
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_serialized_message_row",
        serialized_message_row
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_decoded_repair_row",
        decoded_repair_row
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_bump_session_counters",
        bump_session_counters
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:append_message",
        append_message
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:append_message.<locals>._do",
        append_message_do
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:append_messages_batch",
        append_messages_batch
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:append_messages_batch.<locals>.<lambda>",
        append_messages_batch_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_append_messages_in_transaction",
        append_messages_in_transaction
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_append_messages_in_transaction.<locals>.<lambda>",
        append_messages_in_transaction_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_execute_transcript_write",
        execute_transcript_write
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_execute_transcript_write.<locals>._restore",
        execute_transcript_write_restore
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_execute_transcript_write.<locals>._attempt",
        execute_transcript_write_attempt
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:set_latest_matching_message_display_kind",
        set_latest_matching_message_display_kind
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:set_latest_matching_message_display_kind.<locals>._do",
        set_latest_matching_message_display_kind_do
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_reaction_list",
        reaction_list
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:set_message_reaction",
        set_message_reaction
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:set_message_reaction.<locals>._do",
        set_message_reaction_do
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_reaction_row_query",
        reaction_row_query
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:take_unseen_reactions",
        take_unseen_reactions
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:take_unseen_reactions.<locals>._do",
        take_unseen_reactions_do
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:latest_message_row_id",
        latest_message_row_id
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:latest_conversation_role",
        latest_conversation_role
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:get_message_role",
        get_message_role
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_insert_message_rows",
        insert_message_rows
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_prune_shadowed_checkpoints",
        prune_shadowed_checkpoints
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_drop_shadowed_checkpoint_rows",
        drop_shadowed_checkpoint_rows
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:replace_messages",
        replace_messages
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:replace_messages.<locals>._do",
        replace_messages_do
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:clear_messages",
        clear_messages
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:clear_messages.<locals>._do",
        clear_messages_do
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:replace_messages_in_transaction",
        replace_messages_in_transaction
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_row_identity",
        row_identity
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_stamp_kept_live_prefix",
        stamp_kept_live_prefix
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_loaded_view_content",
        loaded_view_content
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:get_active_message_watermark",
        get_active_message_watermark
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_tail_rows_after_watermark",
        tail_rows_after_watermark
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_clone_message_rows",
        clone_message_rows
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_archive_named_rows",
        archive_named_rows
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:archive_and_compact",
        archive_and_compact
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:archive_and_compact.<locals>.<lambda>",
        archive_and_compact_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_archive_and_compact_on_conn",
        archive_and_compact_on_conn
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_message_column_names",
        message_column_names
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:set_user_message_content",
        set_user_message_content
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:deactivate_message",
        deactivate_message
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:resolve_active_row_id",
        resolve_active_row_id
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:deactivate_messages_by_display_kind",
        deactivate_messages_by_display_kind
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_display_dedupe_key",
        display_dedupe_key
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_is_model_only_row",
        is_model_only_row
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_display_identity",
        display_identity
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_restated_uids",
        restated_uids
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_fold_summary_carrier",
        fold_summary_carrier
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_dedupe_display_generations",
        dedupe_display_generations
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_reconcile_display_orders",
        reconcile_display_orders
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_ensure_display_order",
        ensure_display_order
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_ensure_display_order.<locals>._do",
        ensure_display_order_do
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_row_to_message_dict",
        row_to_message_dict
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_display_rows_from_conn",
        display_rows_from_conn
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_display_rows_from_conn.<locals>.<lambda>",
        display_rows_from_conn_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:display_message_count",
        display_message_count
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:display_message_count.<locals>.count",
        display_message_count_count
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_display_messages_from_conn",
        display_messages_from_conn
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_active_clause",
        active_clause
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:get_messages",
        get_messages
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:find_pr_url_messages",
        find_pr_url_messages
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:get_messages_around",
        get_messages_around
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:resolve_resume_session_id",
        resolve_resume_session_id
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_fetch_conversation_rows",
        fetch_conversation_rows
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_with_removed_identities",
        with_removed_identities
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_with_removed_identities.<locals>.<lambda>",
        with_removed_identities_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_display_set",
        display_set
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_display_set.<locals>.read",
        display_set_read
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:get_messages_as_conversation",
        get_messages_as_conversation
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:conversation_revision",
        conversation_revision
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_RowIndex.__init__",
        row_index_init
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_RowIndex.__missing__",
        row_index_missing
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_restore_optional_columns",
        restore_optional_columns
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_rows_to_conversation",
        rows_to_conversation
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:get_resume_conversations",
        get_resume_conversations
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:resume_projections",
        resume_projections
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_resume_lineage_ids",
        resume_lineage_ids
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_resume_count_scope",
        resume_count_scope
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:assert_resume_safe",
        assert_resume_safe
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:get_ancestor_display_prefix",
        get_ancestor_display_prefix
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_ancestor_prefix_from_rows",
        ancestor_prefix_from_rows
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:get_conversation_root",
        get_conversation_root
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:get_active_message_ids",
        get_active_message_ids
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_active_transcript_counts",
        active_transcript_counts
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_split_rewind_target",
        split_rewind_target
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:rewind_to_message",
        rewind_to_message
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:rewind_to_message.<locals>._do",
        rewind_to_message_do
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:message_count",
        message_count
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:has_gateway_input_owner",
        has_gateway_input_owner
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:gateway_input_owner_row",
        gateway_input_owner_row
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:has_platform_message_id",
        has_platform_message_id
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:_is_explicit_fork_child_row",
        is_explicit_fork_child_row
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:is_explicit_fork_child",
        is_explicit_fork_child
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:latest_conversation_boundary",
        latest_conversation_boundary
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:purge_stale_tool_call_markers",
        purge_stale_tool_call_markers
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:purge_stale_tool_call_markers.<locals>._find_affected",
        purge_stale_tool_call_markers_find_affected
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:purge_stale_tool_call_markers.<locals>._result",
        purge_stale_tool_call_markers_result
    ),
    code!(
        "persistence.sqlite.conversation._store.messages:purge_stale_tool_call_markers.<locals>._do",
        purge_stale_tool_call_markers_do
    ),
];
