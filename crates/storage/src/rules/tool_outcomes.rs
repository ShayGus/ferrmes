//! `session_rules.tool_outcomes` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.tool_outcomes:is_interrupted_tool_result`
fn is_interrupted_tool_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        if !(world
            .is_instance(&content, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut output = content.clone();
        if world
            .is_true(
                &world
                    .call(
                        &world.call(&content, "lstrip", Args::default()).await?,
                        "startswith",
                        Args::new([text("{")]),
                    )
                    .await?,
            )
            .await?
        {
            let mut envelope = Val::None;
            let mut done_1 = block(async {
                envelope = call(world, "json:loads", Args::new([content.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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
            if !(world
                .is_instance(&envelope, &world.name("builtins:dict")?)
                .await?)
                || (contains(
                    world,
                    &Val::tuple([Val::Int(0), Val::None]),
                    &world
                        .call(&envelope, "get", Args::new([text("exit_code")]))
                        .await?,
                )
                .await?)
            {
                return Ok(Val::Bool(false));
            }
            output = world
                .call(&envelope, "get", Args::new([text("output")]))
                .await?;
            if !(world
                .is_instance(&output, &world.name("builtins:str")?)
                .await?)
            {
                return Ok(Val::Bool(false));
            }
        }
        let last_line = item(
            world,
            &world
                .call(
                    &world.call(&output, "rstrip", Args::default()).await?,
                    "rsplit",
                    Args::new([text("\n"), Val::Int(1)]),
                )
                .await?,
            &Val::Int(-1),
        )
        .await?;
        Ok(Val::Bool(
            !world
                .call(
                    &world
                        .look_up("session_rules.tool_outcomes:_INTERRUPT_MARKER_LINE")
                        .await?,
                    "match",
                    Args::new([last_line.clone()]),
                )
                .await?
                .is_none(),
        ))
    })
}

/// `session_rules.tool_outcomes:_leading_envelope`
fn leading_envelope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let stripped = world.call(&text_, "lstrip", Args::default()).await?;
        if !(world
            .is_true(
                &world
                    .call(&stripped, "startswith", Args::new([text("{")]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let mut envelope = Val::None;
        let mut done_1 = block(async {
            let [part_2, part_3] = unpack(
                world,
                &world
                    .call(
                        &world
                            .look_up("session_rules.tool_outcomes:_DECODER")
                            .await?,
                        "raw_decode",
                        Args::new([stripped.clone()]),
                    )
                    .await?,
            )
            .await?;
            envelope = part_2;
            let _unused = part_3;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:ValueError")?).await? {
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
                .is_instance(&envelope, &world.name("builtins:dict")?)
                .await?
            {
                envelope.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `session_rules.tool_outcomes:_is_marker_line`
fn is_marker_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let line = locals.take("line");
        Ok({
            let first_2 = world
                .call(
                    &line,
                    "startswith",
                    Args::new([world
                        .look_up("session_rules.tool_outcomes:_CANCELLED_LINE_PREFIX")
                        .await?]),
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = Val::Bool(
                        !world
                            .call(
                                &world
                                    .look_up("session_rules.tool_outcomes:_INTERRUPT_MARKER_LINE")
                                    .await?,
                                "match",
                                Args::new([line.clone()]),
                            )
                            .await?
                            .is_none(),
                    );
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::Bool(
                            !world
                                .call(
                                    &world
                                        .look_up("session_rules.tool_outcomes:_TIMEOUT_MARKER_LINE")
                                        .await?,
                                    "match",
                                    Args::new([line.clone()]),
                                )
                                .await?
                                .is_none(),
                        )
                    }
                }
            }
        })
    })
}

/// `session_rules.tool_outcomes:_is_unfinished_mcp_error`
fn is_unfinished_mcp_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        Ok({
            let first_3 = Val::Bool(
                world
                    .is_instance(&error, &world.name("builtins:str")?)
                    .await?,
            );
            if world.is_true(&first_3).await? {
                {
                    let first_2 = Val::Bool(
                        equal(
                            world,
                            &error,
                            &world
                                .look_up("session_rules.tool_outcomes:_MCP_INTERRUPTED_ERROR")
                                .await?,
                        )
                        .await?,
                    );
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        {
                            let first_1 = world
                                .call(
                                    &error,
                                    "startswith",
                                    Args::new([world
                                        .look_up(
                                            "session_rules.tool_outcomes:_MCP_TIMEOUT_ERROR_PREFIX",
                                        )
                                        .await?]),
                                )
                                .await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                Val::Bool(!world.call(&world.look_up("session_rules.tool_outcomes:_MCP_TEARDOWN_ERROR").await?, "match", Args::new([error.clone()])).await?.is_none())
                            }
                        }
                    }
                }
            } else {
                first_3
            }
        })
    })
}

/// `session_rules.tool_outcomes:_is_unfinished_envelope`
fn is_unfinished_envelope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let envelope = locals.take("envelope");
        if matches!(
            world
                .call(&envelope, "get", Args::new([text("outcome_uncertain")]))
                .await?,
            Val::Bool(true)
        ) || world
            .is_true(
                &call(
                    world,
                    "session_rules.tool_outcomes:_is_unfinished_mcp_error",
                    Args::new([world
                        .call(&envelope, "get", Args::new([text("error")]))
                        .await?]),
                )
                .await?,
            )
            .await?
            || (contains(
                world,
                &world
                    .look_up("session_rules.tool_outcomes:_UNKNOWN_OUTCOME_CODES")
                    .await?,
                &world
                    .call(&envelope, "get", Args::new([text("code")]))
                    .await?,
            )
            .await?)
            || (contains(
                world,
                &world
                    .look_up("session_rules.tool_outcomes:_UNANSWERED_CLARIFY_OUTCOMES")
                    .await?,
                &world
                    .call(&envelope, "get", Args::new([text("outcome")]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&envelope, "get", Args::new([text("status")]))
                    .await?,
                world
                    .call(&envelope, "get", Args::new([text("exit_code")]))
                    .await?,
                world
                    .call(&envelope, "get", Args::new([text("output")]))
                    .await?,
            ]),
        )
        .await?;
        let status = part_1;
        let exit_code = part_2;
        let output = part_3;
        if (world
            .is_instance(&status, &world.name("builtins:str")?)
            .await?
            && (contains(
                world,
                &world
                    .look_up("session_rules.tool_outcomes:_UNFINISHED_STATUSES")
                    .await?,
                &status,
            )
            .await?))
            || (equal(
                world,
                &exit_code,
                &world
                    .look_up("session_rules.tool_outcomes:_TIMEOUT_EXIT_CODE")
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        if (contains(world, &Val::tuple([Val::Int(0), Val::None]), &exit_code).await?)
            || !(world
                .is_instance(&output, &world.name("builtins:str")?)
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "session_rules.tool_outcomes:_is_marker_line",
            Args::new([world
                .call(
                    &item(
                        world,
                        &world
                            .call(
                                &world.call(&output, "rstrip", Args::default()).await?,
                                "rsplit",
                                Args::new([text("\n"), Val::Int(1)]),
                            )
                            .await?,
                        &Val::Int(-1),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?]),
        )
        .await
    })
}

/// `session_rules.tool_outcomes:_is_head_only_cut`
fn is_head_only_cut(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let body = locals.take("body");
        let preview_chars = locals.take("preview_chars");
        Ok(Val::Bool(
            !equal(
                world,
                &world
                    .call(
                        &body,
                        "rfind",
                        Args::new([world
                            .look_up("session_rules.tool_outcomes:_PERSISTED_OUTPUT_CLOSING_TAG")
                            .await?]),
                    )
                    .await?,
                &preview_chars,
            )
            .await?,
        ))
    })
}

/// `session_rules.tool_outcomes:_is_unfinished_spill`
fn is_unfinished_spill(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let tag = world
            .call(
                &text_,
                "find",
                Args::new([world
                    .look_up("session_rules.tool_outcomes:_PERSISTED_OUTPUT_TAG")
                    .await?]),
            )
            .await?;
        let preview = if ordered(world, &tag, &Val::Int(0), std::cmp::Ordering::is_ge).await? {
            world
                .call(
                    &world
                        .look_up("session_rules.tool_outcomes:_SPILL_PREVIEW_LINE")
                        .await?,
                    "search",
                    Args::new([text_.clone(), tag.clone()]),
                )
                .await?
        } else {
            Val::None
        };
        if preview.is_none() {
            return Ok(Val::Bool(false));
        }
        let body = item(
            world,
            &text_,
            &slice(
                world,
                world.call(&preview, "end", Args::default()).await?,
                Val::None,
                Val::None,
            )
            .await?,
        )
        .await?;
        let mut envelope = Val::None;
        if world
            .is_true(
                &world
                    .call(
                        &body,
                        "startswith",
                        Args::new([world
                            .look_up("session_rules.tool_outcomes:_SPILL_METADATA_TAG")
                            .await?]),
                    )
                    .await?,
            )
            .await?
        {
            envelope = call(
                world,
                "session_rules.tool_outcomes:_leading_envelope",
                Args::new([item(
                    world,
                    &body,
                    &slice(
                        world,
                        call(
                            world,
                            "builtins:len",
                            Args::new([world
                                .look_up("session_rules.tool_outcomes:_SPILL_METADATA_TAG")
                                .await?]),
                        )
                        .await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?]),
            )
            .await?;
            if envelope.is_none()
                || world
                    .is_true(
                        &call(
                            world,
                            "session_rules.tool_outcomes:_is_unfinished_envelope",
                            Args::new([envelope.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                return Ok(Val::Bool(true));
            }
            return Ok({
                let first_2 = Val::Bool(contains(world, &envelope, &text("text_field")).await?);
                if world.is_true(&first_2).await? {
                    {
                        let first_1 = Val::Bool(
                            !contains(
                                world,
                                &Val::tuple([Val::Int(0), Val::None]),
                                &world
                                    .call(&envelope, "get", Args::new([text("exit_code")]))
                                    .await?,
                            )
                            .await?,
                        );
                        if world.is_true(&first_1).await? {
                            call(
                                world,
                                "session_rules.tool_outcomes:_is_head_only_cut",
                                Args::new([
                                    body.clone(),
                                    call(
                                        world,
                                        "builtins:int",
                                        Args::new([world
                                            .call(&preview, "group", Args::new([Val::Int(1)]))
                                            .await?]),
                                    )
                                    .await?,
                                ]),
                            )
                            .await?
                        } else {
                            first_1
                        }
                    }
                } else {
                    first_2
                }
            });
        }
        if !(world
            .is_true(
                &world
                    .call(&body, "startswith", Args::new([text("{")]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        envelope = call(
            world,
            "session_rules.tool_outcomes:_leading_envelope",
            Args::new([body.clone()]),
        )
        .await?;
        Ok({
            let first_3 = Val::Bool(envelope.is_none());
            if world.is_true(&first_3).await? {
                first_3
            } else {
                call(
                    world,
                    "session_rules.tool_outcomes:_is_unfinished_envelope",
                    Args::new([envelope.clone()]),
                )
                .await?
            }
        })
    })
}

/// `session_rules.tool_outcomes:_is_unfinished_text`
fn is_unfinished_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let mut envelope = call(
            world,
            "session_rules.tool_outcomes:_leading_envelope",
            Args::new([text_.clone()]),
        )
        .await?;
        if (!envelope.is_none()
            && world
                .is_true(
                    &call(
                        world,
                        "session_rules.tool_outcomes:_is_unfinished_envelope",
                        Args::new([envelope.clone()]),
                    )
                    .await?,
                )
                .await?)
            || world
                .is_true(
                    &call(
                        world,
                        "session_rules.tool_outcomes:_is_unfinished_spill",
                        Args::new([text_.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        let mut offset = Val::Int(0);
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &text_,
                    "splitlines",
                    Args::default().with("keepends", Val::Bool(true)),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let raw_line = thing_2;
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    offset.clone(),
                    op(
                        world,
                        Op::Add,
                        &offset,
                        &call(world, "builtins:len", Args::new([raw_line.clone()])).await?,
                    )
                    .await?,
                ]),
            )
            .await?;
            let start = part_3;
            offset = part_4;
            let line = world.call(&raw_line, "strip", Args::default()).await?;
            if world
                .is_true(
                    &call(
                        world,
                        "session_rules.tool_outcomes:_is_marker_line",
                        Args::new([line.clone()]),
                    )
                    .await?,
                )
                .await?
                || world
                    .is_true(
                        &world
                            .call(
                                &line,
                                "endswith",
                                Args::new([world
                                    .look_up(
                                        "session_rules.tool_outcomes:_UNSAVED_TRUNCATION_SUFFIX",
                                    )
                                    .await?]),
                            )
                            .await?,
                    )
                    .await?
            {
                return Ok(Val::Bool(true));
            }
            envelope = call(
                world,
                "session_rules.tool_outcomes:_leading_envelope",
                Args::new([if equal(world, &line, &text("{")).await? {
                    item(
                        world,
                        &text_,
                        &slice(world, start.clone(), Val::None, Val::None).await?,
                    )
                    .await?
                } else {
                    line.clone()
                }]),
            )
            .await?;
            if !envelope.is_none()
                && world
                    .is_true(
                        &call(
                            world,
                            "session_rules.tool_outcomes:_is_unfinished_envelope",
                            Args::new([envelope.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `session_rules.tool_outcomes:is_unfinished_tool_result`
fn is_unfinished_tool_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        if equal(
            world,
            &world
                .call(&message, "get", Args::new([text("effect_disposition")]))
                .await?,
            &text("unknown"),
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        let content = world
            .call(&message, "get", Args::new([text("content")]))
            .await?;
        let mut texts = Val::None;
        if world
            .is_instance(&content, &world.name("builtins:str")?)
            .await?
        {
            texts = list(vec![content.clone()]);
        } else if world
            .is_instance(&content, &world.name("builtins:list")?)
            .await?
        {
            texts = list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &content).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let part = thing_3;
                    if !(world
                        .is_instance(
                            &part,
                            &world.look_up("session_rules.tool_outcomes:Mapping").await?,
                        )
                        .await?
                        && (equal(
                            world,
                            &world.call(&part, "get", Args::new([text("type")])).await?,
                            &text("text"),
                        )
                        .await?))
                    {
                        continue;
                    }
                    all_1.push(world.call(&part, "get", Args::new([text("text")])).await?);
                }
                all_1
            });
        } else {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool({
            let mut found_4 = false;
            let mut each_6 = Each::of(world, &texts).await?;
            'search_5: while let Some(thing_7) = each_6.next(world).await? {
                let text_ = thing_7;
                if !(world
                    .is_instance(&text_, &world.name("builtins:str")?)
                    .await?)
                {
                    continue;
                }
                if world
                    .is_true(
                        &call(
                            world,
                            "session_rules.tool_outcomes:_is_unfinished_text",
                            Args::new([text_.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    found_4 = true;
                    break 'search_5;
                }
            }
            found_4
        }))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "session_rules.tool_outcomes:is_interrupted_tool_result",
        is_interrupted_tool_result
    ),
    code!(
        "session_rules.tool_outcomes:_leading_envelope",
        leading_envelope
    ),
    code!(
        "session_rules.tool_outcomes:_is_marker_line",
        is_marker_line
    ),
    code!(
        "session_rules.tool_outcomes:_is_unfinished_mcp_error",
        is_unfinished_mcp_error
    ),
    code!(
        "session_rules.tool_outcomes:_is_unfinished_envelope",
        is_unfinished_envelope
    ),
    code!(
        "session_rules.tool_outcomes:_is_head_only_cut",
        is_head_only_cut
    ),
    code!(
        "session_rules.tool_outcomes:_is_unfinished_spill",
        is_unfinished_spill
    ),
    code!(
        "session_rules.tool_outcomes:_is_unfinished_text",
        is_unfinished_text
    ),
    code!(
        "session_rules.tool_outcomes:is_unfinished_tool_result",
        is_unfinished_tool_result
    ),
];
