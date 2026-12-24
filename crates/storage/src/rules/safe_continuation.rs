//! `session_rules.safe_continuation` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.safe_continuation:_has_nonempty_text`
fn has_nonempty_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let content = world
            .call(&msg, "get", Args::new([text("content")]))
            .await?;
        if world
            .is_instance(&content, &world.name("builtins:str")?)
            .await?
        {
            return call(
                world,
                "builtins:bool",
                Args::new([world.call(&content, "strip", Args::default()).await?]),
            )
            .await;
        }
        if world
            .is_instance(&content, &world.name("builtins:list")?)
            .await?
        {
            return Ok(Val::Bool({
                let mut found_1 = false;
                let mut each_3 = Each::of(world, &content).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let part = thing_4;
                    if world
                        .is_instance(
                            &part,
                            &world
                                .look_up("session_rules.safe_continuation:Mapping")
                                .await?,
                        )
                        .await?
                        && (equal(
                            world,
                            &world.call(&part, "get", Args::new([text("type")])).await?,
                            &text("text"),
                        )
                        .await?)
                        && world
                            .is_true(
                                &call(
                                    world,
                                    "builtins:bool",
                                    Args::new([world
                                        .call(
                                            &call(
                                                world,
                                                "builtins:str",
                                                Args::new([{
                                                    let first_5 = world
                                                        .call(
                                                            &part,
                                                            "get",
                                                            Args::new([text("text")]),
                                                        )
                                                        .await?;
                                                    if world.is_true(&first_5).await? {
                                                        first_5
                                                    } else {
                                                        text("")
                                                    }
                                                }]),
                                            )
                                            .await?,
                                            "strip",
                                            Args::default(),
                                        )
                                        .await?]),
                                )
                                .await?,
                            )
                            .await?
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            }));
        }
        Ok(Val::Bool(false))
    })
}

/// `session_rules.safe_continuation:_carries_stop_mark`
fn carries_stop_mark(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let metadata = world
            .call(&msg, "get", Args::new([text("display_metadata")]))
            .await?;
        Ok({
            let first_2 = Val::Bool(
                equal(
                    world,
                    &world
                        .call(&msg, "get", Args::new([text("finish_reason")]))
                        .await?,
                    &text("interrupted"),
                )
                .await?,
            );
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = Val::Bool(
                        world
                            .is_instance(
                                &metadata,
                                &world
                                    .look_up("session_rules.safe_continuation:Mapping")
                                    .await?,
                            )
                            .await?,
                    );
                    if world.is_true(&first_1).await? {
                        Val::Bool(matches!(
                            world
                                .call(&metadata, "get", Args::new([text("interrupted")]))
                                .await?,
                            Val::Bool(true)
                        ))
                    } else {
                        first_1
                    }
                }
            }
        })
    })
}

/// `session_rules.safe_continuation:_fence_reason`
fn fence_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fences = locals.take("fences");
        let mut each_1 = Each::of(world, &fences).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let value = part_3;
            let reason = part_4;
            if matches!(value.clone(), Val::Bool(true)) {
                return Ok(reason.clone());
            }
        }
        if {
            let mut found_5 = false;
            let mut each_7 = Each::of(world, &fences).await?;
            'search_6: while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                let value_2 = part_9;
                let _unused = part_10;
                if !matches!(value_2.clone(), Val::Bool(false)) {
                    found_5 = true;
                    break 'search_6;
                }
            }
            found_5
        } {
            return world
                .get(
                    &world
                        .look_up("session_rules.safe_continuation:ContinuationReason")
                        .await?,
                    "FENCE_UNREADABLE",
                )
                .await;
        }
        Ok(Val::None)
    })
}

/// `session_rules.safe_continuation:_answer_step_reason`
fn answer_step_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        if (world
            .call(&msg, "get", Args::new([text("display_kind")]))
            .await?
            .is_none())
            && world
                .is_true(
                    &call(
                        world,
                        "session_rules.safe_continuation:_has_nonempty_text",
                        Args::new([msg.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return world
                .get(
                    &world
                        .look_up("session_rules.safe_continuation:ContinuationReason")
                        .await?,
                    "ALREADY_ANSWERED",
                )
                .await;
        }
        world
            .get(
                &world
                    .look_up("session_rules.safe_continuation:ContinuationReason")
                    .await?,
                "FOLLOWUP_ALREADY_STARTED",
            )
            .await
    })
}

/// `session_rules.safe_continuation:_scan_turn`
fn scan_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let mut awaiting = Val::None;
        let completed = list(vec![]);
        let mut tool_calls = Val::None;
        let mut each_1 = Each::of(
            world,
            &item(
                world,
                &rows,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let msg = thing_2;
            if !(world
                .is_instance(
                    &msg,
                    &world
                        .look_up("session_rules.safe_continuation:Mapping")
                        .await?,
                )
                .await?)
            {
                return Ok(Val::tuple([
                    world
                        .get(
                            &world
                                .look_up("session_rules.safe_continuation:ContinuationReason")
                                .await?,
                            "MALFORMED_ROW",
                        )
                        .await?,
                    call(world, "builtins:tuple", Args::new([completed.clone()])).await?,
                ]));
            }
            let role = world.call(&msg, "get", Args::new([text("role")])).await?;
            if equal(world, &role, &text("user")).await? {
                if contains(
                    world,
                    &world
                        .look_up("session_rules.safe_continuation:MACHINERY_DISPLAY_KINDS")
                        .await?,
                    &world
                        .call(&msg, "get", Args::new([text("display_kind")]))
                        .await?,
                )
                .await?
                {
                    continue;
                }
                return Ok(Val::tuple([
                    world
                        .get(
                            &world
                                .look_up("session_rules.safe_continuation:ContinuationReason")
                                .await?,
                            "UNEXPECTED_USER_ROW",
                        )
                        .await?,
                    call(world, "builtins:tuple", Args::new([completed.clone()])).await?,
                ]));
            }
            if equal(world, &role, &text("assistant")).await? {
                if world
                    .is_true(
                        &call(
                            world,
                            "session_rules.safe_continuation:_carries_stop_mark",
                            Args::new([msg.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    return Ok(Val::tuple([
                        world
                            .get(
                                &world
                                    .look_up("session_rules.safe_continuation:ContinuationReason")
                                    .await?,
                                "USER_STOPPED",
                            )
                            .await?,
                        call(world, "builtins:tuple", Args::new([completed.clone()])).await?,
                    ]));
                }
                if !awaiting.is_none() {
                    return Ok(Val::tuple([
                        world
                            .get(
                                &world
                                    .look_up("session_rules.safe_continuation:ContinuationReason")
                                    .await?,
                                "UNANSWERED_TOOL_CALL",
                            )
                            .await?,
                        call(world, "builtins:tuple", Args::new([completed.clone()])).await?,
                    ]));
                }
                tool_calls = {
                    let first_3 = world
                        .call(&msg, "get", Args::new([text("tool_calls")]))
                        .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        Val::tuple([])
                    }
                };
                if !world.is_true(&tool_calls).await? {
                    return Ok(Val::tuple([
                        call(
                            world,
                            "session_rules.safe_continuation:_answer_step_reason",
                            Args::new([msg.clone()]),
                        )
                        .await?,
                        call(world, "builtins:tuple", Args::new([completed.clone()])).await?,
                    ]));
                }
                if !equal(
                    world,
                    &call(world, "builtins:len", Args::new([tool_calls.clone()])).await?,
                    &Val::Int(1),
                )
                .await?
                {
                    return Ok(Val::tuple([
                        world
                            .get(
                                &world
                                    .look_up("session_rules.safe_continuation:ContinuationReason")
                                    .await?,
                                "PARALLEL_TOOL_ROUND",
                            )
                            .await?,
                        call(world, "builtins:tuple", Args::new([completed.clone()])).await?,
                    ]));
                }
                awaiting = call(
                    world,
                    "session_rules.safe_continuation:coalesce_tool_call_id",
                    Args::new([item(world, &tool_calls, &Val::Int(0)).await?]),
                )
                .await?;
                if !world.is_true(&awaiting).await?
                    || (contains(world, &completed, &awaiting).await?)
                {
                    return Ok(Val::tuple([
                        world
                            .get(
                                &world
                                    .look_up("session_rules.safe_continuation:ContinuationReason")
                                    .await?,
                                "UNIDENTIFIED_TOOL_CALL",
                            )
                            .await?,
                        call(world, "builtins:tuple", Args::new([completed.clone()])).await?,
                    ]));
                }
                continue;
            }
            if !equal(world, &role, &text("tool")).await? {
                return Ok(Val::tuple([
                    world
                        .get(
                            &world
                                .look_up("session_rules.safe_continuation:ContinuationReason")
                                .await?,
                            "UNEXPECTED_MESSAGE_ROLE",
                        )
                        .await?,
                    call(world, "builtins:tuple", Args::new([completed.clone()])).await?,
                ]));
            }
            if awaiting.is_none()
                || (!equal(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_4 = world
                                        .call(&msg, "get", Args::new([text("tool_call_id")]))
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
                    &awaiting,
                )
                .await?)
            {
                return Ok(Val::tuple([
                    world
                        .get(
                            &world
                                .look_up("session_rules.safe_continuation:ContinuationReason")
                                .await?,
                            "UNMATCHED_TOOL_RESULT",
                        )
                        .await?,
                    call(world, "builtins:tuple", Args::new([completed.clone()])).await?,
                ]));
            }
            if world
                .is_true(
                    &call(
                        world,
                        "session_rules.safe_continuation:is_unfinished_tool_result",
                        Args::new([msg.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(Val::tuple([
                    world
                        .get(
                            &world
                                .look_up("session_rules.safe_continuation:ContinuationReason")
                                .await?,
                            "UNVERIFIED_TOOL_RESULT",
                        )
                        .await?,
                    call(world, "builtins:tuple", Args::new([completed.clone()])).await?,
                ]));
            }
            world
                .call(&completed, "append", Args::new([awaiting.clone()]))
                .await?;
            awaiting = Val::None;
        }
        if !awaiting.is_none() {
            return Ok(Val::tuple([
                world
                    .get(
                        &world
                            .look_up("session_rules.safe_continuation:ContinuationReason")
                            .await?,
                        "UNANSWERED_TOOL_CALL",
                    )
                    .await?,
                call(world, "builtins:tuple", Args::new([completed.clone()])).await?,
            ]));
        }
        if !world.is_true(&completed).await? {
            return Ok(Val::tuple([
                world
                    .get(
                        &world
                            .look_up("session_rules.safe_continuation:ContinuationReason")
                            .await?,
                        "NO_VERIFIED_TOOL_RESULT",
                    )
                    .await?,
                Val::tuple([]),
            ]));
        }
        Ok(Val::tuple([
            world
                .get(
                    &world
                        .look_up("session_rules.safe_continuation:ContinuationReason")
                        .await?,
                    "ELIGIBLE",
                )
                .await?,
            call(world, "builtins:tuple", Args::new([completed.clone()])).await?,
        ]))
    })
}

/// `session_rules.safe_continuation:evaluate_safe_continuation`
fn evaluate_safe_continuation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stored_rows = locals.take("stored_rows");
        let has_unverified_hold = locals.take("has_unverified_hold");
        let user_stopped = locals.take("user_stopped");
        let pending_wait = locals.take("pending_wait");
        let followup_started = locals.take("followup_started");
        let fence = call(
            world,
            "session_rules.safe_continuation:_fence_reason",
            Args::new([Val::tuple([
                Val::tuple([
                    has_unverified_hold.clone(),
                    world
                        .get(
                            &world
                                .look_up("session_rules.safe_continuation:ContinuationReason")
                                .await?,
                            "UNVERIFIED_WORKER_HOLD",
                        )
                        .await?,
                ]),
                Val::tuple([
                    user_stopped.clone(),
                    world
                        .get(
                            &world
                                .look_up("session_rules.safe_continuation:ContinuationReason")
                                .await?,
                            "USER_STOPPED",
                        )
                        .await?,
                ]),
                Val::tuple([
                    pending_wait.clone(),
                    world
                        .get(
                            &world
                                .look_up("session_rules.safe_continuation:ContinuationReason")
                                .await?,
                            "PENDING_WAIT",
                        )
                        .await?,
                ]),
                Val::tuple([
                    followup_started.clone(),
                    world
                        .get(
                            &world
                                .look_up("session_rules.safe_continuation:ContinuationReason")
                                .await?,
                            "FOLLOWUP_ALREADY_STARTED",
                        )
                        .await?,
                ]),
            ])]),
        )
        .await?;
        if !fence.is_none() {
            return call(
                world,
                "session_rules.safe_continuation:SafeContinuationVerdict",
                Args::new([Val::Bool(false), fence.clone()]),
            )
            .await;
        }
        let rows = call(world, "builtins:list", Args::new([stored_rows.clone()])).await?;
        if !world.is_true(&rows).await?
            || !(world
                .is_instance(
                    &item(world, &rows, &Val::Int(0)).await?,
                    &world
                        .look_up("session_rules.safe_continuation:Mapping")
                        .await?,
                )
                .await?)
            || (!equal(
                world,
                &world
                    .call(
                        &item(world, &rows, &Val::Int(0)).await?,
                        "get",
                        Args::new([text("role")]),
                    )
                    .await?,
                &text("user"),
            )
            .await?)
        {
            return call(
                world,
                "session_rules.safe_continuation:SafeContinuationVerdict",
                Args::new([
                    Val::Bool(false),
                    world
                        .get(
                            &world
                                .look_up("session_rules.safe_continuation:ContinuationReason")
                                .await?,
                            "MISSING_TURN_ANCHOR",
                        )
                        .await?,
                ]),
            )
            .await;
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "session_rules.safe_continuation:_scan_turn",
                Args::new([rows.clone()]),
            )
            .await?,
        )
        .await?;
        let reason = part_1;
        let completed = part_2;
        call(
            world,
            "session_rules.safe_continuation:SafeContinuationVerdict",
            Args::new([
                Val::Bool(is_same(
                    &reason,
                    &world
                        .get(
                            &world
                                .look_up("session_rules.safe_continuation:ContinuationReason")
                                .await?,
                            "ELIGIBLE",
                        )
                        .await?,
                )),
                reason.clone(),
                completed.clone(),
            ]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "session_rules.safe_continuation:_has_nonempty_text",
        has_nonempty_text
    ),
    code!(
        "session_rules.safe_continuation:_carries_stop_mark",
        carries_stop_mark
    ),
    code!(
        "session_rules.safe_continuation:_fence_reason",
        fence_reason
    ),
    code!(
        "session_rules.safe_continuation:_answer_step_reason",
        answer_step_reason
    ),
    code!("session_rules.safe_continuation:_scan_turn", scan_turn),
    code!(
        "session_rules.safe_continuation:evaluate_safe_continuation",
        evaluate_safe_continuation
    ),
];
