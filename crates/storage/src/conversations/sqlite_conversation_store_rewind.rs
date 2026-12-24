//! `persistence.sqlite.conversation._store.rewind` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.rewind:_user_indices`
fn user_indices(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        let user_originated_turn_view = world
            .look_up("session_rules.turns:user_originated_turn_view")
            .await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([messages.clone()])).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let i = part_4;
                let m = part_5;
                if !(!world
                    .call(
                        &user_originated_turn_view,
                        "__call__",
                        Args::new([m.clone()]),
                    )
                    .await?
                    .is_none())
                {
                    continue;
                }
                all_1.push(i.clone());
            }
            all_1
        }))
    })
}

/// `persistence.sqlite.conversation._store.rewind:_comparison_content`
fn comparison_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let durable_content = world
            .look_up("session_rules.turns:_durable_content")
            .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.rewind:_loaded_view_content",
            Args::new([
                call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = world
                            .call(&message, "get", Args::new([text("role")]))
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                world
                    .call(
                        &durable_content,
                        "__call__",
                        Args::new([world
                            .call(&message, "get", Args::new([text("content")]))
                            .await?]),
                    )
                    .await?,
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.rewind:retain_refused_turn_for_display`
fn retain_refused_turn_for_display(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let notice = locals.shared("notice");
        let boundary_row_id = locals.take("boundary_row_id");
        let plan = call(
            world,
            "persistence.sqlite.conversation._store.rewind:_plan_refused_retention",
            Args::new([holder.get(), session_id.get(), boundary_row_id.clone()]),
        )
        .await?;
        if plan.is_none() {
            return Ok(Val::Bool(false));
        }
        let [part_1, part_2, part_3] = unpack(world, &plan).await?;
        let target_row_id = Shared::of(part_1);
        let preserve_handoff = Shared::of(part_2);
        let expected_active_ids = Shared::of(part_3);
        let do_ = world.closure("persistence.sqlite.conversation._store.rewind:retain_refused_turn_for_display.<locals>._do", &[], retain_refused_turn_for_display_do, vec![Param { name: "conn", kind: "", default: None }], &[("expected_active_ids", &expected_active_ids), ("holder", &holder), ("notice", &notice), ("preserve_handoff", &preserve_handoff), ("session_id", &session_id), ("target_row_id", &target_row_id)]);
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

/// `persistence.sqlite.conversation._store.rewind:retain_refused_turn_for_display.<locals>._do`
fn retain_refused_turn_for_display_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let expected_active_ids = locals.shared("expected_active_ids");
        let holder = locals.shared("holder");
        let notice = locals.shared("notice");
        let preserve_handoff = locals.shared("preserve_handoff");
        let session_id = locals.shared("session_id");
        let target_row_id = locals.shared("target_row_id");
        call(
            world,
            "persistence.sqlite.conversation._store.rewind:rewind_in_transaction",
            Args::new([
                holder.get(),
                conn.clone(),
                session_id.get(),
                target_row_id.get(),
            ])
            .with("preserve_compaction_handoff", preserve_handoff.get())
            .with("expected_active_ids", expected_active_ids.get()),
        )
        .await?;
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT display_metadata FROM messages WHERE id = ? AND session_id = ?"), Val::tuple([target_row_id.get(), session_id.get()])])).await?, "fetchone", Args::default()).await?;
        if row.is_none() {
            return Ok(Val::Bool(false));
        }
        let meta = {
            let first_1 = call(
                world,
                "persistence.sqlite.conversation._store.rewind:_decode_display_metadata",
                Args::new([item(world, &row, &text("display_metadata")).await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let new_3 = {
            let new_2 = NewDict::default();
            new_2.put(text("notice"), notice.get());
            new_2.done()
        };
        put_item(
            world,
            &meta,
            &world
                .look_up(
                    "persistence.sqlite.conversation._store.rewind:CONTENT_REFUSED_METADATA_KEY",
                )
                .await?,
            new_3,
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("UPDATE messages SET compacted = 1, display_kind = ?, display_metadata = ? WHERE id = ? AND session_id = ?"), Val::tuple([world.look_up("persistence.sqlite.conversation._store.rewind:CONTENT_REFUSED_DISPLAY_KIND").await?, call(world, "persistence.sqlite.conversation._store.rewind:_encode_display_metadata", Args::new([meta.clone()])).await?, target_row_id.get(), session_id.get()])])).await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.conversation._store.rewind:_plan_refused_retention`
fn plan_refused_retention(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let boundary_row_id = locals.take("boundary_row_id");
        let split_user_originated_turn = world
            .look_up("session_rules.turns:split_user_originated_turn")
            .await?;
        if world
            .is_instance(&boundary_row_id, &world.name("builtins:int")?)
            .await?
            && (ordered(
                world,
                &boundary_row_id,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            let mut row = Val::None;
            let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
            let entered_3 = enter(world, &scope_1).await?;
            let done_2 = block(async {
let conn = entered_3;
row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT role, active, content, display_metadata FROM messages WHERE id = ? AND session_id = ?"), Val::tuple([boundary_row_id.clone(), session_id.clone()])])).await?, "fetchone", Args::default()).await?;
Ok(Flow::Next)
}).await;
            leave(world, &scope_1, done_2).await?;
            if !row.is_none()
                && (equal(
                    world,
                    &item(world, &row, &text("role")).await?,
                    &text("user"),
                )
                .await?)
                && world
                    .is_true(&item(world, &row, &text("active")).await?)
                    .await?
            {
                let decoded = {
                    let new_4 = NewDict::default();
                    new_4.put(text("role"), text("user"));
                    new_4.put(
                        text("content"),
                        call(
                            world,
                            "persistence.sqlite.conversation._store.rewind:_decode_content",
                            Args::new([item(world, &row, &text("content")).await?]),
                        )
                        .await?,
                    );
                    new_4.put(text("display_metadata"), call(world, "persistence.sqlite.conversation._store.rewind:_decode_display_metadata", Args::new([item(world, &row, &text("display_metadata")).await?])).await?);
                    new_4.done()
                };
                let [part_5, part_6] = unpack(
                    world,
                    &world
                        .call(
                            &split_user_originated_turn,
                            "__call__",
                            Args::new([decoded.clone()]),
                        )
                        .await?,
                )
                .await?;
                let handoff = part_5;
                let _live_view = part_6;
                return Ok(Val::tuple([
                    boundary_row_id.clone(),
                    Val::Bool(!handoff.is_none()),
                    call(
                        world,
                        "persistence.sqlite.conversation._store.rewind:get_active_message_ids",
                        Args::new([holder.clone(), session_id.clone()]),
                    )
                    .await?,
                ]));
            }
        }
        let mut plan = Val::None;
        let mut done_7 = block(async {
            plan = call(
                world,
                "persistence.sqlite.conversation._store.rewind:plan_user_turn_rewind",
                Args::new([holder.clone(), session_id.clone(), Val::Int(-1)]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.look_up("persistence.sqlite.conversation._store.rewind:RewindTargetUnavailableError").await?).await? {
done_7 = block(async {
return Ok(Flow::Return(Val::None));
}).await;
}
        }
        match done_7? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([
            world.get(&plan, "target_row_id").await?,
            Val::Bool(!world.get(&plan, "scaffold").await?.is_none()),
            world.get(&plan, "expected_active_ids").await?,
        ]))
    })
}

/// `persistence.sqlite.conversation._store.rewind:rewind_user_turn`
fn rewind_user_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let mut user_ordinal = locals.take("user_ordinal");
        let warm_history = locals.take("warm_history");
        let require_retryable = locals.take("require_retryable");
        let require_composite = locals.take("require_composite");
        let adopt_row_ids = locals.take("adopt_row_ids");
        let db_persisted_marker = world
            .look_up("session_rules.turns:_DB_PERSISTED_MARKER")
            .await?;
        let flatten_message_text = world
            .look_up("session_rules.turns:flatten_message_text")
            .await?;
        let message_uid = world.look_up("session_rules.turns:MESSAGE_UID").await?;
        let message_uid_or_none = world
            .look_up("session_rules.turns:message_uid_or_none")
            .await?;
        let plan = call(
            world,
            "persistence.sqlite.conversation._store.rewind:plan_user_turn_rewind",
            Args::new([holder.clone(), session_id.clone(), user_ordinal.clone()])
                .with("warm_history", warm_history.clone())
                .with("require_retryable", require_retryable.clone())
                .with("require_composite", require_composite.clone()),
        )
        .await?;
        let [part_1, part_2, part_3, part_4, part_5, part_6, part_7] = unpack(
            world,
            &Val::tuple([
                world.get(&plan, "prefix").await?,
                world.get(&plan, "durable_prefix").await?,
                world.get(&plan, "live_view").await?,
                world.get(&plan, "live_text").await?,
                world.get(&plan, "scaffold").await?,
                world.get(&plan, "durable_user").await?,
                world.get(&plan, "user_ordinal").await?,
            ]),
        )
        .await?;
        let prefix = part_1;
        let durable_prefix = part_2;
        let live_view = part_3;
        let live_text = part_4;
        let scaffold = part_5;
        let durable_user = part_6;
        user_ordinal = part_7;
        let mut result = Val::None;
        let mut done_8 = block(async {
            result = call(
                world,
                "persistence.sqlite.conversation._store.rewind:rewind_to_message",
                Args::new([
                    holder.clone(),
                    session_id.clone(),
                    world.get(&plan, "target_row_id").await?,
                ])
                .with(
                    "preserve_compaction_handoff",
                    Val::Bool(!scaffold.is_none()),
                )
                .with(
                    "expected_active_ids",
                    world.get(&plan, "expected_active_ids").await?,
                )
                .with(
                    "expected_target_content",
                    world.get(&plan, "expected_target_content").await?,
                ),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_8 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:ValueError")?).await? {
                let exc = Val::from(error_9.clone());
                done_8 = block(async {
return Err(raised_from(world, &call(world, "persistence.sqlite.conversation._store.rewind:RewindTargetUnavailableError", Args::new([call(world, "builtins:str", Args::new([exc.clone()])).await?])).await?, &exc).await);
}).await;
            }
        }
        done_8?;
        if !scaffold.is_none() {
            let replacement_id = world
                .call(&result, "get", Args::new([text("replacement_message_id")]))
                .await?;
            if !(world
                .is_instance(&replacement_id, &world.name("builtins:int")?)
                .await?)
                || !world.is_true(&durable_prefix).await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([text("rewind did not retain its compaction handoff")]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .call(
                    &item(world, &durable_prefix, &Val::Int(-1)).await?,
                    "update",
                    Args::new([{
                        let new_10 = NewDict::default();
                        new_10.put(text("_row_id"), replacement_id.clone());
                        new_10.put(db_persisted_marker.clone(), Val::Bool(true));
                        new_10.done()
                    }]),
                )
                .await?;
            let mut replacement_uid = Val::None;
            if world
                .is_true(&{
                    replacement_uid = world
                        .call(&result, "get", Args::new([text("replacement_message_uid")]))
                        .await?;
                    replacement_uid.clone()
                })
                .await?
            {
                let new_11 = replacement_uid.clone();
                put_item(
                    world,
                    &item(world, &durable_prefix, &Val::Int(-1)).await?,
                    &message_uid,
                    new_11,
                )
                .await?;
            }
            let new_12 = item(world, &durable_prefix, &Val::Int(-1)).await?;
            put_item(world, &prefix, &Val::Int(-1), new_12).await?;
        }
        if world.is_true(&adopt_row_ids).await?
            && (!is_same(&prefix, &durable_prefix))
            && (equal(
                world,
                &call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                &call(world, "builtins:len", Args::new([durable_prefix.clone()])).await?,
            )
            .await?)
            && {
                let mut found_17 = true;
                let mut each_19 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:zip",
                        Args::new([prefix.clone(), durable_prefix.clone()]),
                    )
                    .await?,
                )
                .await?;
                'search_18: while let Some(thing_20) = each_19.next(world).await? {
                    let [part_21, part_22] = unpack(world, &thing_20).await?;
                    let warm_2 = part_21;
                    let durable_message_2 = part_22;
                    if !((equal(
                        world,
                        &world
                            .call(&warm_2, "get", Args::new([text("role")]))
                            .await?,
                        &world
                            .call(&durable_message_2, "get", Args::new([text("role")]))
                            .await?,
                    )
                    .await?)
                        && (equal(
                            world,
                            &call(
                                world,
                                "builtins:bool",
                                Args::new([world
                                    .call(&warm_2, "get", Args::new([text("display_kind")]))
                                    .await?]),
                            )
                            .await?,
                            &call(
                                world,
                                "builtins:bool",
                                Args::new([world
                                    .call(
                                        &durable_message_2,
                                        "get",
                                        Args::new([text("display_kind")]),
                                    )
                                    .await?]),
                            )
                            .await?,
                        )
                        .await?)
                        && (equal(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.conversation._store.rewind:_comparison_content",
                                Args::new([warm_2.clone()]),
                            )
                            .await?,
                            &call(
                                world,
                                "persistence.sqlite.conversation._store.rewind:_comparison_content",
                                Args::new([durable_message_2.clone()]),
                            )
                            .await?,
                        )
                        .await?))
                    {
                        found_17 = false;
                        break 'search_18;
                    }
                }
                found_17
            }
        {
            let mut row_id = Val::None;
            let mut uid = Val::None;
            let mut each_13 = Each::of(
                world,
                &call(
                    world,
                    "builtins:zip",
                    Args::new([prefix.clone(), durable_prefix.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_14) = each_13.next(world).await? {
                let [part_15, part_16] = unpack(world, &thing_14).await?;
                let warm = part_15;
                let durable_message = part_16;
                if world
                    .is_instance(
                        &{
                            row_id = world
                                .call(&durable_message, "get", Args::new([text("_row_id")]))
                                .await?;
                            row_id.clone()
                        },
                        &world.name("builtins:int")?,
                    )
                    .await?
                {
                    put_item(world, &warm, &text("_row_id"), row_id.clone()).await?;
                }
                if world
                    .is_true(&{
                        uid = world
                            .call(
                                &message_uid_or_none,
                                "__call__",
                                Args::new([durable_message.clone()]),
                            )
                            .await?;
                        uid.clone()
                    })
                    .await?
                {
                    put_item(world, &warm, &message_uid, uid.clone()).await?;
                }
            }
        }
        call(
            world,
            "persistence.sqlite.conversation._store.rewind:RewindOutcome",
            Args::default()
                .with("prefix", prefix.clone())
                .with("live_view", live_view.clone())
                .with(
                    "live_text",
                    if !live_text.is_none() {
                        live_text.clone()
                    } else {
                        world
                            .call(
                                &flatten_message_text,
                                "__call__",
                                Args::new([world
                                    .call(&live_view, "get", Args::new([text("content")]))
                                    .await?]),
                            )
                            .await?
                    },
                )
                .with(
                    "rewound_count",
                    call(
                        world,
                        "builtins:int",
                        Args::new([world
                            .call(
                                &result,
                                "get",
                                Args::new([text("rewound_count"), Val::Int(0)]),
                            )
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "turns_undone",
                    op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:len", Args::new([durable_user.clone()])).await?,
                        &user_ordinal,
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.rewind:plan_user_turn_rewind`
fn plan_user_turn_rewind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let mut user_ordinal = locals.take("user_ordinal");
        let warm_history = locals.take("warm_history");
        let require_retryable = locals.take("require_retryable");
        let require_composite = locals.take("require_composite");
        let history_before_user_originated_turn = world
            .look_up("session_rules.turns:history_before_user_originated_turn")
            .await?;
        let retryable_user_text = world
            .look_up("session_rules.turns:retryable_user_text")
            .await?;
        let split_user_originated_turn = world
            .look_up("session_rules.turns:split_user_originated_turn")
            .await?;
        let user_originated_turn_view = world
            .look_up("session_rules.turns:user_originated_turn_view")
            .await?;
        let is_ephemeral_scaffolding = world
            .look_up("session_rules.turns:_is_ephemeral_scaffolding")
            .await?;
        let expected_active_ids = call(
            world,
            "persistence.sqlite.conversation._store.rewind:get_active_message_ids",
            Args::new([holder.clone(), session_id.clone()]),
        )
        .await?;
        let stored = call(
            world,
            "persistence.sqlite.conversation._store.rewind:get_messages_as_conversation",
            Args::new([holder.clone(), session_id.clone()])
                .with("include_row_ids", Val::Bool(true)),
        )
        .await?;
        let durable = call(
            world,
            "persistence.sqlite.conversation._store.rewind:get_messages_as_conversation",
            Args::new([holder.clone(), session_id.clone()])
                .with("include_row_ids", Val::Bool(true))
                .with("repair_alternation", Val::Bool(true)),
        )
        .await?;
        let durable_user = call(
            world,
            "persistence.sqlite.conversation._store.rewind:_user_indices",
            Args::new([durable.clone()]),
        )
        .await?;
        if ordered(
            world,
            &user_ordinal,
            &Val::Int(0),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            user_ordinal = call(
                world,
                "builtins:max",
                Args::new([
                    op(
                        world,
                        Op::Add,
                        &call(world, "builtins:len", Args::new([durable_user.clone()])).await?,
                        &user_ordinal,
                    )
                    .await?,
                    Val::Int(0),
                ]),
            )
            .await?;
        }
        if ordered(
            world,
            &user_ordinal,
            &call(world, "builtins:len", Args::new([durable_user.clone()])).await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.rewind:RewindTargetUnavailableError",
                    Args::new([text("target user message is no longer in session history")]),
                )
                .await?,
            )
            .await);
        }
        let target_index = item(world, &durable_user, &user_ordinal).await?;
        let target = item(world, &durable, &target_index).await?;
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &history_before_user_originated_turn,
                    "__call__",
                    Args::new([durable.clone(), target_index.clone()]),
                )
                .await?,
        )
        .await?;
        let durable_prefix = part_1;
        let live_view = part_2;
        let [part_3, part_4] = unpack(
            world,
            &world
                .call(
                    &split_user_originated_turn,
                    "__call__",
                    Args::new([target.clone()]),
                )
                .await?,
        )
        .await?;
        let scaffold = part_3;
        let _unused = part_4;
        if world.is_true(&require_composite).await? && scaffold.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.rewind:RewindTargetUnavailableError",
                    Args::new([text("target user message is not a compaction carrier")]),
                )
                .await?,
            )
            .await);
        }
        let mut prefix = durable_prefix.clone();
        if !warm_history.is_none() {
            let warm = list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(world, &warm_history).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let m = thing_7;
                    if !(!(world
                        .is_true(
                            &world
                                .call(
                                    &is_ephemeral_scaffolding,
                                    "__call__",
                                    Args::new([m.clone()]),
                                )
                                .await?,
                        )
                        .await?))
                    {
                        continue;
                    }
                    all_5.push(m.clone());
                }
                all_5
            });
            let warm_user = call(
                world,
                "persistence.sqlite.conversation._store.rewind:_user_indices",
                Args::new([warm.clone()]),
            )
            .await?;
            if !equal(
                world,
                &call(world, "builtins:len", Args::new([warm_user.clone()])).await?,
                &call(world, "builtins:len", Args::new([durable_user.clone()])).await?,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([world
                            .look_up(
                                "persistence.sqlite.conversation._store.rewind:_HISTORY_CHANGED",
                            )
                            .await?]),
                    )
                    .await?,
                )
                .await);
            }
            let [part_8, part_9] = unpack(
                world,
                &world
                    .call(
                        &history_before_user_originated_turn,
                        "__call__",
                        Args::new([warm.clone(), item(world, &warm_user, &user_ordinal).await?]),
                    )
                    .await?,
            )
            .await?;
            prefix = part_8;
            let warm_live_view = part_9;
            if !equal(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.rewind:_comparison_content",
                    Args::new([live_view.clone()]),
                )
                .await?,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.rewind:_comparison_content",
                    Args::new([warm_live_view.clone()]),
                )
                .await?,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([world
                            .look_up(
                                "persistence.sqlite.conversation._store.rewind:_HISTORY_CHANGED",
                            )
                            .await?]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let live_text = if world.is_true(&require_retryable).await? {
            world
                .call(
                    &retryable_user_text,
                    "__call__",
                    Args::new([world
                        .call(&live_view, "get", Args::new([text("content")]))
                        .await?]),
                )
                .await?
        } else {
            Val::None
        };
        let target_row_id = world
            .call(&target, "get", Args::new([text("_row_id")]))
            .await?;
        if !(world
            .is_instance(&target_row_id, &world.name("builtins:int")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("rewind target has no durable row identity")]),
                )
                .await?,
            )
            .await);
        }
        let stored_view = {
            let mut found_10 = None;
            let mut each_12 = Each::of(world, &stored).await?;
            'search_11: while let Some(thing_13) = each_12.next(world).await? {
                let m = thing_13;
                if !(equal(
                    world,
                    &world.call(&m, "get", Args::new([text("_row_id")])).await?,
                    &target_row_id,
                )
                .await?)
                {
                    continue;
                }
                found_10 = Some(
                    world
                        .call(
                            &user_originated_turn_view,
                            "__call__",
                            Args::new([m.clone()]),
                        )
                        .await?,
                );
                break 'search_11;
            }
            match found_10 {
                Some(found_10) => found_10,
                None => Val::None,
            }
        };
        if stored_view.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([world
                        .look_up("persistence.sqlite.conversation._store.rewind:_HISTORY_CHANGED")
                        .await?]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite.conversation._store.rewind:RewindPlan",
            Args::default()
                .with("target_row_id", target_row_id.clone())
                .with("expected_active_ids", expected_active_ids.clone())
                .with(
                    "expected_target_content",
                    world
                        .call(&stored_view, "get", Args::new([text("content")]))
                        .await?,
                )
                .with("scaffold", scaffold.clone())
                .with("prefix", prefix.clone())
                .with("durable_prefix", durable_prefix.clone())
                .with("live_view", live_view.clone())
                .with("live_text", live_text.clone())
                .with("durable_user", durable_user.clone())
                .with("user_ordinal", user_ordinal.clone()),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.rewind:_user_indices",
        user_indices
    ),
    code!(
        "persistence.sqlite.conversation._store.rewind:_comparison_content",
        comparison_content
    ),
    code!(
        "persistence.sqlite.conversation._store.rewind:retain_refused_turn_for_display",
        retain_refused_turn_for_display
    ),
    code!(
        "persistence.sqlite.conversation._store.rewind:retain_refused_turn_for_display.<locals>._do",
        retain_refused_turn_for_display_do
    ),
    code!(
        "persistence.sqlite.conversation._store.rewind:_plan_refused_retention",
        plan_refused_retention
    ),
    code!(
        "persistence.sqlite.conversation._store.rewind:rewind_user_turn",
        rewind_user_turn
    ),
    code!(
        "persistence.sqlite.conversation._store.rewind:plan_user_turn_rewind",
        plan_user_turn_rewind
    ),
];
