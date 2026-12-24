//! `persistence.sqlite.conversation.sessions` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation.sessions:_stripped`
fn stripped(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
                && world
                    .is_true(&world.call(&value, "strip", Args::default()).await?)
                    .await?
            {
                world.call(&value, "strip", Args::default()).await?
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.conversation.sessions:_json_value`
fn json_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        if !(world
            .is_instance(&text_, &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&text_).await?
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(world, "json:loads", Args::new([text_.clone()])).await?,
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.sessions:_tool_pin`
fn tool_pin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        Ok(
            if world
                .is_instance(&text_, &world.name("builtins:str")?)
                .await?
                && world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .look_up(
                                        "persistence.sqlite.conversation.sessions:_PROMPT_HASH",
                                    )
                                    .await?,
                                "fullmatch",
                                Args::new([text_.clone()]),
                            )
                            .await?,
                    )
                    .await?
            {
                Val::None
            } else {
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:_json_value",
                    Args::new([text_.clone()]),
                )
                .await?
            },
        )
    })
}

/// `persistence.sqlite.conversation.sessions:_ids`
fn ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let values = locals.take("values");
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &values).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let value = thing_3;
                    all_1.push(
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:SessionId",
                            Args::new([value.clone()]),
                        )
                        .await?,
                    );
                }
                all_1
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:_removed`
fn removed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let values = locals.take("values");
        call(
            world,
            "persistence.sqlite.conversation.sessions:_ids",
            Args::new([call(
                world,
                "builtins:tuple",
                Args::new([world
                    .call(
                        &world.name("builtins:dict")?,
                        "fromkeys",
                        Args::new([values.clone()]),
                    )
                    .await?]),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:_listed`
fn listed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let values = locals.take("values");
        Ok(if world.is_true(&values).await? {
            call(world, "builtins:list", Args::new([values.clone()])).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation.sessions:session_record`
fn session_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let config = call(
            world,
            "persistence.sqlite.conversation.sessions:_parse_model_config",
            Args::new([world
                .call(&row, "get", Args::new([text("model_config")]))
                .await?]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .get(
                        &world
                            .look_up("persistence.sqlite.conversation.sessions:SessionLineageKind")
                            .await?,
                        "NONE",
                    )
                    .await?,
                Val::None,
            ]),
        )
        .await?;
        let mut kind = part_1;
        let mut origin_id = part_2;
        let mut each_3 = Each::of(
            world,
            &world
                .look_up("persistence.sqlite.conversation.sessions:_MARKERS")
                .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let key = part_5;
            let marker_kind = part_6;
            if world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.conversation.sessions:_stripped",
                        Args::new([world.call(&config, "get", Args::new([key.clone()])).await?]),
                    )
                    .await?,
                )
                .await?
            {
                let [part_7, part_8] = unpack(
                    world,
                    &Val::tuple([marker_kind.clone(), item(world, &config, &key).await?]),
                )
                .await?;
                kind = part_7;
                origin_id = part_8;
                break;
            }
        }
        let origin = call(
            world,
            "persistence.sqlite.conversation.sessions:_json_value",
            Args::new([world
                .call(&row, "get", Args::new([text("origin_json")]))
                .await?]),
        )
        .await?;
        let started = call(
            world,
            "persistence.sqlite.conversation.sessions:stored_instant",
            Args::new([world
                .call(&row, "get", Args::new([text("started_at")]))
                .await?])
            .with("session_id", item(world, &row, &text("id")).await?)
            .with("field", text("started_at")),
        )
        .await?;
        let ended = call(
            world,
            "persistence.sqlite.conversation.sessions:stored_instant",
            Args::new([world
                .call(&row, "get", Args::new([text("ended_at")]))
                .await?])
            .with("session_id", item(world, &row, &text("id")).await?)
            .with("field", text("ended_at")),
        )
        .await?;
        let mut rf = Val::None;
        let mut bf = Val::None;
        let mut fid = Val::None;
        call(world, "persistence.sqlite.conversation.sessions:SessionRecord", Args::default().with("session_id", call(world, "persistence.sqlite.conversation.sessions:SessionId", Args::new([item(world, &row, &text("id")).await?])).await?).with("source", { let first_9 = world.call(&row, "get", Args::new([text("source")])).await?;
if world.is_true(&first_9).await? { first_9 } else { text("") } }).with("created_source", world.call(&row, "get", Args::new([text("created_source")])).await?).with("user_id", world.call(&row, "get", Args::new([text("user_id")])).await?).with("session_key", world.call(&row, "get", Args::new([text("session_key")])).await?).with("chat_id", world.call(&row, "get", Args::new([text("chat_id")])).await?).with("chat_type", world.call(&row, "get", Args::new([text("chat_type")])).await?).with("thread_id", world.call(&row, "get", Args::new([text("thread_id")])).await?).with("display_name", world.call(&row, "get", Args::new([text("display_name")])).await?).with("origin", if world.is_instance(&origin, &world.look_up("persistence.sqlite.conversation.sessions:Mapping").await?).await? { call(world, "builtins:dict", Args::new([origin.clone()])).await? } else { Val::None }).with("expiry_finalized", call(world, "builtins:bool", Args::new([world.call(&row, "get", Args::new([text("expiry_finalized")])).await?])).await?).with("model", world.call(&row, "get", Args::new([text("model")])).await?).with("model_config", config.clone()).with("system_prompt", world.call(&row, "get", Args::new([text("system_prompt")])).await?).with("system_prompt_hash", world.call(&row, "get", Args::new([text("system_prompt_hash")])).await?).with("parent_session_id", world.call(&row, "get", Args::new([text("parent_session_id")])).await?).with("lineage_kind", kind.clone()).with("reset_from", if world.is_true(&{ rf = call(world, "persistence.sqlite.conversation.sessions:_stripped", Args::new([world.call(&config, "get", Args::new([text("_reset_from")])).await?])).await?; rf.clone() }).await? { call(world, "persistence.sqlite.conversation.sessions:SessionId", Args::new([rf.clone()])).await? } else { Val::None }).with("branched_from", if world.is_true(&{ bf = call(world, "persistence.sqlite.conversation.sessions:_stripped", Args::new([world.call(&config, "get", Args::new([text("_branched_from")])).await?])).await?; bf.clone() }).await? { call(world, "persistence.sqlite.conversation.sessions:SessionId", Args::new([bf.clone()])).await? } else { Val::None }).with("started_at", world.call(&{ let first_10 = started.clone();
if world.is_true(&first_10).await? { first_10 } else { world.look_up("persistence.sqlite.conversation.sessions:UNTRUSTED_INSTANT").await? } }, "timestamp", Args::default()).await?).with("ended_at", if ended.is_none() { Val::None } else { world.call(&ended, "timestamp", Args::default()).await? }).with("end_reason", world.call(&row, "get", Args::new([text("end_reason")])).await?).with("message_count", world.call(&row, "get", Args::new([text("message_count"), Val::Int(0)])).await?).with("tool_call_count", world.call(&row, "get", Args::new([text("tool_call_count"), Val::Int(0)])).await?).with("input_tokens", world.call(&row, "get", Args::new([text("input_tokens"), Val::Int(0)])).await?).with("output_tokens", world.call(&row, "get", Args::new([text("output_tokens"), Val::Int(0)])).await?).with("cache_read_tokens", world.call(&row, "get", Args::new([text("cache_read_tokens"), Val::Int(0)])).await?).with("cache_write_tokens", world.call(&row, "get", Args::new([text("cache_write_tokens"), Val::Int(0)])).await?).with("reasoning_tokens", world.call(&row, "get", Args::new([text("reasoning_tokens"), Val::Int(0)])).await?).with("api_call_count", world.call(&row, "get", Args::new([text("api_call_count"), Val::Int(0)])).await?).with("estimated_cost_usd", world.call(&row, "get", Args::new([text("estimated_cost_usd")])).await?).with("actual_cost_usd", world.call(&row, "get", Args::new([text("actual_cost_usd")])).await?).with("billing_provider", world.call(&row, "get", Args::new([text("billing_provider")])).await?).with("billing_base_url", world.call(&row, "get", Args::new([text("billing_base_url")])).await?).with("billing_mode", world.call(&row, "get", Args::new([text("billing_mode")])).await?).with("cost_status", world.call(&row, "get", Args::new([text("cost_status")])).await?).with("cost_source", world.call(&row, "get", Args::new([text("cost_source")])).await?).with("pricing_version", world.call(&row, "get", Args::new([text("pricing_version")])).await?).with("cwd", world.call(&row, "get", Args::new([text("cwd")])).await?).with("git_branch", world.call(&row, "get", Args::new([text("git_branch")])).await?).with("git_repo_root", world.call(&row, "get", Args::new([text("git_repo_root")])).await?).with("git_metadata_generation", call(world, "builtins:int", Args::new([{ let first_11 = world.call(&row, "get", Args::new([text("git_metadata_generation")])).await?;
if world.is_true(&first_11).await? { first_11 } else { Val::Int(0) } }])).await?).with("title", world.call(&row, "get", Args::new([text("title")])).await?).with("title_source", world.call(&world.look_up("persistence.sqlite.conversation.sessions:_TITLE_SOURCES").await?, "get", Args::new([world.call(&row, "get", Args::new([text("title_source")])).await?])).await?).with("last_activity_at", world.call(&row, "get", Args::new([text("last_activity_at")])).await?).with("last_activity_description", world.call(&row, "get", Args::new([text("last_activity_description")])).await?).with("last_activity_provenance", world.call(&row, "get", Args::new([text("last_activity_provenance")])).await?).with("handoff_state", world.call(&row, "get", Args::new([text("handoff_state")])).await?).with("handoff_platform", world.call(&row, "get", Args::new([text("handoff_platform")])).await?).with("handoff_error", world.call(&row, "get", Args::new([text("handoff_error")])).await?).with("compression_failure_cooldown_until", world.call(&row, "get", Args::new([text("compression_failure_cooldown_until")])).await?).with("compression_failure_error", world.call(&row, "get", Args::new([text("compression_failure_error")])).await?).with("compression_fallback_streak", call(world, "builtins:int", Args::new([{ let first_12 = world.call(&row, "get", Args::new([text("compression_fallback_streak")])).await?;
if world.is_true(&first_12).await? { first_12 } else { Val::Int(0) } }])).await?).with("compression_ineffective_count", call(world, "builtins:int", Args::new([{ let first_13 = world.call(&row, "get", Args::new([text("compression_ineffective_count")])).await?;
if world.is_true(&first_13).await? { first_13 } else { Val::Int(0) } }])).await?).with("compression_recovery_deadline", world.call(&row, "get", Args::new([text("compression_recovery_deadline")])).await?).with("compression_overload_streak", call(world, "builtins:int", Args::new([{ let first_14 = world.call(&row, "get", Args::new([text("compression_overload_streak")])).await?;
if world.is_true(&first_14).await? { first_14 } else { Val::Int(0) } }])).await?).with("profile_name", world.call(&row, "get", Args::new([text("profile_name")])).await?).with("transport_profile", world.call(&row, "get", Args::new([text("transport_profile")])).await?).with("rewind_count", call(world, "builtins:int", Args::new([{ let first_15 = world.call(&row, "get", Args::new([text("rewind_count")])).await?;
if world.is_true(&first_15).await? { first_15 } else { Val::Int(0) } }])).await?).with("archived", call(world, "builtins:bool", Args::new([world.call(&row, "get", Args::new([text("archived")])).await?])).await?).with("auto_archived", call(world, "builtins:bool", Args::new([world.call(&row, "get", Args::new([text("auto_archived")])).await?])).await?).with("pinned", call(world, "builtins:bool", Args::new([world.call(&row, "get", Args::new([text("pinned")])).await?])).await?).with("hidden", call(world, "builtins:bool", Args::new([world.call(&row, "get", Args::new([text("hidden")])).await?])).await?).with("last_read_at", world.call(&row, "get", Args::new([text("last_read_at")])).await?).with("tool_pin", call(world, "persistence.sqlite.conversation.sessions:_tool_pin", Args::new([world.call(&row, "get", Args::new([text("tool_names")])).await?])).await?).with("transcript_revision", call(world, "builtins:int", Args::new([{ let first_16 = world.call(&row, "get", Args::new([text("transcript_revision")])).await?;
if world.is_true(&first_16).await? { first_16 } else { Val::Int(0) } }])).await?).with("runtime_revision", call(world, "builtins:int", Args::new([{ let first_17 = world.call(&row, "get", Args::new([text("runtime_revision")])).await?;
if world.is_true(&first_17).await? { first_17 } else { Val::Int(0) } }])).await?).with("runtime_generation", call(world, "builtins:int", Args::new([{ let first_18 = world.call(&row, "get", Args::new([text("runtime_generation")])).await?;
if world.is_true(&first_18).await? { first_18 } else { Val::Int(0) } }])).await?).with("lineage_origin_id", origin_id.clone()).with("model_config_corrupt", call(world, "persistence.sqlite.conversation.sessions:is_corrupt_model_config", Args::new([world.call(&row, "get", Args::new([text("model_config")])).await?])).await?).with("model_config_json", world.call(&row, "get", Args::new([text("model_config")])).await?).with("origin_json", world.call(&row, "get", Args::new([text("origin_json")])).await?).with("tool_names", world.call(&row, "get", Args::new([text("tool_names")])).await?).with("prompt_cache_clock", world.call(&row, "get", Args::new([text("prompt_cache_clock")])).await?).with("project_id", world.call(&row, "get", Args::new([text("project_id")])).await?).with("fork_after_row_id", if world.is_instance(&{ fid = if contains(world, &config, &text("_fork_after_row_id")).await? { world.call(&config, "get", Args::new([text("_fork_after_row_id")])).await? } else { world.call(&row, "get", Args::new([text("fork_after_row_id")])).await? }; fid.clone() }, &world.name("builtins:int")?).await? && !(world.is_instance(&fid, &world.name("builtins:bool")?).await?) && (ordered(world, &fid, &Val::Int(0), std::cmp::Ordering::is_ge).await?) { fid.clone() } else { Val::None })).await
    })
}

/// `persistence.sqlite.conversation.sessions:_title_refusals`
fn title_refusals(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        let mut done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
let text_ = call(world, "builtins:str", Args::new([exc.clone()])).await?;
let mut held = Val::None;
if world.is_true(&{ held = world.call(&world.look_up("persistence.sqlite.conversation.sessions:_TITLE_HELD").await?, "fullmatch", Args::new([text_.clone()])).await?; held.clone() }).await? {
return Err(raised_from(world, &call(world, "persistence.sqlite.conversation.sessions:TitleConflict", Args::new([item(world, &held, &text("title")).await?, call(world, "persistence.sqlite.conversation.sessions:SessionId", Args::new([item(world, &held, &text("holder")).await?])).await?])).await?, &exc).await);
}
if world.is_true(&world.call(&text_, "startswith", Args::new([world.look_up("persistence.sqlite.conversation.sessions:_CANONICAL_TITLE_LOCKED").await?])).await?).await? {
return Err(raised_from(world, &call(world, "persistence.sqlite.conversation.sessions:CanonicalTitleLocked", Args::new([session_id.clone()])).await?, &exc).await);
}
return Err(error_2.clone());
}).await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.sessions:_optional_list`
fn optional_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let values = locals.take("values");
        Ok(if !values.is_none() {
            call(world, "builtins:list", Args::new([values.clone()])).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation.sessions:_sql_limit`
fn sql_limit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let window = locals.take("window");
        Ok(if world.get(&window, "limit").await?.is_none() {
            Val::Int(-1)
        } else {
            world.get(&window, "limit").await?
        })
    })
}

/// `persistence.sqlite.conversation.sessions:_last_active`
fn last_active(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let value = world
            .call(&row, "get", Args::new([text("last_active")]))
            .await?;
        Ok(if value.is_none() {
            Val::None
        } else {
            call(world, "builtins:float", Args::new([value.clone()])).await?
        })
    })
}

/// `persistence.sqlite.conversation.sessions:_list_entry`
fn list_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let compact = locals.take("compact");
        call(
            world,
            "persistence.sqlite.conversation.sessions:SessionListEntry",
            Args::default()
                .with(
                    "session",
                    call(
                        world,
                        "persistence.sqlite.conversation.sessions:session_record",
                        Args::new([row.clone()]),
                    )
                    .await?,
                )
                .with("preview", {
                    let first_1 = world
                        .call(&row, "get", Args::new([text("preview")]))
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                })
                .with(
                    "unread",
                    if contains(world, &row, &text("unread")).await? {
                        call(
                            world,
                            "builtins:bool",
                            Args::new([item(world, &row, &text("unread")).await?]),
                        )
                        .await?
                    } else {
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:session_unread",
                            Args::new([
                                call(world, "builtins:dict", Args::new([row.clone()])).await?
                            ]),
                        )
                        .await?
                    },
                )
                .with(
                    "last_active",
                    call(
                        world,
                        "persistence.sqlite.conversation.sessions:_last_active",
                        Args::new([row.clone()]),
                    )
                    .await?,
                )
                .with(
                    "lineage_root_id",
                    world
                        .call(&row, "get", Args::new([text("_lineage_root_id")]))
                        .await?,
                )
                .with(
                    "lineage_ids",
                    call(
                        world,
                        "persistence.sqlite.conversation.sessions:_ids",
                        Args::new([{
                            let first_2 = world
                                .call(&row, "get", Args::new([text("_lineage_ids")]))
                                .await?;
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                Val::tuple([])
                            }
                        }]),
                    )
                    .await?,
                )
                .with(
                    "continuation_kind",
                    world
                        .call(&row, "get", Args::new([text("continuation_kind")]))
                        .await?,
                )
                .with("compact", compact.clone())
                .with("first_branch_message", {
                    let first_3 = world
                        .call(&row, "get", Args::new([text("first_branch_message")]))
                        .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        Val::None
                    }
                }),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:_recency_entry`
fn recency_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        call(
            world,
            "persistence.sqlite.conversation.sessions:SessionRecencyEntry",
            Args::default()
                .with(
                    "session",
                    call(
                        world,
                        "persistence.sqlite.conversation.sessions:session_record",
                        Args::new([row.clone()]),
                    )
                    .await?,
                )
                .with(
                    "last_active",
                    call(
                        world,
                        "persistence.sqlite.conversation.sessions:_last_active",
                        Args::new([row.clone()]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:_read_bot_sessions`
fn read_bot_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let subject = locals.take("subject");
        let operator = locals.take("operator");
        let rule = locals.take("rule");
        let hidden_sources = world
            .call(
                &text(","),
                "join",
                Args::new([op(
                    world,
                    Op::Mul,
                    &text("?"),
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world
                            .look_up(
                                "persistence.sqlite.conversation.sessions:INTERNAL_LISTING_SOURCES",
                            )
                            .await?]),
                    )
                    .await?,
                )
                .await?]),
            )
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &if world.is_true(&operator).await? {
                Val::tuple([text(""), Val::tuple([])])
            } else {
                Val::tuple([text("user_id=? AND "), Val::tuple([subject.clone()])])
            },
        )
        .await?;
        let owner_filter = part_1;
        let owner_params = part_2;
        let mut fields = Val::None;
        let scope_3 = world
            .call(
                &holder.get(),
                "_read_ctx",
                Args::default().with("reopen", Val::Bool(false)),
            )
            .await?;
        let entered_5 = enter(world, &scope_3).await?;
        let done_4 = block(async {
let conn = Shared::of(entered_5);
let summary = world.closure("persistence.sqlite.conversation.sessions:_read_bot_sessions.<locals>.summary", &[], read_bot_sessions_summary, vec![Param { name: "root", kind: "", default: None }, Param { name: "tip", kind: "", default: Some(Val::None) }], &[("conn", &conn), ("holder", &holder)]);
fields = { let new_6 = NewDict::default();
new_6.put(text("last_session"), Val::None);
new_6.put(text("worker_session"), Val::None);
new_6.put(text("canonical_session"), Val::None);
new_6.done() };
let canonical = world.call(&world.call(&conn.get(), "execute", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("SELECT * FROM sessions WHERE title=? AND ");
shown_7 += &shown(world, &world.look_up("persistence.sqlite.conversation.sessions:_LOCAL_CHAT").await?, ' ', "").await?;
Val::from(shown_7) }, Val::tuple([text("Bot Chat"), world.look_up("persistence.sqlite.conversation.sessions:LEGACY_PREFIX").await?])])).await?, "fetchone", Args::default()).await?;
if world.is_true(&canonical).await? && (world.is_true(&call(world, "persistence.sqlite.conversation.sessions:same_owner", Args::new([item(world, &canonical, &text("user_id")).await?, subject.clone(), rule.clone()])).await?).await? || world.is_true(&operator).await?) && !(world.is_true(&item(world, &canonical, &text("archived")).await?).await?) {
let head = world.call(&world.look_up("persistence.sqlite.conversation.sessions:BotChatHead").await?, "resolve", Args::new([item(world, &canonical, &text("id")).await?, world.closure("persistence.sqlite.conversation.sessions:_read_bot_sessions.<locals>.<lambda>", &[], read_bot_sessions_lambda, vec![Param { name: "sid", kind: "", default: None }], &[("conn", &conn)]), world.closure("persistence.sqlite.conversation.sessions:_read_bot_sessions.<locals>.<lambda>", &[], read_bot_sessions_lambda_2, vec![Param { name: "ids", kind: "", default: None }], &[("conn", &conn), ("holder", &holder)])])).await?;
let root = { let first_8 = world.call(&world.call(&conn.get(), "execute", Args::new([text("SELECT * FROM sessions WHERE id=?"), Val::tuple([world.get(&head, "owner").await?])])).await?, "fetchone", Args::default()).await?;
if world.is_true(&first_8).await? { first_8 } else { canonical.clone() } };
let chat = world.call(&summary, "__call__", Args::new([root.clone(), world.get(&head, "tip").await?])).await?;
put_item(world, &chat, &text("title"), world.call(&head, "display_title", Args::new([item(world, &root, &text("title")).await?, item(world, &root, &text("end_reason")).await?, item(world, &chat, &text("title")).await?])).await?).await?;
put_item(world, &fields, &text("canonical_session"), chat.clone()).await?;
}
let latest = world.call(&world.call(&conn.get(), "execute", Args::new([{ let mut shown_9 = String::new();
shown_9.push_str("SELECT * FROM sessions WHERE ");
shown_9 += &shown(world, &owner_filter, ' ', "").await?;
shown_9 += &shown(world, &world.look_up("persistence.sqlite.conversation.sessions:_LOCAL_CHAT").await?, ' ', "").await?;
shown_9.push_str(" AND archived=0 AND hidden=0 AND COALESCE(source,'') NOT IN (");
shown_9 += &shown(world, &hidden_sources, ' ', "").await?;
shown_9.push_str(") ORDER BY COALESCE(last_activity_at,started_at) DESC LIMIT 1");
Val::from(shown_9) }, Val::tuple({ let mut all_10 = Vec::new();
all_10.extend(world.items(&owner_params).await?);
all_10.push(world.look_up("persistence.sqlite.conversation.sessions:LEGACY_PREFIX").await?);
all_10.extend(world.items(&world.look_up("persistence.sqlite.conversation.sessions:INTERNAL_LISTING_SOURCES").await?).await?);
all_10 })])).await?, "fetchone", Args::default()).await?;
if world.is_true(&latest).await? && world.is_true(&item(world, &fields, &text("canonical_session")).await?).await? && (equal(world, &item(world, &latest, &text("id")).await?, &item(world, &canonical, &text("id")).await?).await?) {
put_item(world, &fields, &text("last_session"), call(world, "builtins:dict", Args::new([item(world, &fields, &text("canonical_session")).await?])).await?).await?;
} else if world.is_true(&latest).await? {
put_item(world, &fields, &text("last_session"), world.call(&summary, "__call__", Args::new([latest.clone()])).await?).await?;
}
let worker = world.call(&world.call(&conn.get(), "execute", Args::new([{ let mut shown_11 = String::new();
shown_11.push_str("SELECT id, source, title, COALESCE(last_activity_at, started_at) AS last_active FROM sessions WHERE COALESCE(source,'') IN (");
shown_11 += &shown(world, &hidden_sources, ' ', "").await?;
shown_11.push_str(") AND archived=0 AND hidden=0 ORDER BY last_active DESC LIMIT 1");
Val::from(shown_11) }, world.look_up("persistence.sqlite.conversation.sessions:INTERNAL_LISTING_SOURCES").await?])).await?, "fetchone", Args::default()).await?;
if world.is_true(&worker).await? {
put_item(world, &fields, &text("worker_session"), { let new_12 = NewDict::default();
new_12.put(text("id"), item(world, &worker, &text("id")).await?);
new_12.put(text("source"), world.call(&world.call(&{ let first_13 = item(world, &worker, &text("source")).await?;
if world.is_true(&first_13).await? { first_13 } else { text("") } }, "strip", Args::default()).await?, "lower", Args::default()).await?);
new_12.put(text("title"), { let first_14 = item(world, &worker, &text("title")).await?;
if world.is_true(&first_14).await? { first_14 } else { text("") } });
new_12.put(text("last_active"), { let first_15 = item(world, &worker, &text("last_active")).await?;
if world.is_true(&first_15).await? { first_15 } else { Val::Int(0) } });
new_12.done() }).await?;
}
Ok(Flow::Next)
}).await;
        leave(world, &scope_3, done_4).await?;
        Ok(fields.clone())
    })
}

/// `persistence.sqlite.conversation.sessions:_read_bot_sessions.<locals>.summary`
fn read_bot_sessions_summary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let mut tip = locals.take("tip");
        let conn = locals.shared("conn");
        let holder = locals.shared("holder");
        tip = {
            let first_1 = tip.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:_compression_tip_on",
                    Args::new([
                        holder.get(),
                        conn.get(),
                        item(world, &root, &text("id")).await?,
                    ]),
                )
                .await?
            }
        };
        let target = {
            let first_2 = world
                .call(
                    &world
                        .call(
                            &conn.get(),
                            "execute",
                            Args::new([
                                text("SELECT * FROM sessions WHERE id=?"),
                                Val::tuple([tip.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                root.clone()
            }
        };
        let message = world.call(&world.call(&conn.get(), "execute", Args::new([text("SELECT content FROM messages WHERE session_id=? AND active=1 AND role IN ('user','assistant') AND TRIM(COALESCE(content,''))!='' ORDER BY id DESC LIMIT 1"), Val::tuple([tip.clone()])])).await?, "fetchone", Args::default()).await?;
        let text_ = if world.is_true(&message).await? {
            world
                .call(
                    &text(" "),
                    "join",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_3 = item(world, &message, &Val::Int(0)).await?;
                                    if world.is_true(&first_3).await? {
                                        first_3
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                            "split",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?
        } else {
            text("")
        };
        Ok({
            let new_4 = NewDict::default();
            new_4.put(text("id"), item(world, &root, &text("id")).await?);
            new_4.put(text("resolved_id"), tip.clone());
            new_4.put(text("title"), {
                let first_5 = item(world, &target, &text("title")).await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    text("")
                }
            });
            new_4.put(text("root_title"), {
                let first_6 = item(world, &root, &text("title")).await?;
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    text("")
                }
            });
            new_4.put(
                text("preview"),
                if ordered(
                    world,
                    &call(world, "builtins:len", Args::new([text_.clone()])).await?,
                    &Val::Int(80),
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    op(
                        world,
                        Op::Add,
                        &item(
                            world,
                            &text_,
                            &slice(world, Val::None, Val::Int(80), Val::None).await?,
                        )
                        .await?,
                        &text("..."),
                    )
                    .await?
                } else {
                    text_.clone()
                },
            );
            new_4.put(text("started_at"), {
                let first_7 = item(world, &target, &text("started_at")).await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    Val::Int(0)
                }
            });
            new_4.put(text("last_active"), {
                let first_9 = item(world, &target, &text("last_activity_at")).await?;
                if world.is_true(&first_9).await? {
                    first_9
                } else {
                    {
                        let first_8 = item(world, &target, &text("started_at")).await?;
                        if world.is_true(&first_8).await? {
                            first_8
                        } else {
                            Val::Int(0)
                        }
                    }
                }
            });
            new_4.put(text("message_count"), {
                let first_10 = item(world, &target, &text("message_count")).await?;
                if world.is_true(&first_10).await? {
                    first_10
                } else {
                    Val::Int(0)
                }
            });
            new_4.done()
        })
    })
}

/// `persistence.sqlite.conversation.sessions:_read_bot_sessions.<locals>.<lambda>`
fn read_bot_sessions_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sid = locals.take("sid");
        let conn = locals.shared("conn");
        Ok(call(
            world,
            "persistence.sqlite.conversation.sessions:local_lineage_owner",
            Args::new([conn.get(), sid.clone()]),
        )
        .await?)
    })
}

/// `persistence.sqlite.conversation.sessions:_read_bot_sessions.<locals>.<lambda>`
fn read_bot_sessions_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ids = locals.take("ids");
        let conn = locals.shared("conn");
        let holder = locals.shared("holder");
        Ok(world
            .call(
                &world
                    .look_up("persistence.sqlite.conversation.sessions:stored_reads")
                    .await?,
                "current_segments_on",
                Args::new([holder.get(), conn.get(), ids.clone()]),
            )
            .await?)
    })
}

/// `persistence.sqlite.conversation.sessions:_roster_session`
fn roster_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fields = locals.take("fields");
        if fields.is_none() {
            return Ok(Val::None);
        }
        call(
            world,
            "persistence.sqlite.conversation.sessions:RosterSession",
            Args::default()
                .with(
                    "id",
                    call(
                        world,
                        "persistence.sqlite.conversation.sessions:SessionId",
                        Args::new([item(world, &fields, &text("id")).await?]),
                    )
                    .await?,
                )
                .with(
                    "resolved_id",
                    call(
                        world,
                        "persistence.sqlite.conversation.sessions:SessionId",
                        Args::new([item(world, &fields, &text("resolved_id")).await?]),
                    )
                    .await?,
                )
                .with("title", item(world, &fields, &text("title")).await?)
                .with(
                    "root_title",
                    item(world, &fields, &text("root_title")).await?,
                )
                .with("preview", item(world, &fields, &text("preview")).await?)
                .with(
                    "started_at",
                    item(world, &fields, &text("started_at")).await?,
                )
                .with(
                    "last_active",
                    item(world, &fields, &text("last_active")).await?,
                )
                .with(
                    "message_count",
                    item(world, &fields, &text("message_count")).await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.__init__`
fn sqlite_session_repository_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = locals.take("store");
        world.set(&this, "_store", store.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.create`
fn sqlite_session_repository_create(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let spec = locals.take("spec");
        let config = call(
            world,
            "builtins:dict",
            Args::new([{
                let first_1 = world.get(&spec, "model_config").await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    NewDict::default().done()
                }
            }]),
        )
        .await?;
        let mut marker = Val::None;
        if world
            .is_true(&{
                marker = world
                    .call(
                        &world
                            .look_up("persistence.sqlite.conversation.sessions:_MARKER_OF_KIND")
                            .await?,
                        "get",
                        Args::new([world.get(&spec, "lineage_kind").await?]),
                    )
                    .await?;
                marker.clone()
            })
            .await?
        {
            put_item(
                world,
                &config,
                &marker,
                world.get(&spec, "parent_session_id").await?,
            )
            .await?;
        }
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_2 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), world.get(&spec, "session_id").await?]),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            let mut done_4 = block(async {
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:create_session",
                    Args::new([
                        holder.clone(),
                        world.get(&spec, "session_id").await?,
                        world.get(&spec, "source").await?,
                    ])
                    .with("model", world.get(&spec, "model").await?)
                    .with("model_config", {
                        let first_5 = config.clone();
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            Val::None
                        }
                    })
                    .with("system_prompt", world.get(&spec, "system_prompt").await?)
                    .with("user_id", world.get(&spec, "user_id").await?)
                    .with("session_key", world.get(&spec, "session_key").await?)
                    .with("chat_id", world.get(&spec, "chat_id").await?)
                    .with("chat_type", world.get(&spec, "chat_type").await?)
                    .with("thread_id", world.get(&spec, "thread_id").await?)
                    .with(
                        "parent_session_id",
                        world.get(&spec, "parent_session_id").await?,
                    )
                    .with("cwd", world.get(&spec, "cwd").await?)
                    .with("profile_name", world.get(&spec, "profile_name").await?)
                    .with("git_repo_root", world.get(&spec, "git_repo_root").await?)
                    .with(
                        "origin_json",
                        if world.is_true(&world.get(&spec, "origin").await?).await? {
                            call(
                                world,
                                "json:dumps",
                                Args::new([call(
                                    world,
                                    "builtins:dict",
                                    Args::new([world.get(&spec, "origin").await?]),
                                )
                                .await?]),
                            )
                            .await?
                        } else {
                            Val::None
                        },
                    )
                    .with("display_name", world.get(&spec, "display_name").await?)
                    .with(
                        "transport_profile",
                        world.get(&spec, "transport_profile").await?,
                    ),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_4 {
                let error_6 = error_6.clone();
                if takes(
                    world,
                    &error_6,
                    &world
                        .look_up("persistence.sqlite.conversation.sessions:AuthorityRefusal")
                        .await?,
                )
                .await?
                {
                    let exc = Val::from(error_6.clone());
                    done_4 = block(async {
                        if !equal(world, &world.get(&exc, "reason").await?, &text("not_found"))
                            .await?
                        {
                            return Err(error_6.clone());
                        }
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.conversation.sessions:RetiredSessionError",
                                Args::new([
                                    world.get(&spec, "session_id").await?,
                                    text("not_found"),
                                ]),
                            )
                            .await?,
                            &exc,
                        )
                        .await);
                    })
                    .await;
                }
            }
            done_4?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_2, done_3).await?;
        call(
            world,
            "persistence.sqlite.conversation.sessions:SessionId",
            Args::new([world.get(&spec, "session_id").await?]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.end`
fn sqlite_session_repository_end(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let reason = locals.take("reason");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "persistence.sqlite.conversation.sessions:end_session",
                Args::new([holder.clone(), session_id.clone(), reason.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.set_title`
fn sqlite_session_repository_set_title(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let title = locals.take("title");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = call(
                world,
                "persistence.sqlite.conversation.sessions:_title_refusals",
                Args::new([session_id.clone()]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                return Ok(Flow::Return(
                    call(
                        world,
                        "builtins:bool",
                        Args::new([call(
                            world,
                            "persistence.sqlite.conversation.sessions:set_session_title",
                            Args::new([holder.clone(), session_id.clone(), title.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                ));
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.set_auto_title`
fn sqlite_session_repository_set_auto_title(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let title = locals.take("title");
        let source = locals.take("source");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = call(
                world,
                "persistence.sqlite.conversation.sessions:_title_refusals",
                Args::new([session_id.clone()]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                return Ok(Flow::Return(
                    call(
                        world,
                        "builtins:bool",
                        Args::new([call(
                            world,
                            "persistence.sqlite.conversation.sessions:set_auto_title",
                            Args::new([holder.clone(), session_id.clone(), title.clone()])
                                .with("source", world.get(&source, "value").await?),
                        )
                        .await?]),
                    )
                    .await?,
                ));
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.delete`
fn sqlite_session_repository_delete(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let expected_ids = locals.take("expected_ids");
        let expected_display = locals.take("expected_display");
        let refuse_guarded = locals.take("refuse_guarded");
        let include_compression_chain = locals.take("include_compression_chain");
        let media_root = locals.take("media_root");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut removed = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            removed = call(
                world,
                "persistence.sqlite.conversation.sessions:delete_session",
                Args::new([holder.clone(), session_id.clone()])
                    .with(
                        "expected_delete_ids",
                        if !expected_ids.is_none() {
                            call(world, "builtins:list", Args::new([expected_ids.clone()])).await?
                        } else {
                            Val::None
                        },
                    )
                    .with(
                        "expected_display_messages",
                        if !expected_display.is_none() {
                            {
                                let new_3 = NewDict::default();
                                let mut each_4 = Each::of(
                                    world,
                                    &world
                                        .call(&expected_display, "items", Args::default())
                                        .await?,
                                )
                                .await?;
                                while let Some(thing_5) = each_4.next(world).await? {
                                    let [part_6, part_7] = unpack(world, &thing_5).await?;
                                    let sid = part_6;
                                    let messages = part_7;
                                    new_3.put(
                                        sid.clone(),
                                        list({
                                            let mut all_8 = Vec::new();
                                            let mut each_9 = Each::of(world, &messages).await?;
                                            while let Some(thing_10) = each_9.next(world).await? {
                                                let message = thing_10;
                                                all_8.push(
                                                    call(
                                                        world,
                                                        "builtins:dict",
                                                        Args::new([message.clone()]),
                                                    )
                                                    .await?,
                                                );
                                            }
                                            all_8
                                        }),
                                    );
                                }
                                new_3.done()
                            }
                        } else {
                            Val::None
                        },
                    )
                    .with("exclude_active_write_guards", refuse_guarded.clone())
                    .with(
                        "include_compression_chain",
                        include_compression_chain.clone(),
                    )
                    .with("media_root", media_root.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.conversation.sessions:_removed",
            Args::new([removed.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.delete_many`
fn sqlite_session_repository_delete_many(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_ids = locals.take("session_ids");
        let skip_guarded = locals.take("skip_guarded");
        let include_compression_chain = locals.take("include_compression_chain");
        let media_root = locals.take("media_root");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let skipped = list(vec![]);
        let mut deleted = Val::None;
        let mut removed = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4] = unpack(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation.sessions:delete_sessions",
                    Args::new([
                        holder.clone(),
                        call(world, "builtins:list", Args::new([session_ids.clone()])).await?,
                    ])
                    .with("exclude_active_write_guards", skip_guarded.clone())
                    .with("skipped_ids", skipped.clone())
                    .with(
                        "include_compression_chain",
                        include_compression_chain.clone(),
                    )
                    .with("media_root", media_root.clone()),
                )
                .await?,
            )
            .await?;
            deleted = part_3;
            removed = part_4;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.conversation.sessions:DeleteManyOutcome",
            Args::default()
                .with("deleted", deleted.clone())
                .with(
                    "skipped_guarded",
                    call(
                        world,
                        "persistence.sqlite.conversation.sessions:_ids",
                        Args::new([skipped.clone()]),
                    )
                    .await?,
                )
                .with(
                    "removed_ids",
                    call(
                        world,
                        "persistence.sqlite.conversation.sessions:_removed",
                        Args::new([removed.clone()]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.delete_if_empty`
fn sqlite_session_repository_delete_if_empty(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let media_root = locals.take("media_root");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:_ids",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.sessions:delete_session_if_empty",
                        Args::new([holder.clone(), session_id.clone()])
                            .with("media_root", media_root.clone()),
                    )
                    .await?]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.delete_empty`
fn sqlite_session_repository_delete_empty(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let media_root = locals.take("media_root");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:_removed",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.sessions:delete_empty_sessions",
                        Args::new([holder.clone()]).with("media_root", media_root.clone()),
                    )
                    .await?]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.create_exclusive`
fn sqlite_session_repository_create_exclusive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.shared("session_id");
        let source = locals.shared("source");
        let model = locals.shared("model");
        let model_config = locals.shared("model_config");
        let system_prompt = locals.shared("system_prompt");
        let title = locals.shared("title");
        let holder = Shared::of(
            world
                .call(
                    &world.get(&this, "_store").await?,
                    "holder",
                    Args::default(),
                )
                .await?,
        );
        model_config.set(if world.is_true(&model_config.get()).await? {
            call(world, "builtins:dict", Args::new([model_config.get()])).await?
        } else {
            Val::None
        });
        let atomic = world.closure("persistence.sqlite.conversation.sessions:SQLiteSessionRepository.create_exclusive.<locals>._atomic", &[], sqlite_session_repository_create_exclusive_atomic, vec![Param { name: "conn", kind: "", default: None }], &[("holder", &holder), ("model", &model), ("model_config", &model_config), ("session_id", &session_id), ("source", &source), ("system_prompt", &system_prompt), ("title", &title)]);
        let mut existing = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.get(), session_id.get()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4] = unpack(
                world,
                &world
                    .call(&holder.get(), "_execute_write", Args::new([atomic.clone()]))
                    .await?,
            )
            .await?;
            let row = part_3;
            let conflict = part_4;
            if conflict.is_none() {
                return Ok(Flow::Return(
                    call(
                        world,
                        "persistence.sqlite.conversation.sessions:session_record",
                        Args::new([row.clone()]),
                    )
                    .await?,
                ));
            }
            let [part_5, part_6] = unpack(world, &conflict).await?;
            let code_ = part_5;
            let message = part_6;
            if equal(world, &code_, &text("title")).await? {
                let scope_7 = call(
                    world,
                    "persistence.sqlite.conversation.sessions:_title_refusals",
                    Args::new([session_id.get()]),
                )
                .await?;
                enter(world, &scope_7).await?;
                let done_8 = block(async {
                    return Err(raised(
                        world,
                        &call(world, "builtins:ValueError", Args::new([message.clone()])).await?,
                    )
                    .await);
                })
                .await;
                leave(world, &scope_7, done_8).await?;
            }
            existing = if equal(world, &code_, &text("session_exists")).await? {
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:get_session",
                    Args::new([holder.get(), session_id.get()]),
                )
                .await?
            } else {
                Val::None
            };
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if !existing.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation.sessions:SessionExists",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.sessions:session_record",
                        Args::new([existing.clone()]),
                    )
                    .await?]),
                )
                .await?,
            )
            .await);
        }
        return Err(raised(
            world,
            &call(
                world,
                "persistence.sqlite.conversation.sessions:RetiredSessionError",
                Args::new([session_id.get(), text("session_deleted")]),
            )
            .await?,
        )
        .await);
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.create_exclusive.<locals>._atomic`
fn sqlite_session_repository_create_exclusive_atomic(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let holder = locals.shared("holder");
        let model = locals.shared("model");
        let model_config = locals.shared("model_config");
        let session_id = locals.shared("session_id");
        let source = locals.shared("source");
        let system_prompt = locals.shared("system_prompt");
        let title = locals.shared("title");
        let mut conflict = Val::None;
        if world
            .is_true(&{
                conflict = call(
                    world,
                    "persistence.sqlite.conversation.sessions:create_conflict",
                    Args::new([conn.clone(), session_id.get()]),
                )
                .await?;
                conflict.clone()
            })
            .await?
        {
            return Ok(Val::tuple([Val::None, conflict.clone()]));
        }
        world.call(&conn, "execute", Args::new([text("INSERT INTO sessions (\n                   id, source, model, model_config, system_prompt, started_at\n                ) VALUES (?, ?, ?, ?, ?, ?)"), Val::tuple([session_id.get(), source.get(), model.get(), if world.is_true(&model_config.get()).await? { call(world, "json:dumps", Args::new([model_config.get()])).await? } else { Val::None }, system_prompt.get(), call(world, "time:time", Args::default()).await?])])).await?;
        if !title.get().is_none() {
            let clean_title = call(
                world,
                "persistence.sqlite.conversation.sessions:sanitize_title",
                Args::new([call(world, "builtins:str", Args::new([title.get()])).await?]),
            )
            .await?;
            if world.is_true(&clean_title).await? {
                let mut done_1 = block(async {
                    call(
                        world,
                        "persistence.sqlite.conversation.sessions:_resolve_title_conflict",
                        Args::new([
                            holder.get(),
                            conn.clone(),
                            session_id.get(),
                            clean_title.clone(),
                        ]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_2) = &done_1 {
                    let error_2 = error_2.clone();
                    if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                        let exc = Val::from(error_2.clone());
                        done_1 = block(async {
                            world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([
                                        text("DELETE FROM sessions WHERE id = ?"),
                                        Val::tuple([session_id.get()]),
                                    ]),
                                )
                                .await?;
                            return Ok(Flow::Return(Val::tuple([
                                Val::None,
                                Val::tuple([
                                    text("title"),
                                    call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                ]),
                            ])));
                        })
                        .await;
                    }
                }
                match done_1? {
                    Flow::Return(value) => return Ok(value),
                    Flow::Next | Flow::Break | Flow::Continue => {}
                }
            }
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("UPDATE sessions SET title = ? WHERE id = ?"),
                        Val::tuple([clean_title.clone(), session_id.get()]),
                    ]),
                )
                .await?;
        }
        Ok(Val::tuple([
            call(
                world,
                "builtins:dict",
                Args::new([world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    text("SELECT * FROM sessions WHERE id = ?"),
                                    Val::tuple([session_id.get()]),
                                ]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?,
            Val::None,
        ]))
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.reopen`
fn sqlite_session_repository_reopen(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "persistence.sqlite.conversation.sessions:reopen_session",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.retire_undrained_queue_rows`
fn sqlite_session_repository_retire_undrained_queue_rows(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_3 = call(
                            world,
                            "persistence.sqlite.conversation.sessions:retire_undrained_queue_rows",
                            Args::new([holder.clone(), session_id.clone()]),
                        )
                        .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            Val::Int(0)
                        }
                    }]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.promote_to_reset`
fn sqlite_session_repository_promote_to_reset(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let reason = locals.take("reason");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:promote_to_session_reset",
                    Args::new([holder.clone(), session_id.clone(), reason.clone()]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.reopen_if_explicitly_closed`
fn sqlite_session_repository_reopen_if_explicitly_closed(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let provenance = locals.take("provenance");
        let patience_s = locals.take("patience_s");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:reopen_if_explicitly_closed",
                    Args::new([holder.clone(), session_id.clone()])
                        .with("provenance", provenance.clone())
                        .with("patience_s", patience_s.clone()),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.discard_unadmitted`
fn sqlite_session_repository_discard_unadmitted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let media_root = locals.take("media_root");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:_removed",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.sessions:discard_unadmitted_session",
                        Args::new([holder.clone(), session_id.clone()])
                            .with("media_root", media_root.clone()),
                    )
                    .await?]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.set_title_source`
fn sqlite_session_repository_set_title_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let source = locals.take("source");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:set_session_title_source",
                    Args::new([
                        holder.clone(),
                        session_id.clone(),
                        world.get(&source, "value").await?,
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.retitle_canonical_bot_chat`
fn sqlite_session_repository_retitle_canonical_bot_chat(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.shared("session_id");
        let title = locals.shared("title");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let write = world.closure("persistence.sqlite.conversation.sessions:SQLiteSessionRepository.retitle_canonical_bot_chat.<locals>.write", &[], sqlite_session_repository_retitle_canonical_bot_chat_write, vec![Param { name: "conn", kind: "", default: None }], &[("session_id", &session_id), ("title", &title)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.get()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(&holder, "_execute_write", Args::new([write.clone()]))
                        .await?]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.retitle_canonical_bot_chat.<locals>.write`
fn sqlite_session_repository_retitle_canonical_bot_chat_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.shared("session_id");
        let title = locals.shared("title");
        world.get(&world.call(&conn, "execute", Args::new([text("UPDATE sessions SET title=?, title_source=?, hidden=0 WHERE id=? AND title='Bot Chat'"), Val::tuple([title.get(), world.look_up("persistence.sqlite.conversation.sessions:TITLE_SOURCE_USER").await?, session_id.get()])])).await?, "rowcount").await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.replace_session_config`
fn sqlite_session_repository_replace_session_config(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let command = locals.take("command");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "persistence.sqlite.conversation.sessions:update_session_meta",
                Args::new([
                    holder.clone(),
                    session_id.clone(),
                    call(
                        world,
                        "json:dumps",
                        Args::new([call(
                            world,
                            "builtins:dict",
                            Args::new([world.get(&command, "model_config").await?]),
                        )
                        .await?]),
                    )
                    .await?,
                    world.get(&command, "model").await?,
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.patch_model_config`
fn sqlite_session_repository_patch_model_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let patch = locals.take("patch");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "persistence.sqlite.conversation.sessions:patch_session_model_config",
                Args::new([
                    holder.clone(),
                    session_id.clone(),
                    call(world, "builtins:dict", Args::new([patch.clone()])).await?,
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.patch_model_config_at_tip`
fn sqlite_session_repository_patch_model_config_at_tip(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let patch = locals.take("patch");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut tip = session_id.clone();
        if !world.is_true(&session_id).await? || !world.is_true(&patch).await? {
            return call(
                world,
                "persistence.sqlite.conversation.sessions:SessionId",
                Args::new([tip.clone()]),
            )
            .await;
        }
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let mut each_3 = Each::of(world, &world.call(&patch, "items", Args::default()).await?).await?;
while let Some(thing_4) = each_3.next(world).await? {
let [part_5, part_6] = unpack(world, &thing_4).await?;
let key = part_5;
let value = part_6;
let written = call(world, "persistence.sqlite.conversation.sessions:update_conversation_model_config_value", Args::new([holder.clone(), session_id.clone(), key.clone(), world.closure("persistence.sqlite.conversation.sessions:SQLiteSessionRepository.patch_model_config_at_tip.<locals>.<lambda>", &[], sqlite_session_repository_patch_model_config_at_tip_lambda, vec![Param { name: "_current", kind: "", default: None }, Param { name: "v", kind: "", default: Some(value.clone()) }], &[])])).await?;
if !written.is_none() {
tip = written.clone();
}
}
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.conversation.sessions:SessionId",
            Args::new([tip.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.patch_model_config_at_tip.<locals>.<lambda>`
fn sqlite_session_repository_patch_model_config_at_tip_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let v = locals.take("v");
        Ok(v.clone())
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.advance_onboarding_run`
fn sqlite_session_repository_advance_onboarding_run(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let event = locals.shared("event");
        let now = locals.shared("now");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let outcome = Shared::of(NewDict::default().done());
        let update = world.closure("persistence.sqlite.conversation.sessions:SQLiteSessionRepository.advance_onboarding_run.<locals>.update", &[], sqlite_session_repository_advance_onboarding_run_update, vec![Param { name: "current", kind: "", default: None }], &[("event", &event), ("now", &now), ("outcome", &outcome)]);
        let mut tip = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            tip = call(
                world,
                "persistence.sqlite.conversation.sessions:update_conversation_model_config_value",
                Args::new([
                    holder.clone(),
                    session_id.clone(),
                    world
                        .look_up("persistence.sqlite.conversation.sessions:ONBOARDING_RUN_KEY")
                        .await?,
                    update.clone(),
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.conversation.sessions:OnboardingAdvance",
            Args::default()
                .with(
                    "session_id",
                    if tip.is_none() {
                        Val::None
                    } else {
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:SessionId",
                            Args::new([tip.clone()]),
                        )
                        .await?
                    },
                )
                .with(
                    "was_active",
                    world
                        .call(
                            &outcome.get(),
                            "get",
                            Args::new([text("was_active"), Val::Bool(false)]),
                        )
                        .await?,
                )
                .with(
                    "step",
                    world
                        .call(&outcome.get(), "get", Args::new([text("step")]))
                        .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.advance_onboarding_run.<locals>.update`
fn sqlite_session_repository_advance_onboarding_run_update(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current = locals.take("current");
        let event = locals.shared("event");
        let now = locals.shared("now");
        let outcome = locals.shared("outcome");
        world.call(&outcome.get(), "clear", Args::default()).await?;
        if !(world
            .is_instance(&current, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(current.clone());
        }
        let new_1 = world
            .call(
                &world
                    .look_up("persistence.sqlite.conversation.sessions:onboarding_flow")
                    .await?,
                "is_active",
                Args::new([current.clone()]),
            )
            .await?;
        put_item(world, &outcome.get(), &text("was_active"), new_1).await?;
        let new_2 = world.call(&world.look_up("persistence.sqlite.conversation.sessions:onboarding_flow").await?, "apply", Args::new([current.clone(), event.get(), world.call(&world.get(&world.look_up("persistence.sqlite.conversation.sessions:onboarding_flow").await?, "Facts").await?, "from_stored", Args::new([item(world, &current, &text("facts")).await?])).await?]).with("now", now.get())).await?;
        put_item(world, &outcome.get(), &text("step"), new_2).await?;
        world
            .get(&item(world, &outcome.get(), &text("step")).await?, "record")
            .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.update_model`
fn sqlite_session_repository_update_model(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let model = locals.take("model");
        let provider = locals.take("provider");
        let base_url = locals.take("base_url");
        let api_mode = locals.take("api_mode");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "persistence.sqlite.conversation.sessions:update_session_model",
                Args::new([
                    holder.clone(),
                    session_id.clone(),
                    model.clone(),
                    provider.clone(),
                ])
                .with("base_url", base_url.clone())
                .with("api_mode", api_mode.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.set_runtime_lock`
fn sqlite_session_repository_set_runtime_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let lock = locals.take("lock");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "persistence.sqlite.conversation.sessions:update_session_runtime_lock",
                Args::new([holder.clone(), session_id.clone()])
                    .with("model", world.get(&lock, "model").await?)
                    .with("provider", world.get(&lock, "provider").await?)
                    .with(
                        "model_options",
                        if !world.get(&lock, "model_options").await?.is_none() {
                            call(
                                world,
                                "builtins:dict",
                                Args::new([world.get(&lock, "model_options").await?]),
                            )
                            .await?
                        } else {
                            Val::None
                        },
                    )
                    .with("route_source", world.get(&lock, "route_source").await?)
                    .with("confirmed", world.get(&lock, "confirmed").await?),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.set_yolo`
fn sqlite_session_repository_set_yolo(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let enabled = locals.take("enabled");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "persistence.sqlite.conversation.sessions:set_session_yolo",
                Args::new([holder.clone(), session_id.clone(), enabled.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.update_system_prompt`
fn sqlite_session_repository_update_system_prompt(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let system_prompt = locals.take("system_prompt");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "persistence.sqlite.conversation.sessions:update_system_prompt",
                Args::new([holder.clone(), session_id.clone(), system_prompt.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.request_prompt_refresh`
fn sqlite_session_repository_request_prompt_refresh(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:request_prompt_refresh",
                    Args::new([holder.clone(), session_id.clone()]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.update_tool_pin`
fn sqlite_session_repository_update_tool_pin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let tool_pin = locals.take("tool_pin");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "persistence.sqlite.conversation.sessions:update_session_tool_names",
                Args::new([holder.clone(), session_id.clone(), tool_pin.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.update_cwd`
fn sqlite_session_repository_update_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let cwd = locals.take("cwd");
        let git_branch = locals.take("git_branch");
        let git_repo_root = locals.take("git_repo_root");
        let replace_git_meta = locals.take("replace_git_meta");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:update_session_cwd",
                    Args::new([
                        holder.clone(),
                        session_id.clone(),
                        cwd.clone(),
                        git_branch.clone(),
                        git_repo_root.clone(),
                    ])
                    .with("replace_git_meta", replace_git_meta.clone()),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.publish_git_metadata`
fn sqlite_session_repository_publish_git_metadata(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let cwd = locals.take("cwd");
        let generation = locals.take("generation");
        let git_branch = locals.take("git_branch");
        let git_repo_root = locals.take("git_repo_root");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.sessions:publish_session_git_metadata",
                        Args::new([
                            holder.clone(),
                            session_id.clone(),
                            cwd.clone(),
                            generation.clone(),
                            git_branch.clone(),
                            git_repo_root.clone(),
                        ]),
                    )
                    .await?]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.set_archived`
fn sqlite_session_repository_set_archived(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let archived = locals.take("archived");
        let notify = locals.take("notify");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut changed = Val::None;
        let mut archived_ids = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4] = unpack(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation.sessions:set_session_archived",
                    Args::new([holder.clone(), session_id.clone(), archived.clone()])
                        .with("notify", notify.clone()),
                )
                .await?,
            )
            .await?;
            changed = part_3;
            archived_ids = part_4;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.conversation.sessions:ArchiveChange",
            Args::default().with("changed", changed.clone()).with(
                "archived_ids",
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:_removed",
                    Args::new([archived_ids.clone()]),
                )
                .await?,
            ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.set_pinned`
fn sqlite_session_repository_set_pinned(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let pinned = locals.take("pinned");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.sessions:set_session_pinned",
                        Args::new([holder.clone(), session_id.clone(), pinned.clone()]),
                    )
                    .await?]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.set_hidden`
fn sqlite_session_repository_set_hidden(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let hidden = locals.take("hidden");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.sessions:set_session_hidden",
                        Args::new([holder.clone(), session_id.clone(), hidden.clone()]),
                    )
                    .await?]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.set_read`
fn sqlite_session_repository_set_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let read = locals.take("read");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.sessions:set_session_read",
                        Args::new([holder.clone(), session_id.clone(), read.clone()]),
                    )
                    .await?]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.unarchive_recoverable`
fn sqlite_session_repository_unarchive_recoverable(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:unarchive_recoverable_session",
                    Args::new([holder.clone(), session_id.clone()]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.backfill_repo_roots`
fn sqlite_session_repository_backfill_repo_roots(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let cwd_to_root = locals.take("cwd_to_root");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "persistence.sqlite.conversation.sessions:backfill_repo_roots",
                Args::new([
                    holder.clone(),
                    call(world, "builtins:dict", Args::new([cwd_to_root.clone()])).await?,
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.backfill_session_owners`
fn sqlite_session_repository_backfill_session_owners(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stamp = locals.take("stamp");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let owner = if stamp.is_none() {
            call(
                world,
                "persistence.sqlite.conversation.sessions:_own_profile_name",
                Args::new([holder.clone()]),
            )
            .await?
        } else {
            stamp.clone()
        };
        if !world.is_true(&owner).await? {
            return Ok(Val::Int(0));
        }
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
return Ok(Flow::Return(call(world, "builtins:int", Args::new([{ let first_3 = call(world, "persistence.sqlite.conversation.sessions:backfill_null_session_profiles", Args::new([holder.clone(), owner.clone()])).await?;
if world.is_true(&first_3).await? { first_3 } else { Val::Int(0) } }])).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.backfill_acp_session_cwds`
fn sqlite_session_repository_backfill_acp_session_cwds(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_3 = call(
                            world,
                            "persistence.sqlite.conversation.sessions:backfill_acp_session_cwd",
                            Args::new([holder.clone()]),
                        )
                        .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            Val::Int(0)
                        }
                    }]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.retag_worker_sessions`
fn sqlite_session_repository_retag_worker_sessions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let workspaces_root = locals.take("workspaces_root");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_3 = call(
                            world,
                            "persistence.sqlite.conversation.sessions:retag_kanban_worker_sessions",
                            Args::new([holder.clone(), workspaces_root.clone()]),
                        )
                        .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            Val::Int(0)
                        }
                    }]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.touch_activity`
fn sqlite_session_repository_touch_activity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let at = locals.take("at");
        let description = locals.take("description");
        let provenance = locals.take("provenance");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "persistence.sqlite.conversation.sessions:touch_session_activity",
                Args::new([holder.clone(), session_id.clone(), at.clone()])
                    .with("description", description.clone())
                    .with("provenance", provenance.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.clear_activity_labels`
fn sqlite_session_repository_clear_activity_labels(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "persistence.sqlite.conversation.sessions:clear_session_activity_labels",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.get`
fn sqlite_session_repository_get(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            row = call(
                world,
                "persistence.sqlite.conversation.sessions:get_session",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if world.is_true(&row).await? {
            call(
                world,
                "persistence.sqlite.conversation.sessions:session_record",
                Args::new([row.clone()]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.owns_session`
fn sqlite_session_repository_owns_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let owner = call(
            world,
            "persistence.sqlite.conversation.sessions:_own_profile_name",
            Args::new([holder.clone()]),
        )
        .await?;
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            row = world
                .call(
                    &holder,
                    "_read_one",
                    Args::new([
                        text("SELECT profile_name FROM sessions WHERE id = ?"),
                        Val::tuple([session_id.clone()]),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::Bool(
            !row.is_none()
                && (contains(
                    world,
                    &Val::tuple([Val::None, owner.clone()]),
                    &item(world, &row, &text("profile_name")).await?,
                )
                .await?),
        ))
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.store_owner`
fn sqlite_session_repository_store_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "persistence.sqlite.conversation.sessions:_own_profile_name",
            Args::new([call(
                world,
                "persistence.sqlite.conversation.sessions:_DbPathRef",
                Args::default().with("db_path", world.get(&this, "_store.store_path").await?),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.resolve_id`
fn sqlite_session_repository_resolve_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let id_or_prefix = locals.take("id_or_prefix");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut found = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            found = call(
                world,
                "persistence.sqlite.conversation.sessions:resolve_session_id",
                Args::new([holder.clone(), id_or_prefix.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if world.is_true(&found).await? {
            call(
                world,
                "persistence.sqlite.conversation.sessions:SessionId",
                Args::new([found.clone()]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.is_kanban_owned`
fn sqlite_session_repository_is_kanban_owned(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:is_kanban_owned_session",
                    Args::new([holder.clone(), session_id.clone()]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.declared_scope_identity`
fn sqlite_session_repository_declared_scope_identity(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut is_fork_child = Val::None;
        let mut source = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4] = unpack(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation.sessions:declared_scope_identity",
                    Args::new([holder.clone(), session_id.clone()]),
                )
                .await?,
            )
            .await?;
            is_fork_child = part_3;
            source = part_4;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.conversation.sessions:DeclaredScopeIdentity",
            Args::default()
                .with("is_fork_child", is_fork_child.clone())
                .with("source", source.clone()),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.get_title`
fn sqlite_session_repository_get_title(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:get_session_title",
                    Args::new([holder.clone(), session_id.clone()]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.get_title_source`
fn sqlite_session_repository_get_title_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.conversation.sessions:_TITLE_SOURCES")
                            .await?,
                        "get",
                        Args::new([call(
                            world,
                            "persistence.sqlite.conversation.sessions:get_session_title_source",
                            Args::new([holder.clone(), session_id.clone()]),
                        )
                        .await?]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.get_by_title`
fn sqlite_session_repository_get_by_title(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let title = locals.take("title");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            row = call(
                world,
                "persistence.sqlite.conversation.sessions:get_session_by_title",
                Args::new([holder.clone(), title.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if world.is_true(&row).await? {
            call(
                world,
                "persistence.sqlite.conversation.sessions:session_record",
                Args::new([row.clone()]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.resolve_by_title`
fn sqlite_session_repository_resolve_by_title(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let title = locals.take("title");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut found = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            found = call(
                world,
                "persistence.sqlite.conversation.sessions:resolve_session_by_title",
                Args::new([holder.clone(), title.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if world.is_true(&found).await? {
            call(
                world,
                "persistence.sqlite.conversation.sessions:SessionId",
                Args::new([found.clone()]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.next_title_in_lineage`
fn sqlite_session_repository_next_title_in_lineage(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let base_title = locals.take("base_title");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:get_next_title_in_lineage",
                    Args::new([holder.clone(), base_title.clone()]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.title_holder`
fn sqlite_session_repository_title_holder(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let title = locals.take("title");
        let excluding = locals.take("excluding");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        if !world.is_true(&title).await? {
            return Ok(Val::None);
        }
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let conn = entered_5;
                row = world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    text("SELECT id FROM sessions WHERE title = ? AND id != ?"),
                                    Val::tuple([title.clone(), excluding.clone()]),
                                ]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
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
        Ok(if world.is_true(&row).await? {
            call(
                world,
                "persistence.sqlite.conversation.sessions:SessionId",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.title_by_id_or_key`
fn sqlite_session_repository_title_by_id_or_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let session_key = locals.take("session_key");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        if !world.is_true(&session_id).await? && !world.is_true(&session_key).await? {
            return Ok(Val::None);
        }
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
row = Val::None;
if world.is_true(&session_id).await? {
row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, title FROM sessions WHERE id = ? LIMIT 1"), Val::tuple([session_id.clone()])])).await?, "fetchone", Args::default()).await?;
}
if row.is_none() && world.is_true(&session_key).await? {
row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, title FROM sessions WHERE session_key = ? ORDER BY COALESCE(last_activity_at, started_at) DESC LIMIT 1"), Val::tuple([session_key.clone()])])).await?, "fetchone", Args::default()).await?;
}
Ok(Flow::Next)
}).await;
leave(world, &scope_3, done_4).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(if world.is_true(&row).await? {
            call(
                world,
                "persistence.sqlite.conversation.sessions:SessionTitleRef",
                Args::default()
                    .with(
                        "session_id",
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:SessionId",
                            Args::new([item(world, &row, &Val::Int(0)).await?]),
                        )
                        .await?,
                    )
                    .with("title", item(world, &row, &Val::Int(1)).await?),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.get_model_config_value`
fn sqlite_session_repository_get_model_config_value(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let key = locals.take("key");
        let default = locals.take("default");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:get_session_model_config_value",
                    Args::new([
                        holder.clone(),
                        session_id.clone(),
                        key.clone(),
                        default.clone(),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.session_ids_with_model_config_key`
fn sqlite_session_repository_session_ids_with_model_config_key(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
return Ok(Flow::Return(call(world, "persistence.sqlite.conversation.sessions:_ids", Args::new([call(world, "persistence.sqlite.conversation.sessions:session_ids_with_model_config_key", Args::new([holder.clone(), key.clone()])).await?])).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.recent_model_config_key_ids`
fn sqlite_session_repository_recent_model_config_key_ids(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let limit = locals.take("limit");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:_ids",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.sessions:recent_model_config_key_ids",
                        Args::new([holder.clone(), key.clone(), limit.clone()]),
                    )
                    .await?]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.prompt_refresh_epoch`
fn sqlite_session_repository_prompt_refresh_epoch(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:prompt_refresh_epoch",
                    Args::new([holder.clone(), session_id.clone()]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.count_with_stored_prompt`
fn sqlite_session_repository_count_with_stored_prompt(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:count_sessions_with_stored_prompt",
                    Args::new([holder.clone()]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.delete_targets`
fn sqlite_session_repository_delete_targets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:_ids",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.sessions:get_session_delete_targets",
                        Args::new([holder.clone(), session_id.clone()]),
                    )
                    .await?]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.is_empty_candidate`
fn sqlite_session_repository_is_empty_candidate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut empty = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
empty = world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM sessions WHERE id = ? AND title IS NULL AND NOT EXISTS (SELECT 1 FROM messages WHERE messages.session_id = sessions.id) AND NOT EXISTS (SELECT 1 FROM sessions child WHERE child.parent_session_id = sessions.id)"), Val::tuple([session_id.clone()])])).await?, "fetchone", Args::default()).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_3, done_4).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::Bool(!empty.is_none()))
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.count_empty`
fn sqlite_session_repository_count_empty(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:int",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.sessions:count_empty_sessions",
                        Args::new([holder.clone()]),
                    )
                    .await?]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.lifecycle_statuses`
fn sqlite_session_repository_lifecycle_statuses(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_ids = locals.take("session_ids");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut statuses = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            statuses = call(
                world,
                "persistence.sqlite.conversation.sessions:session_lifecycle_statuses",
                Args::new([
                    holder.clone(),
                    call(world, "builtins:list", Args::new([session_ids.clone()])).await?,
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok({
            let new_3 = NewDict::default();
            let mut each_4 = Each::of(
                world,
                &world.call(&statuses, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let sid = part_6;
                let status = part_7;
                new_3.put(
                    call(
                        world,
                        "persistence.sqlite.conversation.sessions:SessionId",
                        Args::new([sid.clone()]),
                    )
                    .await?,
                    call(
                        world,
                        "persistence.sqlite.conversation.sessions:SessionLifecycleStatus",
                        Args::new([status.clone()]),
                    )
                    .await?,
                );
            }
            new_3.done()
        })
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.descendants`
fn sqlite_session_repository_descendants(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
rows = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation.sessions:_DESCENDANTS_SQL").await?, Val::tuple([session_id.clone()])])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_3, done_4).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_6 = Vec::new();
                let mut each_7 = Each::of(world, &rows).await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let row = thing_8;
                    all_6.push(
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:SessionEdge",
                            Args::default()
                                .with(
                                    "session_id",
                                    call(
                                        world,
                                        "persistence.sqlite.conversation.sessions:SessionId",
                                        Args::new([item(world, &row, &Val::Int(0)).await?]),
                                    )
                                    .await?,
                                )
                                .with("parent_session_id", item(world, &row, &Val::Int(1)).await?)
                                .with("started_at", item(world, &row, &Val::Int(2)).await?),
                        )
                        .await?,
                    );
                }
                all_6
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.first_session_started_at`
fn sqlite_session_repository_first_session_started_at(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let conn = entered_5;
                row = world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([text("SELECT MIN(started_at) FROM sessions")]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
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
        Ok(
            if world.is_true(&row).await? && (!item(world, &row, &Val::Int(0)).await?.is_none()) {
                call(
                    world,
                    "builtins:float",
                    Args::new([item(world, &row, &Val::Int(0)).await?]),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.longest_session_id`
fn sqlite_session_repository_longest_session_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id FROM sessions s ORDER BY (SELECT COUNT(*) FROM messages m WHERE m.session_id = s.id) DESC LIMIT 1")])).await?, "fetchone", Args::default()).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_3, done_4).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(if world.is_true(&row).await? {
            call(
                world,
                "persistence.sqlite.conversation.sessions:SessionId",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.sessions_in_workspace`
fn sqlite_session_repository_sessions_in_workspace(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_ids = locals.take("session_ids");
        let workspace = locals.take("workspace");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:frozenset",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(
                            world,
                            &world
                                .call(
                                    &world
                                        .look_up(
                                            "persistence.sqlite.conversation.sessions:stored_reads",
                                        )
                                        .await?,
                                    "sessions_in_workspace",
                                    Args::new([
                                        holder.clone(),
                                        session_ids.clone(),
                                        workspace.clone(),
                                    ]),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let sid = thing_5;
                            all_3.push(
                                call(
                                    world,
                                    "persistence.sqlite.conversation.sessions:SessionId",
                                    Args::new([sid.clone()]),
                                )
                                .await?,
                            );
                        }
                        all_3
                    })]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.picker_session_facts`
fn sqlite_session_repository_picker_session_facts(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let root_ids = locals.take("root_ids");
        let segment_ids = locals.take("segment_ids");
        let reply_ids = locals.take("reply_ids");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut roots = Val::None;
        let mut segments = Val::None;
        let mut replies = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4, part_5] = unpack(
                world,
                &world
                    .call(
                        &world
                            .look_up("persistence.sqlite.conversation.sessions:stored_reads")
                            .await?,
                        "picker_session_facts",
                        Args::new([
                            holder.clone(),
                            root_ids.clone(),
                            segment_ids.clone(),
                            reply_ids.clone(),
                        ]),
                    )
                    .await?,
            )
            .await?;
            roots = part_3;
            segments = part_4;
            replies = part_5;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(world, "persistence.sqlite.conversation.sessions:PickerFacts", Args::default().with("roots", { let new_6 = NewDict::default();
let mut each_7 = Each::of(world, &world.call(&roots, "items", Args::default()).await?).await?;
while let Some(thing_8) = each_7.next(world).await? {
let [part_9, part_10] = unpack(world, &thing_8).await?;
let sid = part_9;
let row = part_10;
new_6.put(call(world, "persistence.sqlite.conversation.sessions:SessionId", Args::new([sid.clone()])).await?, call(world, "persistence.sqlite.conversation.sessions:PickerRoot", Args::default().with("cwd", item(world, &row, &text("cwd")).await?).with("git_repo_root", item(world, &row, &text("git_repo_root")).await?)).await?);
}
new_6.done() }).with("segments", { let new_11 = NewDict::default();
let mut each_12 = Each::of(world, &world.call(&segments, "items", Args::default()).await?).await?;
while let Some(thing_13) = each_12.next(world).await? {
let [part_14, part_15] = unpack(world, &thing_13).await?;
let sid = part_14;
let row = part_15;
new_11.put(call(world, "persistence.sqlite.conversation.sessions:SessionId", Args::new([sid.clone()])).await?, call(world, "persistence.sqlite.conversation.sessions:PickerSegment", Args::default().with("preview", call(world, "persistence.sqlite.conversation.sessions:_shape_preview", Args::new([item(world, &row, &text("_preview_raw")).await?])).await?).with("git_branch", item(world, &row, &text("git_branch")).await?).with("pinned", call(world, "builtins:bool", Args::new([item(world, &row, &text("pinned")).await?])).await?).with("last_active", item(world, &row, &text("last_active")).await?)).await?);
}
new_11.done() }).with("last_replies", { let new_16 = NewDict::default();
let mut each_17 = Each::of(world, &world.call(&replies, "items", Args::default()).await?).await?;
while let Some(thing_18) = each_17.next(world).await? {
let [part_19, part_20] = unpack(world, &thing_18).await?;
let sid = part_19;
let reply = part_20;
new_16.put(call(world, "persistence.sqlite.conversation.sessions:SessionId", Args::new([sid.clone()])).await?, reply.clone());
}
new_16.done() })).await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.subagent_session_ids`
fn sqlite_session_repository_subagent_session_ids(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let subagent_id = locals.take("subagent_id");
        let marker_key = locals.take("marker_key");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:tuple",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(
                            world,
                            &world
                                .call(
                                    &world
                                        .look_up(
                                            "persistence.sqlite.conversation.sessions:stored_reads",
                                        )
                                        .await?,
                                    "subagent_session_ids",
                                    Args::new([
                                        holder.clone(),
                                        subagent_id.clone(),
                                        marker_key.clone(),
                                    ]),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let sid = thing_5;
                            all_3.push(
                                call(
                                    world,
                                    "persistence.sqlite.conversation.sessions:SessionId",
                                    Args::new([sid.clone()]),
                                )
                                .await?,
                            );
                        }
                        all_3
                    })]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.records_created_surface`
fn sqlite_session_repository_records_created_surface(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = world
                .call(
                    &holder,
                    "_read_all",
                    Args::new([text("PRAGMA table_info(sessions)")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::Bool({
            let mut found_3 = false;
            let mut each_5 = Each::of(world, &rows).await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let row = thing_6;
                if equal(
                    world,
                    &item(world, &row, &Val::Int(1)).await?,
                    &text("created_source"),
                )
                .await?
                {
                    found_3 = true;
                    break 'search_4;
                }
            }
            found_3
        }))
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.last_active`
fn sqlite_session_repository_last_active(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
row = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("SELECT ");
shown_6 += &shown(world, &call(world, "persistence.sqlite.conversation.sessions:_sql_session_last_active", Args::new([text("s")])).await?, ' ', "").await?;
shown_6.push_str(" FROM sessions s WHERE s.id = ?");
Val::from(shown_6) }, Val::tuple([session_id.clone()])])).await?, "fetchone", Args::default()).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_3, done_4).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(if world.is_true(&row).await? {
            item(world, &row, &Val::Int(0)).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.list_sessions`
fn sqlite_session_repository_list_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let query = locals.take("query");
        let window = locals.take("window");
        let compact_rows = locals.take("compact_rows");
        let include_preview = locals.take("include_preview");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = call(
                world,
                "persistence.sqlite.conversation.sessions:list_sessions_rich",
                Args::new([holder.clone()])
                    .with(
                        "sources",
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:_listed",
                            Args::new([world.get(&query, "sources").await?]),
                        )
                        .await?,
                    )
                    .with(
                        "exclude_sources",
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:_listed",
                            Args::new([world.get(&query, "exclude_sources").await?]),
                        )
                        .await?,
                    )
                    .with("cwd_prefix", world.get(&query, "cwd_prefix").await?)
                    .with(
                        "limit",
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:_sql_limit",
                            Args::new([window.clone()]),
                        )
                        .await?,
                    )
                    .with("offset", world.get(&window, "offset").await?)
                    .with(
                        "include_children",
                        world.get(&query, "include_children").await?,
                    )
                    .with(
                        "min_message_count",
                        world.get(&query, "min_message_count").await?,
                    )
                    .with(
                        "project_compression_tips",
                        world.get(&query, "project_compression_tips").await?,
                    )
                    .with(
                        "order_by_last_active",
                        Val::Bool(is_same(
                            &world.get(&query, "order").await?,
                            &world
                                .get(
                                    &world
                                        .look_up(
                                            "persistence.sqlite.conversation.sessions:SessionOrder",
                                        )
                                        .await?,
                                    "LAST_ACTIVE",
                                )
                                .await?,
                        )),
                    )
                    .with(
                        "include_archived",
                        world.get(&query, "include_archived").await?,
                    )
                    .with("archived_only", world.get(&query, "archived_only").await?)
                    .with("id_query", world.get(&query, "id_query").await?)
                    .with("search_query", world.get(&query, "search_text").await?)
                    .with("compact_rows", compact_rows.clone())
                    .with("include_pinned", world.get(&query, "include_pinned").await?)
                    .with("session_key", world.get(&query, "session_key").await?)
                    .with("include_hidden", world.get(&query, "include_hidden").await?)
                    .with(
                        "include_subagents",
                        world.get(&query, "include_subagents").await?,
                    )
                    .with(
                        "local_created_sources",
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:_optional_list",
                            Args::new([world.get(&query, "local_created_sources").await?]),
                        )
                        .await?,
                    )
                    .with("workspace_key", world.get(&query, "workspace_key").await?)
                    .with("include_preview", include_preview.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &rows).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let row = thing_5;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:_list_entry",
                            Args::new([holder.clone(), row.clone()])
                                .with("compact", compact_rows.clone()),
                        )
                        .await?,
                    );
                }
                all_3
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.previews_for`
fn sqlite_session_repository_previews_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_ids = locals.take("session_ids");
        let session_previews_batch = world
            .look_up("persistence.sqlite.conversation._store.sessions:session_previews_batch")
            .await?;
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut raw = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            raw = world
                .call(
                    &session_previews_batch,
                    "__call__",
                    Args::new([
                        holder.clone(),
                        list({
                            let mut all_3 = Vec::new();
                            let mut each_4 = Each::of(world, &session_ids).await?;
                            while let Some(thing_5) = each_4.next(world).await? {
                                let sid = thing_5;
                                all_3.push(
                                    call(world, "builtins:str", Args::new([sid.clone()])).await?,
                                );
                            }
                            all_3
                        }),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok({
            let new_6 = NewDict::default();
            let mut each_7 =
                Each::of(world, &world.call(&raw, "items", Args::default()).await?).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                let sid = part_9;
                let preview = part_10;
                new_6.put(
                    call(
                        world,
                        "persistence.sqlite.conversation.sessions:SessionId",
                        Args::new([sid.clone()]),
                    )
                    .await?,
                    preview.clone(),
                );
            }
            new_6.done()
        })
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.search_sessions`
fn sqlite_session_repository_search_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let sources = locals.take("sources");
        let workspace_key = locals.take("workspace_key");
        let local_created_sources = locals.take("local_created_sources");
        let skip_launch_stubs = locals.take("skip_launch_stubs");
        let window = locals.take("window");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = call(
                world,
                "persistence.sqlite.conversation.sessions:search_sessions",
                Args::new([holder.clone()])
                    .with(
                        "source",
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:_listed",
                            Args::new([sources.clone()]),
                        )
                        .await?,
                    )
                    .with(
                        "limit",
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:_sql_limit",
                            Args::new([window.clone()]),
                        )
                        .await?,
                    )
                    .with("offset", world.get(&window, "offset").await?)
                    .with("workspace_key", workspace_key.clone())
                    .with(
                        "local_created_sources",
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:_optional_list",
                            Args::new([local_created_sources.clone()]),
                        )
                        .await?,
                    )
                    .with("skip_launch_stubs", skip_launch_stubs.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &rows).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let row = thing_5;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:_recency_entry",
                            Args::new([row.clone()]),
                        )
                        .await?,
                    );
                }
                all_3
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.list_row`
fn sqlite_session_repository_list_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            row = call(
                world,
                "persistence.sqlite.conversation.sessions:get_session_list_row",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if row.is_none() {
            return Ok(Val::None);
        }
        call(
            world,
            "persistence.sqlite.conversation.sessions:SessionListRow",
            Args::default()
                .with(
                    "session_id",
                    call(
                        world,
                        "persistence.sqlite.conversation.sessions:SessionId",
                        Args::new([item(world, &row, &text("id")).await?]),
                    )
                    .await?,
                )
                .with("source", {
                    let first_3 = item(world, &row, &text("source")).await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        text("")
                    }
                })
                .with("title", item(world, &row, &text("title")).await?)
                .with(
                    "started_at",
                    call(
                        world,
                        "builtins:float",
                        Args::new([{
                            let first_4 = item(world, &row, &text("started_at")).await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                Val::Float(0.0)
                            }
                        }]),
                    )
                    .await?,
                )
                .with("ended_at", item(world, &row, &text("ended_at")).await?)
                .with(
                    "message_count",
                    item(world, &row, &text("message_count")).await?,
                )
                .with("model", item(world, &row, &text("model")).await?)
                .with(
                    "hidden",
                    call(
                        world,
                        "builtins:bool",
                        Args::new([item(world, &row, &text("hidden")).await?]),
                    )
                    .await?,
                )
                .with(
                    "archived",
                    call(
                        world,
                        "builtins:bool",
                        Args::new([item(world, &row, &text("archived")).await?]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.summary`
fn sqlite_session_repository_summary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let compact_rows = locals.take("compact_rows");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            row = call(
                world,
                "persistence.sqlite.conversation.sessions:get_session_rich_row",
                Args::new([holder.clone(), session_id.clone()])
                    .with("compact_rows", compact_rows.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if world.is_true(&row).await? {
            call(
                world,
                "persistence.sqlite.conversation.sessions:_list_entry",
                Args::new([holder.clone(), row.clone()]).with("compact", compact_rows.clone()),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.search_by_id`
fn sqlite_session_repository_search_by_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let text_ = locals.take("text");
        let limit = locals.take("limit");
        let include_archived = locals.take("include_archived");
        let sources = locals.take("sources");
        let exclude_sources = locals.take("exclude_sources");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = call(
                world,
                "persistence.sqlite.conversation.sessions:search_sessions_by_id",
                Args::new([holder.clone(), text_.clone()])
                    .with("limit", limit.clone())
                    .with("include_archived", include_archived.clone())
                    .with(
                        "sources",
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:_listed",
                            Args::new([sources.clone()]),
                        )
                        .await?,
                    )
                    .with(
                        "exclude_sources",
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:_listed",
                            Args::new([exclude_sources.clone()]),
                        )
                        .await?,
                    ),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &rows).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let row = thing_5;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:_list_entry",
                            Args::new([holder.clone(), row.clone()]),
                        )
                        .await?,
                    );
                }
                all_3
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.count_sessions`
fn sqlite_session_repository_count_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let query = locals.take("query");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:int",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.sessions:session_count",
                        Args::new([holder.clone()])
                            .with(
                                "sources",
                                call(
                                    world,
                                    "persistence.sqlite.conversation.sessions:_listed",
                                    Args::new([world.get(&query, "sources").await?]),
                                )
                                .await?,
                            )
                            .with("cwd_prefix", world.get(&query, "cwd_prefix").await?)
                            .with(
                                "min_message_count",
                                world.get(&query, "min_message_count").await?,
                            )
                            .with(
                                "include_archived",
                                world.get(&query, "include_archived").await?,
                            )
                            .with("archived_only", world.get(&query, "archived_only").await?)
                            .with(
                                "exclude_children",
                                world.get(&query, "exclude_children").await?,
                            )
                            .with(
                                "exclude_sources",
                                call(
                                    world,
                                    "persistence.sqlite.conversation.sessions:_listed",
                                    Args::new([world.get(&query, "exclude_sources").await?]),
                                )
                                .await?,
                            )
                            .with(
                                "include_subagents",
                                world.get(&query, "include_subagents").await?,
                            )
                            .with(
                                "local_created_sources",
                                call(
                                    world,
                                    "persistence.sqlite.conversation.sessions:_optional_list",
                                    Args::new([world.get(&query, "local_created_sources").await?]),
                                )
                                .await?,
                            )
                            .with("include_hidden", world.get(&query, "include_hidden").await?),
                    )
                    .await?]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.count_at_least`
fn sqlite_session_repository_count_at_least(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let minimum = locals.take("minimum");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:session_count_ge",
                    Args::new([holder.clone(), minimum.clone()]),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.count_by_source`
fn sqlite_session_repository_count_by_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let include_archived = locals.take("include_archived");
        let archived_only = locals.take("archived_only");
        let exclude_children = locals.take("exclude_children");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.sessions:session_count_by_source",
                    Args::new([holder.clone()])
                        .with("include_archived", include_archived.clone())
                        .with("archived_only", archived_only.clone())
                        .with("exclude_children", exclude_children.clone()),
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

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.list_gateway_sessions`
fn sqlite_session_repository_list_gateway_sessions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let platform = locals.take("platform");
        let active_only = locals.take("active_only");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = call(
                world,
                "persistence.sqlite.conversation.sessions:list_gateway_sessions",
                Args::new([holder.clone()])
                    .with("platform", platform.clone())
                    .with("active_only", active_only.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &rows).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let row = thing_5;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:_recency_entry",
                            Args::new([row.clone()]),
                        )
                        .await?,
                    );
                }
                all_3
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.list_recent_sessions`
fn sqlite_session_repository_list_recent_sessions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let query = locals.take("query");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut done_3 = block(async {
                rows = call(
                    world,
                    "persistence.sqlite.conversation.sessions:list_recent_sessions_bounded",
                    Args::new([holder.clone()])
                        .with("limit", world.get(&query, "limit").await?)
                        .with(
                            "exclude_sources",
                            call(
                                world,
                                "persistence.sqlite.conversation.sessions:_listed",
                                Args::new([world.get(&query, "exclude_sources").await?]),
                            )
                            .await?,
                        )
                        .with(
                            "timeout_seconds",
                            world.get(&query, "timeout_seconds").await?,
                        )
                        .with(
                            "candidate_limit",
                            world.get(&query, "candidate_limit").await?,
                        )
                        .with("lineage_limit", world.get(&query, "lineage_limit").await?),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:TimeoutError")?).await? {
                    let exc = Val::from(error_4.clone());
                    done_3 = block(async {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.conversation.sessions:RecentBrowseTimeout",
                                Args::new([
                                    call(world, "builtins:str", Args::new([exc.clone()])).await?
                                ]),
                            )
                            .await?,
                            &exc,
                        )
                        .await);
                    })
                    .await;
                }
            }
            done_3?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(world, &rows).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let row = thing_7;
                    all_5.push(
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:RecentSessionEntry",
                            Args::default()
                                .with(
                                    "session_id",
                                    call(
                                        world,
                                        "persistence.sqlite.conversation.sessions:SessionId",
                                        Args::new([item(world, &row, &text("id")).await?]),
                                    )
                                    .await?,
                                )
                                .with("source", {
                                    let first_8 = item(world, &row, &text("source")).await?;
                                    if world.is_true(&first_8).await? {
                                        first_8
                                    } else {
                                        text("")
                                    }
                                })
                                .with("model", item(world, &row, &text("model")).await?)
                                .with("title", item(world, &row, &text("title")).await?)
                                .with(
                                    "started_at",
                                    call(
                                        world,
                                        "builtins:float",
                                        Args::new([{
                                            let first_9 =
                                                item(world, &row, &text("started_at")).await?;
                                            if world.is_true(&first_9).await? {
                                                first_9
                                            } else {
                                                Val::Float(0.0)
                                            }
                                        }]),
                                    )
                                    .await?,
                                )
                                .with("ended_at", item(world, &row, &text("ended_at")).await?)
                                .with("end_reason", item(world, &row, &text("end_reason")).await?)
                                .with(
                                    "message_count",
                                    item(world, &row, &text("message_count")).await?,
                                )
                                .with(
                                    "tool_call_count",
                                    item(world, &row, &text("tool_call_count")).await?,
                                )
                                .with(
                                    "last_active",
                                    call(
                                        world,
                                        "persistence.sqlite.conversation.sessions:_last_active",
                                        Args::new([row.clone()]),
                                    )
                                    .await?,
                                )
                                .with("preview", {
                                    let first_10 = world
                                        .call(&row, "get", Args::new([text("preview")]))
                                        .await?;
                                    if world.is_true(&first_10).await? {
                                        first_10
                                    } else {
                                        text("")
                                    }
                                })
                                .with(
                                    "lineage_root_id",
                                    world
                                        .call(&row, "get", Args::new([text("_lineage_root_id")]))
                                        .await?,
                                )
                                .with(
                                    "unread",
                                    call(
                                        world,
                                        "builtins:bool",
                                        Args::new([world
                                            .call(&row, "get", Args::new([text("unread")]))
                                            .await?]),
                                    )
                                    .await?,
                                ),
                        )
                        .await?,
                    );
                }
                all_5
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.list_cron_job_runs`
fn sqlite_session_repository_list_cron_job_runs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let job_id = locals.take("job_id");
        let window = locals.take("window");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = call(
                world,
                "persistence.sqlite.conversation.sessions:list_cron_job_runs",
                Args::new([holder.clone(), job_id.clone()])
                    .with(
                        "limit",
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:_sql_limit",
                            Args::new([window.clone()]),
                        )
                        .await?,
                    )
                    .with("offset", world.get(&window, "offset").await?),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &rows).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let row = thing_5;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:CronRunEntry",
                            Args::default()
                                .with(
                                    "entry",
                                    call(
                                        world,
                                        "persistence.sqlite.conversation.sessions:_list_entry",
                                        Args::new([holder.clone(), row.clone()]),
                                    )
                                    .await?,
                                )
                                .with(
                                    "cron_job_id",
                                    item(world, &row, &text("cron_job_id")).await?,
                                )
                                .with(
                                    "cron_execution_id",
                                    world
                                        .call(&row, "get", Args::new([text("cron_execution_id")]))
                                        .await?,
                                ),
                        )
                        .await?,
                    );
                }
                all_3
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.cron_run_identity`
fn sqlite_session_repository_cron_run_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut found = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            found = call(
                world,
                "persistence.sqlite.conversation.sessions:cron_run_identity",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if !world.is_true(&found).await? {
            return Ok(Val::None);
        }
        call(
            world,
            "persistence.sqlite.conversation.sessions:CronRunIdentity",
            Args::default()
                .with(
                    "cron_job_id",
                    item(world, &found, &text("cron_job_id")).await?,
                )
                .with(
                    "cron_execution_id",
                    item(world, &found, &text("cron_execution_id")).await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.list_skill_scaffolded_sessions`
fn sqlite_session_repository_list_skill_scaffolded_sessions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let limit = locals.take("limit");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = call(
                world,
                "persistence.sqlite.conversation.sessions:list_skill_scaffolded_sessions",
                Args::new([holder.clone(), limit.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &rows).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let row = thing_5;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:SkillScaffoldedSession",
                            Args::default()
                                .with(
                                    "session_id",
                                    call(
                                        world,
                                        "persistence.sqlite.conversation.sessions:SessionId",
                                        Args::new([item(world, &row, &text("id")).await?]),
                                    )
                                    .await?,
                                )
                                .with("title", item(world, &row, &text("title")).await?)
                                .with("content", item(world, &row, &text("content")).await?),
                        )
                        .await?,
                    );
                }
                all_3
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.list_unlinked_telegram_sessions`
fn sqlite_session_repository_list_unlinked_telegram_sessions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let user_id = locals.take("user_id");
        let profile_name = locals.take("profile_name");
        let limit = locals.take("limit");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let profile = if profile_name.is_none() {
            {
                let first_1 = call(
                    world,
                    "persistence.sqlite.conversation.sessions:_own_profile_name",
                    Args::new([holder.clone()]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("default")
                }
            }
        } else {
            profile_name.clone()
        };
        let mut rows = Val::None;
        let scope_2 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            rows = call(
                world,
                "persistence.sqlite.conversation.sessions:list_unlinked_telegram_sessions_for_user",
                Args::new([holder.clone()])
                    .with("chat_id", text(""))
                    .with("user_id", user_id.clone())
                    .with("profile_name", profile.clone())
                    .with("limit", limit.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_2, done_3).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &rows).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let row = thing_6;
                    all_4.push(
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:SessionFacetEntry",
                            Args::default()
                                .with(
                                    "session",
                                    call(
                                        world,
                                        "persistence.sqlite.conversation.sessions:session_record",
                                        Args::new([row.clone()]),
                                    )
                                    .await?,
                                )
                                .with(
                                    "last_active",
                                    call(
                                        world,
                                        "persistence.sqlite.conversation.sessions:_last_active",
                                        Args::new([row.clone()]),
                                    )
                                    .await?,
                                )
                                .with("preview", {
                                    let first_7 = world
                                        .call(&row, "get", Args::new([text("preview")]))
                                        .await?;
                                    if world.is_true(&first_7).await? {
                                        first_7
                                    } else {
                                        text("")
                                    }
                                }),
                        )
                        .await?,
                    );
                }
                all_4
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.distinct_session_cwds`
fn sqlite_session_repository_distinct_session_cwds(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let include_archived = locals.take("include_archived");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = call(
                world,
                "persistence.sqlite.conversation.sessions:distinct_session_cwds",
                Args::new([holder.clone()]).with("include_archived", include_archived.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &rows).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let row = thing_5;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:SessionCwdUsage",
                            Args::default()
                                .with("cwd", item(world, &row, &text("cwd")).await?)
                                .with("sessions", item(world, &row, &text("sessions")).await?)
                                .with(
                                    "last_active",
                                    item(world, &row, &text("last_active")).await?,
                                ),
                        )
                        .await?,
                    );
                }
                all_3
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.roster_sessions`
fn sqlite_session_repository_roster_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let owner_user_id = locals.take("owner_user_id");
        let owner = locals.take("owner");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default().with("reacquire", Val::Bool(false)),
            )
            .await?;
        let mut fields = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            fields = call(
                world,
                "persistence.sqlite.conversation.sessions:_read_bot_sessions",
                Args::new([
                    holder.clone(),
                    owner_user_id.clone(),
                    Val::Bool(owner_user_id.is_none()),
                    owner.clone(),
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        let worker = item(world, &fields, &text("worker_session")).await?;
        call(
            world,
            "persistence.sqlite.conversation.sessions:RosterSessions",
            Args::default()
                .with(
                    "canonical_session",
                    call(
                        world,
                        "persistence.sqlite.conversation.sessions:_roster_session",
                        Args::new([item(world, &fields, &text("canonical_session")).await?]),
                    )
                    .await?,
                )
                .with(
                    "last_session",
                    call(
                        world,
                        "persistence.sqlite.conversation.sessions:_roster_session",
                        Args::new([item(world, &fields, &text("last_session")).await?]),
                    )
                    .await?,
                )
                .with(
                    "worker_session",
                    if world.is_true(&worker).await? {
                        call(
                            world,
                            "persistence.sqlite.conversation.sessions:RosterWorker",
                            Args::default()
                                .with(
                                    "id",
                                    call(
                                        world,
                                        "persistence.sqlite.conversation.sessions:SessionId",
                                        Args::new([item(world, &worker, &text("id")).await?]),
                                    )
                                    .await?,
                                )
                                .with("source", item(world, &worker, &text("source")).await?)
                                .with("title", item(world, &worker, &text("title")).await?)
                                .with(
                                    "last_active",
                                    item(world, &worker, &text("last_active")).await?,
                                ),
                        )
                        .await?
                    } else {
                        Val::None
                    },
                ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.sessions:SQLiteSessionRepository.live_listing_facts`
fn sqlite_session_repository_live_listing_facts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_ids = locals.take("session_ids");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let ids = call(
            world,
            "json:dumps",
            Args::new([call(world, "builtins:list", Args::new([session_ids.clone()])).await?]),
        )
        .await?;
        let mut rows = Val::None;
        let mut pending = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.sessions:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
let target_expr = call(world, "persistence.sqlite.conversation.sessions:local_policy_target_expr", Args::new([text("m.value")])).await?;
rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("SELECT s.id, s.source, s.title, s.started_at, s.ended_at, s.message_count, s.model, s.hidden, s.archived, s.runtime_revision, s.runtime_generation, (SELECT t.ended_at FROM state_meta m JOIN sessions t ON t.id = ");
shown_6 += &shown(world, &target_expr, ' ', "").await?;
shown_6.push_str(" WHERE m.key GLOB ");
shown_6 += &shown(world, &world.look_up("persistence.sqlite.conversation.sessions:LOCAL_POLICY_GLOB_LITERAL").await?, ' ', "").await?;
shown_6.push_str(" AND m.key >= ? || s.id AND m.key <= ? || s.id) AS target_ended_at FROM sessions s WHERE s.id IN (SELECT value FROM json_each(?))");
Val::from(shown_6) }, Val::tuple([world.look_up("persistence.sqlite.conversation.sessions:POLICY_PREFIX").await?, world.look_up("persistence.sqlite.conversation.sessions:POLICY_PREFIX").await?, ids.clone()])])).await?, "fetchall", Args::default()).await?;
pending = world.call(&world.call(&conn, "execute", Args::new([text("SELECT target_session_id, admission_id, seq, status FROM session_admissions WHERE target_session_id IN (SELECT value FROM json_each(?)) AND status IN ('queued','started','unknown') ORDER BY seq"), Val::tuple([ids.clone()])])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_3, done_4).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        let by_session = NewDict::default().done();
        let mut each_7 = Each::of(world, &pending).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let row = thing_8;
            world
                .call(
                    &world
                        .call(
                            &by_session,
                            "setdefault",
                            Args::new([
                                call(
                                    world,
                                    "persistence.sqlite.conversation.sessions:SessionId",
                                    Args::new([
                                        item(world, &row, &text("target_session_id")).await?
                                    ]),
                                )
                                .await?,
                                list(vec![]),
                            ]),
                        )
                        .await?,
                    "append",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation.sessions:PendingAdmissionRef",
                        Args::default()
                            .with(
                                "admission_id",
                                item(world, &row, &text("admission_id")).await?,
                            )
                            .with(
                                "seq",
                                call(
                                    world,
                                    "builtins:int",
                                    Args::new([item(world, &row, &text("seq")).await?]),
                                )
                                .await?,
                            )
                            .with("status", item(world, &row, &text("status")).await?),
                    )
                    .await?]),
                )
                .await?;
        }
        call(
            world,
            "persistence.sqlite.conversation.sessions:LiveListingFacts",
            Args::default()
                .with("rows", {
                    let new_9 = NewDict::default();
                    let mut each_10 = Each::of(world, &rows).await?;
                    while let Some(thing_11) = each_10.next(world).await? {
                        let row_2 = thing_11;
                        new_9.put(
                            call(
                                world,
                                "persistence.sqlite.conversation.sessions:SessionId",
                                Args::new([item(world, &row_2, &text("id")).await?]),
                            )
                            .await?,
                            call(
                                world,
                                "persistence.sqlite.conversation.sessions:LiveListingRow",
                                Args::default()
                                    .with(
                                        "id",
                                        call(
                                            world,
                                            "persistence.sqlite.conversation.sessions:SessionId",
                                            Args::new([item(world, &row_2, &text("id")).await?]),
                                        )
                                        .await?,
                                    )
                                    .with("source", {
                                        let first_12 = item(world, &row_2, &text("source")).await?;
                                        if world.is_true(&first_12).await? {
                                            first_12
                                        } else {
                                            text("")
                                        }
                                    })
                                    .with("title", item(world, &row_2, &text("title")).await?)
                                    .with(
                                        "started_at",
                                        call(
                                            world,
                                            "builtins:float",
                                            Args::new([{
                                                let first_13 =
                                                    item(world, &row_2, &text("started_at"))
                                                        .await?;
                                                if world.is_true(&first_13).await? {
                                                    first_13
                                                } else {
                                                    Val::Float(0.0)
                                                }
                                            }]),
                                        )
                                        .await?,
                                    )
                                    .with("ended_at", item(world, &row_2, &text("ended_at")).await?)
                                    .with(
                                        "message_count",
                                        item(world, &row_2, &text("message_count")).await?,
                                    )
                                    .with("model", item(world, &row_2, &text("model")).await?)
                                    .with(
                                        "hidden",
                                        call(
                                            world,
                                            "builtins:bool",
                                            Args::new(
                                                [item(world, &row_2, &text("hidden")).await?],
                                            ),
                                        )
                                        .await?,
                                    )
                                    .with(
                                        "archived",
                                        call(
                                            world,
                                            "builtins:bool",
                                            Args::new([
                                                item(world, &row_2, &text("archived")).await?
                                            ]),
                                        )
                                        .await?,
                                    )
                                    .with(
                                        "runtime_revision",
                                        call(
                                            world,
                                            "builtins:int",
                                            Args::new([{
                                                let first_14 =
                                                    item(world, &row_2, &text("runtime_revision"))
                                                        .await?;
                                                if world.is_true(&first_14).await? {
                                                    first_14
                                                } else {
                                                    Val::Int(0)
                                                }
                                            }]),
                                        )
                                        .await?,
                                    )
                                    .with(
                                        "runtime_generation",
                                        call(
                                            world,
                                            "builtins:int",
                                            Args::new([{
                                                let first_15 = item(
                                                    world,
                                                    &row_2,
                                                    &text("runtime_generation"),
                                                )
                                                .await?;
                                                if world.is_true(&first_15).await? {
                                                    first_15
                                                } else {
                                                    Val::Int(0)
                                                }
                                            }]),
                                        )
                                        .await?,
                                    )
                                    .with(
                                        "target_ended_at",
                                        item(world, &row_2, &text("target_ended_at")).await?,
                                    ),
                            )
                            .await?,
                        );
                    }
                    new_9.done()
                })
                .with("pending", {
                    let new_16 = NewDict::default();
                    let mut each_17 = Each::of(
                        world,
                        &world.call(&by_session, "items", Args::default()).await?,
                    )
                    .await?;
                    while let Some(thing_18) = each_17.next(world).await? {
                        let [part_19, part_20] = unpack(world, &thing_18).await?;
                        let sid = part_19;
                        let refs = part_20;
                        new_16.put(
                            sid.clone(),
                            call(world, "builtins:tuple", Args::new([refs.clone()])).await?,
                        );
                    }
                    new_16.done()
                }),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation.sessions:_stripped",
        stripped
    ),
    code!(
        "persistence.sqlite.conversation.sessions:_json_value",
        json_value
    ),
    code!(
        "persistence.sqlite.conversation.sessions:_tool_pin",
        tool_pin
    ),
    code!("persistence.sqlite.conversation.sessions:_ids", ids),
    code!("persistence.sqlite.conversation.sessions:_removed", removed),
    code!("persistence.sqlite.conversation.sessions:_listed", listed),
    code!(
        "persistence.sqlite.conversation.sessions:session_record",
        session_record
    ),
    code!(
        "persistence.sqlite.conversation.sessions:_title_refusals",
        title_refusals
    ),
    code!(
        "persistence.sqlite.conversation.sessions:_optional_list",
        optional_list
    ),
    code!(
        "persistence.sqlite.conversation.sessions:_sql_limit",
        sql_limit
    ),
    code!(
        "persistence.sqlite.conversation.sessions:_last_active",
        last_active
    ),
    code!(
        "persistence.sqlite.conversation.sessions:_list_entry",
        list_entry
    ),
    code!(
        "persistence.sqlite.conversation.sessions:_recency_entry",
        recency_entry
    ),
    code!(
        "persistence.sqlite.conversation.sessions:_read_bot_sessions",
        read_bot_sessions
    ),
    code!(
        "persistence.sqlite.conversation.sessions:_read_bot_sessions.<locals>.summary",
        read_bot_sessions_summary
    ),
    code!(
        "persistence.sqlite.conversation.sessions:_roster_session",
        roster_session
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.__init__",
        sqlite_session_repository_init
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.create",
        sqlite_session_repository_create
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.end",
        sqlite_session_repository_end
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.set_title",
        sqlite_session_repository_set_title
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.set_auto_title",
        sqlite_session_repository_set_auto_title
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.delete",
        sqlite_session_repository_delete
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.delete_many",
        sqlite_session_repository_delete_many
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.delete_if_empty",
        sqlite_session_repository_delete_if_empty
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.delete_empty",
        sqlite_session_repository_delete_empty
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.create_exclusive",
        sqlite_session_repository_create_exclusive
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.create_exclusive.<locals>._atomic",
        sqlite_session_repository_create_exclusive_atomic
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.reopen",
        sqlite_session_repository_reopen
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.retire_undrained_queue_rows",
        sqlite_session_repository_retire_undrained_queue_rows
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.promote_to_reset",
        sqlite_session_repository_promote_to_reset
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.reopen_if_explicitly_closed",
        sqlite_session_repository_reopen_if_explicitly_closed
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.discard_unadmitted",
        sqlite_session_repository_discard_unadmitted
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.set_title_source",
        sqlite_session_repository_set_title_source
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.retitle_canonical_bot_chat",
        sqlite_session_repository_retitle_canonical_bot_chat
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.retitle_canonical_bot_chat.<locals>.write",
        sqlite_session_repository_retitle_canonical_bot_chat_write
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.replace_session_config",
        sqlite_session_repository_replace_session_config
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.patch_model_config",
        sqlite_session_repository_patch_model_config
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.patch_model_config_at_tip",
        sqlite_session_repository_patch_model_config_at_tip
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.patch_model_config_at_tip.<locals>.<lambda>",
        sqlite_session_repository_patch_model_config_at_tip_lambda
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.advance_onboarding_run",
        sqlite_session_repository_advance_onboarding_run
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.advance_onboarding_run.<locals>.update",
        sqlite_session_repository_advance_onboarding_run_update
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.update_model",
        sqlite_session_repository_update_model
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.set_runtime_lock",
        sqlite_session_repository_set_runtime_lock
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.set_yolo",
        sqlite_session_repository_set_yolo
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.update_system_prompt",
        sqlite_session_repository_update_system_prompt
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.request_prompt_refresh",
        sqlite_session_repository_request_prompt_refresh
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.update_tool_pin",
        sqlite_session_repository_update_tool_pin
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.update_cwd",
        sqlite_session_repository_update_cwd
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.publish_git_metadata",
        sqlite_session_repository_publish_git_metadata
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.set_archived",
        sqlite_session_repository_set_archived
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.set_pinned",
        sqlite_session_repository_set_pinned
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.set_hidden",
        sqlite_session_repository_set_hidden
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.set_read",
        sqlite_session_repository_set_read
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.unarchive_recoverable",
        sqlite_session_repository_unarchive_recoverable
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.backfill_repo_roots",
        sqlite_session_repository_backfill_repo_roots
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.backfill_session_owners",
        sqlite_session_repository_backfill_session_owners
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.backfill_acp_session_cwds",
        sqlite_session_repository_backfill_acp_session_cwds
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.retag_worker_sessions",
        sqlite_session_repository_retag_worker_sessions
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.touch_activity",
        sqlite_session_repository_touch_activity
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.clear_activity_labels",
        sqlite_session_repository_clear_activity_labels
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.get",
        sqlite_session_repository_get
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.owns_session",
        sqlite_session_repository_owns_session
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.store_owner",
        sqlite_session_repository_store_owner
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.resolve_id",
        sqlite_session_repository_resolve_id
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.is_kanban_owned",
        sqlite_session_repository_is_kanban_owned
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.declared_scope_identity",
        sqlite_session_repository_declared_scope_identity
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.get_title",
        sqlite_session_repository_get_title
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.get_title_source",
        sqlite_session_repository_get_title_source
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.get_by_title",
        sqlite_session_repository_get_by_title
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.resolve_by_title",
        sqlite_session_repository_resolve_by_title
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.next_title_in_lineage",
        sqlite_session_repository_next_title_in_lineage
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.title_holder",
        sqlite_session_repository_title_holder
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.title_by_id_or_key",
        sqlite_session_repository_title_by_id_or_key
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.get_model_config_value",
        sqlite_session_repository_get_model_config_value
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.session_ids_with_model_config_key",
        sqlite_session_repository_session_ids_with_model_config_key
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.recent_model_config_key_ids",
        sqlite_session_repository_recent_model_config_key_ids
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.prompt_refresh_epoch",
        sqlite_session_repository_prompt_refresh_epoch
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.count_with_stored_prompt",
        sqlite_session_repository_count_with_stored_prompt
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.delete_targets",
        sqlite_session_repository_delete_targets
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.is_empty_candidate",
        sqlite_session_repository_is_empty_candidate
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.count_empty",
        sqlite_session_repository_count_empty
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.lifecycle_statuses",
        sqlite_session_repository_lifecycle_statuses
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.descendants",
        sqlite_session_repository_descendants
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.first_session_started_at",
        sqlite_session_repository_first_session_started_at
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.longest_session_id",
        sqlite_session_repository_longest_session_id
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.sessions_in_workspace",
        sqlite_session_repository_sessions_in_workspace
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.picker_session_facts",
        sqlite_session_repository_picker_session_facts
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.subagent_session_ids",
        sqlite_session_repository_subagent_session_ids
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.records_created_surface",
        sqlite_session_repository_records_created_surface
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.last_active",
        sqlite_session_repository_last_active
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.list_sessions",
        sqlite_session_repository_list_sessions
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.previews_for",
        sqlite_session_repository_previews_for
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.search_sessions",
        sqlite_session_repository_search_sessions
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.list_row",
        sqlite_session_repository_list_row
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.summary",
        sqlite_session_repository_summary
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.search_by_id",
        sqlite_session_repository_search_by_id
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.count_sessions",
        sqlite_session_repository_count_sessions
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.count_at_least",
        sqlite_session_repository_count_at_least
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.count_by_source",
        sqlite_session_repository_count_by_source
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.list_gateway_sessions",
        sqlite_session_repository_list_gateway_sessions
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.list_recent_sessions",
        sqlite_session_repository_list_recent_sessions
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.list_cron_job_runs",
        sqlite_session_repository_list_cron_job_runs
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.cron_run_identity",
        sqlite_session_repository_cron_run_identity
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.list_skill_scaffolded_sessions",
        sqlite_session_repository_list_skill_scaffolded_sessions
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.list_unlinked_telegram_sessions",
        sqlite_session_repository_list_unlinked_telegram_sessions
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.distinct_session_cwds",
        sqlite_session_repository_distinct_session_cwds
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.roster_sessions",
        sqlite_session_repository_roster_sessions
    ),
    code!(
        "persistence.sqlite.conversation.sessions:SQLiteSessionRepository.live_listing_facts",
        sqlite_session_repository_live_listing_facts
    ),
];
