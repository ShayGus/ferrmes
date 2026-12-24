//! `persistence.sqlite.conversation._store.core` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.core:SessionResumeTooLargeError.__init__`
fn session_resume_too_large_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message_count = locals.take("message_count");
        let limit = locals.take("limit");
        let scope = locals.take("scope");
        let [part_1, part_2] =
            unpack(world, &Val::tuple([message_count.clone(), limit.clone()])).await?;
        world.set(&this, "message_count", part_1).await?;
        world.set(&this, "limit", part_2).await?;
        world.set(&this, "scope", scope.clone()).await?;
        world.call(&call(world, "builtins:super", Args::new([world.class_value("persistence.sqlite.conversation._store.core:SessionResumeTooLargeError"), this.clone()])).await?, "__init__", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("This session is too long to reload safely (");
shown_3 += &shown(world, &message_count, ' ', "").await?;
shown_3.push_str(" messages; limit ");
shown_3 += &shown(world, &limit, ' ', "").await?;
shown_3.push_str("). Start a fresh chat and keep a copy with the dashboard Sessions page's Export action or `hermes sessions export --format md --session-id <id>` (neither is capped), or raise the limit with `hermes config set sessions.max_resume_messages 0`.");
Val::from(shown_3) }])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.core:SessionExportTooLargeError.__init__`
fn session_export_too_large_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let message_count = locals.take("message_count");
        let limit = locals.take("limit");
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([session_id.clone(), message_count.clone(), limit.clone()]),
        )
        .await?;
        world.set(&this, "session_id", part_1).await?;
        world.set(&this, "message_count", part_2).await?;
        world.set(&this, "limit", part_3).await?;
        world.call(&call(world, "builtins:super", Args::new([world.class_value("persistence.sqlite.conversation._store.core:SessionExportTooLargeError"), this.clone()])).await?, "__init__", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("Session '");
shown_4 += &shown(world, &session_id, ' ', "").await?;
shown_4.push_str("' has more than ");
shown_4 += &shown(world, &limit, ' ', ",").await?;
shown_4.push_str(" exportable messages; the JSON/JSONL backup is built in memory and capped per session. Use the dashboard Sessions page's streaming Export action, or set sessions.max_export_messages: 0 in config.yaml to disable the guard.");
Val::from(shown_4) }])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.core:_is_background_review_harness_message`
fn is_background_review_harness_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        if !(world
            .is_instance(&msg, &world.name("builtins:dict")?)
            .await?)
            || (!contains(
                world,
                &set(world, vec![text("user"), text("system")]).await?,
                &world.call(&msg, "get", Args::new([text("role")])).await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let content = world
            .call(&msg, "get", Args::new([text("content")]))
            .await?;
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&content, &world.name("builtins:str")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                world.call(&world.call(&content, "lstrip", Args::default()).await?, "startswith", Args::new([world.look_up("persistence.sqlite.conversation._store.core:_REVIEW_HARNESS_PREFIXES").await?])).await?
            } else {
                first_1
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.core:_strip_background_review_harness`
fn strip_background_review_harness(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        if !world.is_true(&messages).await? {
            return Ok(messages.clone());
        }
        let out = list(vec![]);
        let mut skip_next_assistant = Val::Bool(false);
        let mut previous_was_harness = Val::Bool(false);
        let mut each_1 = Each::of(world, &messages).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let msg = thing_2;
            if world.is_true(&call(world, "persistence.sqlite.conversation._store.core:_is_background_review_harness_message", Args::new([msg.clone()])).await?).await? {
skip_next_assistant = Val::Bool(!world.is_true(&previous_was_harness).await?);
previous_was_harness = Val::Bool(true);
continue;
}
            if world.is_true(&skip_next_assistant).await? {
                skip_next_assistant = Val::Bool(false);
                if world
                    .is_instance(&msg, &world.name("builtins:dict")?)
                    .await?
                    && (equal(
                        world,
                        &world.call(&msg, "get", Args::new([text("role")])).await?,
                        &text("assistant"),
                    )
                    .await?)
                {
                    previous_was_harness = Val::Bool(false);
                    continue;
                }
            }
            previous_was_harness = Val::Bool(false);
            world.call(&out, "append", Args::new([msg.clone()])).await?;
        }
        Ok(out.clone())
    })
}

/// `persistence.sqlite.conversation._store.core:_is_stale_tool_call_marker_message`
fn is_stale_tool_call_marker_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        if !(world
            .is_instance(&msg, &world.name("builtins:dict")?)
            .await?)
            || (!equal(
                world,
                &world.call(&msg, "get", Args::new([text("role")])).await?,
                &text("assistant"),
            )
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(&msg, "get", Args::new([text("tool_calls")]))
                        .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let content = world
            .call(&msg, "get", Args::new([text("content")]))
            .await?;
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&content, &world.name("builtins:str")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                call(world, "builtins:bool", Args::new([world.call(&world.look_up("persistence.sqlite.conversation._store.core:_STALE_TOOL_CALL_MARKER_RE").await?, "fullmatch", Args::new([world.call(&content, "strip", Args::default()).await?])).await?])).await?
            } else {
                first_1
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.core:_strip_stale_tool_call_markers`
fn strip_stale_tool_call_markers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        let mut repaired = Val::Int(0);
        let mut each_1 = Each::of(world, &call(world, "builtins:filter", Args::new([world.look_up("persistence.sqlite.conversation._store.core:_is_stale_tool_call_marker_message").await?, messages.clone()])).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let msg = thing_2;
            put_item(world, &msg, &text("content"), text("")).await?;
            repaired = change(world, Op::Add, &repaired, &Val::Int(1)).await?;
        }
        if world.is_true(&repaired).await? {
            world.call(&world.look_up("persistence.sqlite.conversation._store.core:logger").await?, "info", Args::new([text("Cleared %d stale tool-call marker message(s) while restoring session (#78148)"), repaired.clone()])).await?;
        }
        Ok(messages.clone())
    })
}

/// `persistence.sqlite.conversation._store.core:_delete_unreferenced_system_prompts`
fn delete_unreferenced_system_prompts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        world.call(&conn, "execute", Args::new([text("DELETE FROM system_prompts WHERE NOT EXISTS (SELECT 1 FROM sessions WHERE sessions.system_prompt_hash = system_prompts.hash) AND NOT EXISTS (SELECT 1 FROM sessions WHERE sessions.tool_names = system_prompts.hash)")])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.core:row_dict`
fn row_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        if !(world
            .is_instance(&row, &world.look_up("sqlite3:Row").await?)
            .await?)
        {
            return call(world, "builtins:dict", Args::new([row.clone()])).await;
        }
        let keys = world.call(&row, "keys", Args::default()).await?;
        if !equal(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([set(world, {
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &keys).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let key = thing_3;
                        all_1.push(world.call(&key, "lower", Args::default()).await?);
                    }
                    all_1
                })
                .await?]),
            )
            .await?,
            &call(world, "builtins:len", Args::new([keys.clone()])).await?,
        )
        .await?
        {
            return call(world, "builtins:dict", Args::new([row.clone()])).await;
        }
        call(
            world,
            "builtins:dict",
            Args::new([call(
                world,
                "builtins:zip",
                Args::new([keys.clone(), row.clone()]),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.core:_session_row_dict`
fn session_row_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let data = call(
            world,
            "persistence.sqlite.conversation._store.core:row_dict",
            Args::new([row.clone()]),
        )
        .await?;
        let mut resolved = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([text("system_prompt"), text("tool_names")]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let column = thing_2;
            if contains(world, &data, &{
                let mut shown_4 = String::new();
                shown_4.push_str("_");
                shown_4 += &shown(world, &column, ' ', "").await?;
                shown_4.push_str("_resolved");
                Val::from(shown_4)
            })
            .await?
            {
                resolved = world
                    .call(
                        &data,
                        "pop",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("_");
                            shown_3 += &shown(world, &column, ' ', "").await?;
                            shown_3.push_str("_resolved");
                            Val::from(shown_3)
                        }]),
                    )
                    .await?;
                if contains(world, &data, &column).await? {
                    put_item(world, &data, &column, resolved.clone()).await?;
                }
            }
        }
        if !(world
            .is_true(
                &world
                    .call(&data, "get", Args::new([text("_reset_from")]))
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(&data, "get", Args::new([text("_branched_from")]))
                        .await?,
                )
                .await?
            && (!world
                .call(&data, "get", Args::new([text("fork_after_row_id")]))
                .await?
                .is_none()))
        {
            let raw = world
                .call(&data, "get", Args::new([text("model_config")]))
                .await?;
            let mut cfg = Val::None;
            if world
                .is_instance(&raw, &world.name("builtins:str")?)
                .await?
                && world.is_true(&raw).await?
            {
                let mut done_5 = block(async {
                    cfg = call(world, "json:loads", Args::new([raw.clone()])).await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_6) = &done_5 {
                    let error_6 = error_6.clone();
                    if takes(
                        world,
                        &error_6,
                        &Val::tuple([
                            world.name("builtins:TypeError")?,
                            world.name("builtins:ValueError")?,
                        ]),
                    )
                    .await?
                    {
                        done_5 = block(async {
                            cfg = Val::None;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                done_5?;
            } else if world
                .is_instance(&raw, &world.name("builtins:dict")?)
                .await?
            {
                cfg = raw.clone();
            }
            if world
                .is_instance(&cfg, &world.name("builtins:dict")?)
                .await?
            {
                let mut value = Val::None;
                if !(world
                    .is_true(
                        &world
                            .call(&data, "get", Args::new([text("_reset_from")]))
                            .await?,
                    )
                    .await?)
                {
                    value = world
                        .call(&cfg, "get", Args::new([text("_reset_from")]))
                        .await?;
                    if world
                        .is_instance(&value, &world.name("builtins:str")?)
                        .await?
                        && world
                            .is_true(&world.call(&value, "strip", Args::default()).await?)
                            .await?
                    {
                        put_item(
                            world,
                            &data,
                            &text("_reset_from"),
                            world.call(&value, "strip", Args::default()).await?,
                        )
                        .await?;
                    }
                }
                if !(world
                    .is_true(
                        &world
                            .call(&data, "get", Args::new([text("_branched_from")]))
                            .await?,
                    )
                    .await?)
                {
                    value = world
                        .call(&cfg, "get", Args::new([text("_branched_from")]))
                        .await?;
                    if world
                        .is_instance(&value, &world.name("builtins:str")?)
                        .await?
                        && world
                            .is_true(&world.call(&value, "strip", Args::default()).await?)
                            .await?
                    {
                        put_item(
                            world,
                            &data,
                            &text("_branched_from"),
                            world.call(&value, "strip", Args::default()).await?,
                        )
                        .await?;
                    }
                }
                if world
                    .call(&data, "get", Args::new([text("fork_after_row_id")]))
                    .await?
                    .is_none()
                {
                    let fork_id = world
                        .call(&cfg, "get", Args::new([text("_fork_after_row_id")]))
                        .await?;
                    if world
                        .is_instance(&fork_id, &world.name("builtins:int")?)
                        .await?
                        && !(world
                            .is_instance(&fork_id, &world.name("builtins:bool")?)
                            .await?)
                        && (ordered(world, &fork_id, &Val::Int(0), std::cmp::Ordering::is_ge)
                            .await?)
                    {
                        put_item(world, &data, &text("fork_after_row_id"), fork_id.clone()).await?;
                    }
                }
            }
        }
        Ok(data.clone())
    })
}

/// `persistence.sqlite.conversation._store.core:retag_kanban_worker_sessions`
fn retag_kanban_worker_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let workspaces_root = locals.take("workspaces_root");
        let prefix = Shared::of(
            world
                .call(
                    &call(world, "builtins:str", Args::new([workspaces_root.clone()])).await?,
                    "rstrip",
                    Args::new([text("/\\")]),
                )
                .await?,
        );
        if !world.is_true(&prefix.get()).await? {
            return Ok(Val::Int(0));
        }
        let gate = Shared::of({
            let mut shown_1 = String::new();
            shown_1.push_str("kanban_worker_source_retagged:");
            shown_1 += &shown(world, &prefix.get(), ' ', "").await?;
            Val::from(shown_1)
        });
        if equal(
            world,
            &world
                .call(&holder.get(), "get_meta", Args::new([gate.get()]))
                .await?,
            &text("1"),
        )
        .await?
        {
            return Ok(Val::Int(0));
        }
        let do_ = world.closure(
            "persistence.sqlite.conversation._store.core:retag_kanban_worker_sessions.<locals>._do",
            &[],
            retag_kanban_worker_sessions_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[("gate", &gate), ("holder", &holder), ("prefix", &prefix)],
        );
        world
            .call(&holder.get(), "_execute_write", Args::new([do_.clone()]))
            .await
    })
}

/// `persistence.sqlite.conversation._store.core:retag_kanban_worker_sessions.<locals>._do`
fn retag_kanban_worker_sessions_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let gate = locals.shared("gate");
        let holder = locals.shared("holder");
        let prefix = locals.shared("prefix");
        let esc = call(
            world,
            "persistence.sqlite.conversation._store.core:_escape_like",
            Args::new([prefix.get()]),
        )
        .await?;
        let cursor = world.call(&conn, "execute", Args::new([text("UPDATE sessions SET source = 'kanban' WHERE source = 'cli' AND (cwd = ? OR cwd LIKE ? ESCAPE '\\' OR cwd LIKE ? ESCAPE '\\')"), Val::tuple([prefix.get(), { let mut shown_1 = String::new();
shown_1 += &shown(world, &esc, ' ', "").await?;
shown_1.push_str("/%");
Val::from(shown_1) }, { let mut shown_2 = String::new();
shown_2 += &shown(world, &esc, ' ', "").await?;
shown_2.push_str("\\\\%");
Val::from(shown_2) }])])).await?;
        let retagged = {
            let first_3 = world.get(&cursor, "rowcount").await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                Val::Int(0)
            }
        };
        world
            .call(
                &holder.get(),
                "set_meta",
                Args::new([gate.get(), text("1")]).with("cursor", cursor.clone()),
            )
            .await?;
        Ok(retagged.clone())
    })
}

/// `persistence.sqlite.conversation._store.core:is_kanban_owned_session`
fn is_kanban_owned_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let resume_lineage_ids = world
            .look_up("persistence.sqlite.conversation._store.messages:_resume_lineage_ids")
            .await?;
        let lineage = world
            .call(
                &resume_lineage_ids,
                "__call__",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
        if !world.is_true(&lineage).await? {
            return Ok(Val::Bool(false));
        }
        let rows = world
            .call(
                &holder,
                "_read_all",
                Args::new([
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("SELECT 1 FROM sessions WHERE id IN (");
                        shown_1 += &shown(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.conversation._store.core:_placeholders",
                                Args::new([lineage.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(
                            ") AND (source = 'kanban' OR created_source = 'kanban') LIMIT 1",
                        );
                        Val::from(shown_1)
                    },
                    call(world, "builtins:tuple", Args::new([lineage.clone()])).await?,
                ]),
            )
            .await?;
        call(world, "builtins:bool", Args::new([rows.clone()])).await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.core:SessionResumeTooLargeError.__init__",
        session_resume_too_large_error_init
    ),
    code!(
        "persistence.sqlite.conversation._store.core:SessionExportTooLargeError.__init__",
        session_export_too_large_error_init
    ),
    code!(
        "persistence.sqlite.conversation._store.core:_is_background_review_harness_message",
        is_background_review_harness_message
    ),
    code!(
        "persistence.sqlite.conversation._store.core:_strip_background_review_harness",
        strip_background_review_harness
    ),
    code!(
        "persistence.sqlite.conversation._store.core:_is_stale_tool_call_marker_message",
        is_stale_tool_call_marker_message
    ),
    code!(
        "persistence.sqlite.conversation._store.core:_strip_stale_tool_call_markers",
        strip_stale_tool_call_markers
    ),
    code!(
        "persistence.sqlite.conversation._store.core:_delete_unreferenced_system_prompts",
        delete_unreferenced_system_prompts
    ),
    code!(
        "persistence.sqlite.conversation._store.core:row_dict",
        row_dict
    ),
    code!(
        "persistence.sqlite.conversation._store.core:_session_row_dict",
        session_row_dict
    ),
    code!(
        "persistence.sqlite.conversation._store.core:retag_kanban_worker_sessions",
        retag_kanban_worker_sessions
    ),
    code!(
        "persistence.sqlite.conversation._store.core:retag_kanban_worker_sessions.<locals>._do",
        retag_kanban_worker_sessions_do
    ),
    code!(
        "persistence.sqlite.conversation._store.core:is_kanban_owned_session",
        is_kanban_owned_session
    ),
];
