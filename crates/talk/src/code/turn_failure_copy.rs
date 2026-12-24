//! `agent.turn_failure_copy` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.turn_failure_copy:launch_credentials_copy`
fn launch_credentials_copy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        let t = world.look_up("agent.i18n:t").await?;
        let mut data = call(
            world,
            "builtins:getattr",
            Args::new([error.clone(), text("data"), Val::None]),
        )
        .await?;
        data = if world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?
        {
            data.clone()
        } else {
            NewDict::default().done()
        };
        let field = {
            let first_1 = call(
                world,
                "builtins:getattr",
                Args::new([error.clone(), text("field"), Val::None]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world.call(&data, "get", Args::new([text("field")])).await?
            }
        };
        let detail = {
            let first_2 = call(
                world,
                "builtins:getattr",
                Args::new([error.clone(), text("detail"), Val::None]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                world
                    .call(&data, "get", Args::new([text("detail")]))
                    .await?
            }
        };
        let named = if world.is_true(&field).await? {
            {
                let mut shown_3 = String::new();
                shown_3.push_str(" (");
                shown_3 += &shown(world, &field, ' ', "").await?;
                shown_3.push_str(": ");
                shown_3 += &shown(
                    world,
                    &{
                        let first_4 = detail.clone();
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            text("unavailable")
                        }
                    },
                    ' ',
                    "",
                )
                .await?;
                shown_3.push_str(")");
                Val::from(shown_3)
            }
        } else {
            text("")
        };
        let text_ = world
            .call(
                &t,
                "__call__",
                Args::new([text("gateway.errors.launch_credentials_unavailable")])
                    .with("detail", named.clone()),
            )
            .await?;
        Ok(if world.is_true(&field).await? {
            {
                let mut shown_5 = String::new();
                shown_5 += &shown(world, &text_, ' ', "").await?;
                shown_5.push_str("\n\nDetails: launch_credentials_unavailable");
                shown_5 += &shown(world, &named, ' ', "").await?;
                Val::from(shown_5)
            }
        } else {
            text_.clone()
        })
    })
}

/// `agent.turn_failure_copy:stamp_failure`
fn stamp_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let result = locals.take("result");
        let reason = locals.take("reason");
        let retryable = locals.take("retryable");
        put_item(world, &result, &text("failure_reason"), reason.clone()).await?;
        put_item(
            world,
            &result,
            &text("failure_retryable"),
            call(world, "builtins:bool", Args::new([retryable.clone()])).await?,
        )
        .await?;
        Ok(result.clone())
    })
}

/// `agent.turn_failure_copy:untyped_failed_turn_display_kind`
fn untyped_failed_turn_display_kind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let role = locals.take("role");
        let content = locals.take("content");
        if (equal(world, &role, &text("assistant")).await?)
            && world
                .is_instance(&content, &world.name("builtins:str")?)
                .await?
            && (contains(
                world,
                &Val::tuple([
                    world
                        .look_up("agent.turn_failure_copy:FAILED_TURN_NOTICE")
                        .await?,
                    world
                        .look_up("agent.turn_failure_copy:PARTIAL_FAILED_TURN_NOTICE")
                        .await?,
                    world
                        .look_up("agent.turn_failure_copy:AUTOMATION_INTERRUPTED_NOTICE")
                        .await?,
                    world
                        .look_up("agent.turn_failure_copy:LOST_CHAT_TURN_NOTICE")
                        .await?,
                ]),
                &world.call(&content, "strip", Args::default()).await?,
            )
            .await?)
        {
            return world
                .look_up("agent.turn_failure_copy:FAILED_TURN_DISPLAY_KIND")
                .await;
        }
        Ok(Val::None)
    })
}

/// `agent.turn_failure_copy:failed_turn_notice`
fn failed_turn_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let turn_messages = locals.take("turn_messages");
        let mut each_1 = Each::of(world, &{
            let first_3 = turn_messages.clone();
            if world.is_true(&first_3).await? {
                first_3
            } else {
                Val::tuple([])
            }
        })
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            if world
                .is_instance(&row, &world.name("builtins:dict")?)
                .await?
                && ((equal(
                    world,
                    &world.call(&row, "get", Args::new([text("role")])).await?,
                    &text("tool"),
                )
                .await?)
                    || ((equal(
                        world,
                        &world.call(&row, "get", Args::new([text("role")])).await?,
                        &text("assistant"),
                    )
                    .await?)
                        && world
                            .is_true(
                                &world
                                    .call(&row, "get", Args::new([text("tool_calls")]))
                                    .await?,
                            )
                            .await?))
            {
                return world
                    .look_up("agent.turn_failure_copy:PARTIAL_FAILED_TURN_NOTICE")
                    .await;
            }
        }
        world
            .look_up("agent.turn_failure_copy:FAILED_TURN_NOTICE")
            .await
    })
}

/// `agent.turn_failure_copy:provider_label_for`
fn provider_label_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let provider_label = world.look_up("hermes_cli.models:provider_label").await?;
        world
            .call(
                &provider_label,
                "__call__",
                Args::new([call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = provider.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?]),
            )
            .await
    })
}

/// `agent.turn_failure_copy:invalid_response_failure_reason`
fn invalid_response_failure_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let response = locals.take("response");
        let err = if !response.is_none() {
            call(
                world,
                "builtins:getattr",
                Args::new([response.clone(), text("error"), Val::None]),
            )
            .await?
        } else {
            Val::None
        };
        let mut code_ = if !err.is_none() {
            call(
                world,
                "builtins:getattr",
                Args::new([err.clone(), text("code"), Val::None]),
            )
            .await?
        } else {
            Val::None
        };
        if code_.is_none()
            && world
                .is_instance(&err, &world.name("builtins:dict")?)
                .await?
        {
            code_ = world.call(&err, "get", Args::new([text("code")])).await?;
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(if !code_.is_none() {
                world
                    .call(
                        &world
                            .look_up("agent.turn_failure_copy:_INVALID_RESPONSE_CODES")
                            .await?,
                        "get",
                        Args::new([
                            call(world, "builtins:int", Args::new([code_.clone()])).await?,
                            text("invalid_response"),
                        ]),
                    )
                    .await?
            } else {
                text("invalid_response")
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
                    return Ok(Flow::Return(text("invalid_response")));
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

/// `agent.turn_failure_copy:exit_reason_failure`
fn exit_reason_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let turn_exit_reason = locals.take("turn_exit_reason");
        let reason = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = turn_exit_reason.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let mut each_2 = Each::of(
            world,
            &world
                .look_up("agent.turn_failure_copy:_EXIT_REASON_FAILURES")
                .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5, part_6, part_7] = unpack(world, &thing_3).await?;
            let prefix = part_4;
            let code_ = part_5;
            let retryable = part_6;
            let fails_turn = part_7;
            if world
                .is_true(
                    &world
                        .call(&reason, "startswith", Args::new([prefix.clone()]))
                        .await?,
                )
                .await?
            {
                return call(
                    world,
                    "agent.turn_failure_copy:ExitFailure",
                    Args::new([code_.clone(), retryable.clone(), fails_turn.clone()]),
                )
                .await;
            }
        }
        Ok(Val::None)
    })
}

/// `agent.turn_failure_copy:is_max_iteration_handoff`
fn is_max_iteration_handoff(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let result = locals.take("result");
        if !(world
            .is_instance(&result, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if matches!(
            world
                .call(&result, "get", Args::new([text("failed")]))
                .await?,
            Val::Bool(true)
        ) || matches!(
            world
                .call(&result, "get", Args::new([text("interrupted")]))
                .await?,
            Val::Bool(true)
        ) {
            return Ok(Val::Bool(false));
        }
        if !matches!(
            world
                .call(&result, "get", Args::new([text("completed")]))
                .await?,
            Val::Bool(false)
        ) {
            return Ok(Val::Bool(false));
        }
        let reason = world
            .call(&result, "get", Args::new([text("turn_exit_reason")]))
            .await?;
        if !(world
            .is_instance(&reason, &world.name("builtins:str")?)
            .await?
            && world
                .is_true(
                    &world
                        .call(
                            &reason,
                            "startswith",
                            Args::new([text("max_iterations_reached(")]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_1 = world
                                .call(&result, "get", Args::new([text("final_response")]))
                                .await?;
                            if world.is_true(&first_1).await? {
                                first_1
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
        .await
    })
}

/// `agent.turn_failure_copy:is_free_model`
fn is_free_model(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model = locals.take("model");
        world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = model.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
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
                "endswith",
                Args::new([text(":free")]),
            )
            .await
    })
}

/// `agent.turn_failure_copy:failure_cause_gloss`
fn failure_cause_gloss(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let reason = locals.take("reason");
        let subject = locals.take("subject");
        let possessive = locals.take("possessive");
        let template = world
            .call(
                &world
                    .look_up("agent.turn_failure_copy:FAILURE_CAUSE_GLOSS")
                    .await?,
                "get",
                Args::new([call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = reason.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?]),
            )
            .await?;
        Ok(if world.is_true(&template).await? {
            world
                .call(
                    &template,
                    "format",
                    Args::default()
                        .with("subject", subject.clone())
                        .with("possessive", possessive.clone()),
                )
                .await?
        } else {
            Val::None
        })
    })
}

/// `agent.turn_failure_copy:site_copy`
fn site_copy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let code_ = locals.take("code");
        let fields = locals.take("fields");
        world
            .call(
                &fields,
                "setdefault",
                Args::new([
                    text("home"),
                    call(
                        world,
                        "agent.turn_failure_copy:display_hermes_home",
                        Args::default(),
                    )
                    .await?,
                ]),
            )
            .await?;
        world
            .call(
                &item(
                    world,
                    &world.look_up("agent.turn_failure_copy:_SITE_COPY").await?,
                    &code_,
                )
                .await?,
                "format_map",
                Args::new([call(
                    world,
                    "agent.turn_failure_copy:_Defaults",
                    Args::new([fields.clone()]),
                )
                .await?]),
            )
            .await
    })
}

/// `agent.turn_failure_copy:exhausted_copy`
fn exhausted_copy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let reason = locals.take("reason");
        let label = locals.take("label");
        let attempts = locals.take("attempts");
        let summary = locals.take("summary");
        let reset_seconds = locals.take("reset_seconds");
        let error = locals.take("error");
        if world
            .is_instance(
                &error,
                &world
                    .look_up("agent.turn_failure_copy:StreamLifetimeExceeded")
                    .await?,
            )
            .await?
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1
                    .push_str("The response was still streaming when agent.stream_max_lifetime (");
                shown_1 += &shown(world, &world.get(&error, "cap").await?, ' ', "g").await?;
                shown_1.push_str("s) cut it, on all ");
                shown_1 += &shown(world, &attempts, ' ', "").await?;
                shown_1.push_str(" attempts. Raise agent.stream_max_lifetime, or set it to 0 to turn the cap off, if this model legitimately streams this long.");
                Val::from(shown_1)
            });
        }
        let first_attempt = Val::Bool(
            (equal(world, &attempts, &Val::Int(1)).await?)
                && (contains(
                    world,
                    &world
                        .look_up("agent.turn_failure_copy:_EXHAUSTED_FIRST_ATTEMPT_LEADS")
                        .await?,
                    &reason,
                )
                .await?),
        );
        let lead = world
            .call(
                &world
                    .call(
                        &if world.is_true(&first_attempt).await? {
                            world
                                .look_up("agent.turn_failure_copy:_EXHAUSTED_FIRST_ATTEMPT_LEADS")
                                .await?
                        } else {
                            world
                                .look_up("agent.turn_failure_copy:_EXHAUSTED_LEADS")
                                .await?
                        },
                        "get",
                        Args::new([
                            reason.clone(),
                            world
                                .look_up("agent.turn_failure_copy:_EXHAUSTED_DEFAULT_LEAD")
                                .await?,
                        ]),
                    )
                    .await?,
                "format",
                Args::default()
                    .with("label", label.clone())
                    .with("attempts", attempts.clone()),
            )
            .await?;
        let mut situation = Val::None;
        if !reset_seconds.is_none()
            && ((ordered(
                world,
                &reset_seconds,
                &Val::Int(120),
                std::cmp::Ordering::is_ge,
            )
            .await?)
                || (world.is_true(&first_attempt).await?
                    && (ordered(
                        world,
                        &reset_seconds,
                        &Val::Int(0),
                        std::cmp::Ordering::is_gt,
                    )
                    .await?)))
        {
            let format_reset_window = world
                .look_up("agent.retry_utils:format_reset_window")
                .await?;
            situation = {
                let mut shown_2 = String::new();
                shown_2.push_str("its usage limit resets in ");
                shown_2 += &shown(
                    world,
                    &world
                        .call(
                            &format_reset_window,
                            "__call__",
                            Args::new([reset_seconds.clone()]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str(". Send /retry after that, or switch models with /model.");
                Val::from(shown_2)
            };
        } else {
            situation = {
                let mut shown_3 = String::new();
                shown_3.push_str("it looks temporarily unavailable. ");
                shown_3 += &shown(
                    world,
                    &world
                        .look_up("agent.turn_failure_copy:_NEXT_STEPS_RETRY")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_3)
            };
        }
        Ok({
            let mut shown_4 = String::new();
            shown_4 += &shown(world, &lead, ' ', "").await?;
            shown_4.push_str(" — ");
            shown_4 += &shown(world, &situation, ' ', "").await?;
            shown_4.push_str(" To avoid this in future, add a backup provider with `hermes fallback add`.\n\nProvider said: ");
            shown_4 += &shown(world, &summary, ' ', "").await?;
            Val::from(shown_4)
        })
    })
}

/// `agent.turn_failure_copy:limit_reset_copy`
fn limit_reset_copy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let resets_at = locals.take("resets_at");
        let mut now = locals.take("now");
        now = if now.is_none() {
            call(world, "time:time", Args::default()).await?
        } else {
            now.clone()
        };
        let remaining = call(
            world,
            "builtins:int",
            Args::new([op(world, Op::Sub, &resets_at, &now).await?]),
        )
        .await?;
        if ordered(world, &remaining, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Ok(text(""));
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "builtins:divmod",
                Args::new([
                    op(
                        world,
                        Op::Floor,
                        &op(world, Op::Add, &remaining, &Val::Int(59)).await?,
                        &Val::Int(60),
                    )
                    .await?,
                    Val::Int(60),
                ]),
            )
            .await?,
        )
        .await?;
        let hours = part_1;
        let minutes = part_2;
        let wait = if world.is_true(&hours).await? {
            {
                let mut shown_3 = String::new();
                shown_3 += &shown(world, &hours, ' ', "").await?;
                shown_3.push_str("h ");
                shown_3 += &shown(world, &minutes, ' ', "02d").await?;
                shown_3.push_str("m");
                Val::from(shown_3)
            }
        } else {
            {
                let mut shown_4 = String::new();
                shown_4 += &shown(world, &minutes, ' ', "").await?;
                shown_4.push_str("m");
                Val::from(shown_4)
            }
        };
        Ok({
            let mut shown_5 = String::new();
            shown_5.push_str("Limit resets at ");
            shown_5 += &shown(
                world,
                &call(
                    world,
                    "time:strftime",
                    Args::new([
                        text("%H:%M"),
                        call(world, "time:localtime", Args::new([resets_at.clone()])).await?,
                    ]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_5.push_str(" (in ");
            shown_5 += &shown(world, &wait, ' ', "").await?;
            shown_5.push_str(").");
            Val::from(shown_5)
        })
    })
}

/// `agent.turn_failure_copy:oauth_relogin_command`
fn oauth_relogin_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let profile_cli_selector = world
            .look_up("hermes_constants:profile_cli_selector")
            .await?;
        let slug = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = provider.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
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
                "lower",
                Args::default(),
            )
            .await?;
        if equal(world, &slug, &text("nous")).await? {
            return Ok({
                let mut shown_2 = String::new();
                shown_2.push_str("hermes ");
                shown_2 += &shown(
                    world,
                    &world
                        .call(&profile_cli_selector, "__call__", Args::default())
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str("portal");
                Val::from(shown_2)
            });
        }
        if equal(
            world,
            &slug,
            &world
                .look_up("agent.turn_failure_copy:QWEN_OAUTH_PROVIDER")
                .await?,
        )
        .await?
        {
            return Ok({
                let mut shown_3 = String::new();
                shown_3.push_str("hermes ");
                shown_3 += &shown(
                    world,
                    &world
                        .call(&profile_cli_selector, "__call__", Args::default())
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_3.push_str("model");
                Val::from(shown_3)
            });
        }
        Ok({
            let first_5 = call(
                world,
                "agent.turn_failure_copy:external_cli_relogin_command",
                Args::new([slug.clone()]),
            )
            .await?;
            if world.is_true(&first_5).await? {
                first_5
            } else {
                {
                    let mut shown_4 = String::new();
                    shown_4.push_str("hermes ");
                    shown_4 += &shown(
                        world,
                        &world
                            .call(&profile_cli_selector, "__call__", Args::default())
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_4.push_str("auth add ");
                    shown_4 += &shown(world, &slug, ' ', "").await?;
                    shown_4.push_str(" --type oauth");
                    Val::from(shown_4)
                }
            }
        })
    })
}

/// `agent.turn_failure_copy:discontinued_login_remedy`
fn discontinued_login_remedy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let command = locals.take("command");
        if !equal(
            world,
            &world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_1 = provider.clone();
                                    if world.is_true(&first_1).await? {
                                        first_1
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
                    "lower",
                    Args::default(),
                )
                .await?,
            &world
                .look_up("agent.turn_failure_copy:QWEN_OAUTH_PROVIDER")
                .await?,
        )
        .await?
        {
            return Ok(text(""));
        }
        let [part_6, part_7] = unpack_rest(
            world,
            &world
                .iterator(&list({
                    let mut all_2 = Vec::new();
                    let mut each_3 = Each::of(
                        world,
                        &world
                            .look_up("agent.turn_failure_copy:_QWEN_API_KEY_PROVIDERS")
                            .await?,
                    )
                    .await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let slug = thing_4;
                        all_2.push(
                            op(
                                world,
                                Op::Add,
                                &call(
                                    world,
                                    "agent.turn_failure_copy:provider_label_for",
                                    Args::new([slug.clone()]),
                                )
                                .await?,
                                &if world.is_true(&command).await? {
                                    {
                                        let mut shown_5 = String::new();
                                        shown_5.push_str(" (`");
                                        shown_5 += &shown(world, &slug, ' ', "").await?;
                                        shown_5.push_str("`)");
                                        Val::from(shown_5)
                                    }
                                } else {
                                    text("")
                                },
                            )
                            .await?,
                        );
                    }
                    all_2
                }))
                .await?,
            0,
        )
        .await?;
        let rest = part_6;
        let last = part_7;
        Ok({
            let mut shown_8 = String::new();
            shown_8.push_str("Qwen OAuth sign-in was discontinued, so Hermes can't sign you in again: switch to an API-key Qwen provider with `");
            shown_8 += &shown(
                world,
                &{
                    let first_9 = command.clone();
                    if world.is_true(&first_9).await? {
                        first_9
                    } else {
                        call(
                            world,
                            "agent.turn_failure_copy:oauth_relogin_command",
                            Args::new([provider.clone()]),
                        )
                        .await?
                    }
                },
                ' ',
                "",
            )
            .await?;
            shown_8.push_str("`: ");
            shown_8 += &shown(
                world,
                &world
                    .call(&text(", "), "join", Args::new([rest.clone()]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_8.push_str(" or ");
            shown_8 += &shown(world, &last, ' ', "").await?;
            shown_8.push_str(".");
            Val::from(shown_8)
        })
    })
}

/// `agent.turn_failure_copy:declared_login_command`
fn declared_login_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let login_args = call(
            world,
            "builtins:tuple",
            Args::new([{
                let first_1 = call(
                    world,
                    "builtins:getattr",
                    Args::new([profile.clone(), text("login_args"), Val::tuple([])]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::tuple([])
                }
            }]),
        )
        .await?;
        if profile.is_none() || !world.is_true(&login_args).await? {
            return Ok(text(""));
        }
        let external_process_command_and_path = world
            .look_up("hermes_cli.auth_external_process:external_process_command_and_path")
            .await?;
        let [part_2, part_3] = unpack(
            world,
            &world
                .call(
                    &external_process_command_and_path,
                    "__call__",
                    Args::new([profile.clone()]),
                )
                .await?,
        )
        .await?;
        let command = part_2;
        let resolved = part_3;
        let binary = {
            let first_4 = resolved.clone();
            if world.is_true(&first_4).await? {
                first_4
            } else {
                command.clone()
            }
        };
        let login_env = if world
            .is_true(
                &call(
                    world,
                    "builtins:callable",
                    Args::new([call(
                        world,
                        "builtins:getattr",
                        Args::new([profile.clone(), text("login_env"), Val::None]),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?
        {
            world.call(&profile, "login_env", Args::default()).await?
        } else {
            NewDict::default().done()
        };
        Ok(if world.is_true(&binary).await? {
            call(
                world,
                "agent.turn_failure_copy:render_login_command",
                Args::new([list({
                    let mut all_5 = Vec::new();
                    all_5.push(binary.clone());
                    all_5.extend(
                        world
                            .items(
                                &world
                                    .iterator(&list({
                                        let mut all_6 = Vec::new();
                                        let mut each_7 = Each::of(world, &login_args).await?;
                                        while let Some(thing_8) = each_7.next(world).await? {
                                            let part = thing_8;
                                            all_6.push(
                                                call(
                                                    world,
                                                    "builtins:str",
                                                    Args::new([part.clone()]),
                                                )
                                                .await?,
                                            );
                                        }
                                        all_6
                                    }))
                                    .await?,
                            )
                            .await?,
                    );
                    all_5
                })])
                .with("env", login_env.clone()),
            )
            .await?
        } else {
            text("")
        })
    })
}

/// `agent.turn_failure_copy:render_login_command`
fn render_login_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let env = locals.take("env");
        let sys = world.look_up("sys").await?;
        call(
            world,
            "agent.turn_failure_copy:login_command_line",
            Args::new([argv.clone(), env.clone()]).with(
                "windows",
                Val::Bool(equal(world, &world.get(&sys, "platform").await?, &text("win32")).await?),
            ),
        )
        .await
    })
}

/// `agent.turn_failure_copy:login_command_line`
fn login_command_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let env = locals.take("env");
        let windows = locals.take("windows");
        if !world.is_true(&windows).await? {
            let shlex = world.look_up("shlex").await?;
            let prefix = world
                .call(
                    &text(""),
                    "join",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(
                            world,
                            &world
                                .call(
                                    &{
                                        let first_4 = env.clone();
                                        if world.is_true(&first_4).await? {
                                            first_4
                                        } else {
                                            NewDict::default().done()
                                        }
                                    },
                                    "items",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let [part_5, part_6] = unpack(world, &thing_3).await?;
                            let name = part_5;
                            let value = part_6;
                            all_1.push({
                                let mut shown_7 = String::new();
                                shown_7 += &shown(world, &name, ' ', "").await?;
                                shown_7.push_str("=");
                                shown_7 += &shown(
                                    world,
                                    &world
                                        .call(
                                            &shlex,
                                            "quote",
                                            Args::new([call(
                                                world,
                                                "builtins:str",
                                                Args::new([value.clone()]),
                                            )
                                            .await?]),
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_7.push_str(" ");
                                Val::from(shown_7)
                            });
                        }
                        all_1
                    })]),
                )
                .await?;
            return op(
                world,
                Op::Add,
                &prefix,
                &world
                    .call(&shlex, "join", Args::new([argv.clone()]))
                    .await?,
            )
            .await;
        }
        if world.is_true(&env).await? {
            return call(
                world,
                "agent.turn_failure_copy:powershell_command_line",
                Args::new([argv.clone(), env.clone()]),
            )
            .await;
        }
        let subprocess = world.look_up("subprocess").await?;
        let line = world
            .call(&subprocess, "list2cmdline", Args::new([argv.clone()]))
            .await?;
        Ok(
            if world
                .is_true(
                    &world
                        .call(&line, "startswith", Args::new([text("\"")]))
                        .await?,
                )
                .await?
            {
                text("")
            } else {
                line.clone()
            },
        )
    })
}

/// `agent.turn_failure_copy:powershell_command_line`
fn powershell_command_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let env = locals.take("env");
        let literal = Shared::of(world.closure(
            "agent.turn_failure_copy:powershell_command_line.<locals>._literal",
            &[],
            powershell_command_line_literal,
            vec![Param {
                name: "value",
                kind: "",
                default: None,
            }],
            &[],
        ));
        let arg = world.closure(
            "agent.turn_failure_copy:powershell_command_line.<locals>._arg",
            &[],
            powershell_command_line_arg,
            vec![Param {
                name: "value",
                kind: "",
                default: None,
            }],
            &[("_literal", &literal)],
        );
        let assignments = world
            .call(
                &text(""),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &world
                            .call(
                                &{
                                    let first_4 = env.clone();
                                    if world.is_true(&first_4).await? {
                                        first_4
                                    } else {
                                        NewDict::default().done()
                                    }
                                },
                                "items",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let [part_5, part_6] = unpack(world, &thing_3).await?;
                        let name = part_5;
                        let value = part_6;
                        all_1.push({
                            let mut shown_7 = String::new();
                            shown_7.push_str("$env:");
                            shown_7 += &shown(world, &name, ' ', "").await?;
                            shown_7.push_str("=");
                            shown_7 += &shown(
                                world,
                                &world
                                    .call(&literal.get(), "__call__", Args::new([value.clone()]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_7.push_str("; ");
                            Val::from(shown_7)
                        });
                    }
                    all_1
                })]),
            )
            .await?;
        Ok({
            let mut shown_8 = String::new();
            shown_8 += &shown(world, &assignments, ' ', "").await?;
            shown_8.push_str("& ");
            shown_8 += &shown(
                world,
                &world
                    .call(
                        &text(" "),
                        "join",
                        Args::new([list({
                            let mut all_9 = Vec::new();
                            all_9.push(
                                world
                                    .call(
                                        &literal.get(),
                                        "__call__",
                                        Args::new([item(world, &argv, &Val::Int(0)).await?]),
                                    )
                                    .await?,
                            );
                            all_9.extend(
                                world
                                    .items(
                                        &call(
                                            world,
                                            "builtins:map",
                                            Args::new([
                                                arg.clone(),
                                                item(
                                                    world,
                                                    &argv,
                                                    &slice(
                                                        world,
                                                        Val::Int(1),
                                                        Val::None,
                                                        Val::None,
                                                    )
                                                    .await?,
                                                )
                                                .await?,
                                            ]),
                                        )
                                        .await?,
                                    )
                                    .await?,
                            );
                            all_9
                        })]),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_8)
        })
    })
}

/// `agent.turn_failure_copy:powershell_command_line.<locals>._literal`
fn powershell_command_line_literal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &text("'"),
                &world
                    .call(
                        &call(world, "builtins:str", Args::new([value.clone()])).await?,
                        "replace",
                        Args::new([text("'"), text("''")]),
                    )
                    .await?,
            )
            .await?,
            &text("'"),
        )
        .await
    })
}

/// `agent.turn_failure_copy:powershell_command_line.<locals>._arg`
fn powershell_command_line_arg(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let literal = locals.shared("_literal");
        let text_ = call(world, "builtins:str", Args::new([value.clone()])).await?;
        Ok(
            if world
                .is_true(
                    &call(
                        world,
                        "re:fullmatch",
                        Args::new([text("[\\w\\-./:\\\\=@]+"), text_.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                text_.clone()
            } else {
                world
                    .call(&literal.get(), "__call__", Args::new([text_.clone()]))
                    .await?
            },
        )
    })
}

/// `agent.turn_failure_copy:external_cli_relogin_command`
fn external_cli_relogin_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let plugin_auth_handler = world
            .look_up("hermes_cli.auth_plugin_providers:plugin_auth_handler")
            .await?;
        let plugin_profile = world
            .look_up("hermes_cli.auth_plugin_providers:plugin_profile")
            .await?;
        let profile_cli_selector = world
            .look_up("hermes_constants:profile_cli_selector")
            .await?;
        let profile = world
            .call(&plugin_profile, "__call__", Args::new([slug.clone()]))
            .await?;
        if !equal(
            world,
            &call(
                world,
                "builtins:getattr",
                Args::new([profile.clone(), text("auth_type"), text("")]),
            )
            .await?,
            &text("external_process"),
        )
        .await?
        {
            return Ok(text(""));
        }
        let declared = call(
            world,
            "agent.turn_failure_copy:declared_login_command",
            Args::new([profile.clone()]),
        )
        .await?;
        if world.is_true(&declared).await?
            || (!world
                .call(&plugin_auth_handler, "__call__", Args::new([slug.clone()]))
                .await?
                .is_none())
        {
            return Ok(declared.clone());
        }
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("hermes ");
            shown_1 += &shown(
                world,
                &world
                    .call(&profile_cli_selector, "__call__", Args::default())
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("model");
            Val::from(shown_1)
        })
    })
}

/// `agent.turn_failure_copy:auth_add_command`
fn auth_add_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let auth_type = locals.take("auth_type");
        let profile_cli_selector = world
            .look_up("hermes_constants:profile_cli_selector")
            .await?;
        op(
            world,
            Op::Add,
            &{
                let mut shown_1 = String::new();
                shown_1.push_str("hermes ");
                shown_1 += &shown(
                    world,
                    &world
                        .call(&profile_cli_selector, "__call__", Args::default())
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("auth add ");
                shown_1 += &shown(world, &slug, ' ', "").await?;
                Val::from(shown_1)
            },
            &if world.is_true(&auth_type).await? {
                {
                    let mut shown_2 = String::new();
                    shown_2.push_str(" --type ");
                    shown_2 += &shown(world, &auth_type, ' ', "").await?;
                    Val::from(shown_2)
                }
            } else {
                text("")
            },
        )
        .await
    })
}

/// `agent.turn_failure_copy:relogin_command_hint`
fn relogin_command_hint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let agent = locals.take("agent");
        let slug = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = provider.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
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
                "lower",
                Args::default(),
            )
            .await?;
        if !world.is_true(&slug).await? {
            return call(
                world,
                "agent.turn_failure_copy:auth_add_command",
                Args::new([text("<provider>")]),
            )
            .await;
        }
        let auth_kind = world.look_up("agent.error_surface:auth_kind").await?;
        if world
            .is_true(
                &call(
                    world,
                    "agent.turn_failure_copy:external_cli_relogin_command",
                    Args::new([slug.clone()]),
                )
                .await?,
            )
            .await?
            || (equal(
                world,
                &world
                    .call(
                        &auth_kind,
                        "__call__",
                        Args::new([slug.clone(), agent.clone()]),
                    )
                    .await?,
                &text("oauth"),
            )
            .await?)
        {
            return call(
                world,
                "agent.turn_failure_copy:oauth_relogin_command",
                Args::new([slug.clone()]),
            )
            .await;
        }
        call(
            world,
            "agent.turn_failure_copy:auth_add_command",
            Args::new([slug.clone()]),
        )
        .await
    })
}

/// `agent.turn_failure_copy:nonretryable_copy`
fn nonretryable_copy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let classified = locals.take("classified");
        let provider = locals.take("provider");
        let model = locals.take("model");
        let summary = locals.take("summary");
        let prefix_suggestion = locals.take("prefix_suggestion");
        let agent = locals.take("agent");
        let label = call(
            world,
            "agent.turn_failure_copy:provider_label_for",
            Args::new([provider.clone()]),
        )
        .await?;
        let display = world
            .call(
                &{
                    let first_1 = call(
                        world,
                        "builtins:getattr",
                        Args::new([classified.clone(), text("error_context"), Val::None]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                },
                "get",
                Args::new([text("display_message")]),
            )
            .await?;
        if world
            .is_instance(&display, &world.name("builtins:str")?)
            .await?
            && world
                .is_true(&world.call(&display, "strip", Args::default()).await?)
                .await?
        {
            return world.call(&display, "strip", Args::default()).await;
        }
        let mut template = Val::None;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([classified.clone(), text("is_auth"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            let auth_kind = world.look_up("agent.error_surface:auth_kind").await?;
            template = item(
                world,
                &world.look_up("agent.turn_failure_copy:_AUTH_COPY").await?,
                &world
                    .call(
                        &auth_kind,
                        "__call__",
                        Args::new([
                            call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_2 = provider.clone();
                                    if world.is_true(&first_2).await? {
                                        first_2
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                            agent.clone(),
                        ]),
                    )
                    .await?,
            )
            .await?;
        } else {
            template = world
                .call(
                    &world
                        .look_up("agent.turn_failure_copy:_NONRETRYABLE_COPY")
                        .await?,
                    "get",
                    Args::new([
                        world.get(&classified, "reason.value").await?,
                        world
                            .look_up("agent.turn_failure_copy:_NONRETRYABLE_DEFAULT_COPY")
                            .await?,
                    ]),
                )
                .await?;
            if (is_same(
                &world.get(&classified, "reason").await?,
                &world
                    .get(
                        &world
                            .look_up("agent.turn_failure_copy:FailoverReason")
                            .await?,
                        "data_policy_denied",
                    )
                    .await?,
            )) && world
                .is_true(
                    &call(
                        world,
                        "agent.turn_failure_copy:is_free_model",
                        Args::new([model.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                template = world
                    .look_up("agent.turn_failure_copy:DATA_POLICY_FREE_MODEL_COPY")
                    .await?;
            }
        }
        let prefix_hint = if world.is_true(&prefix_suggestion).await? {
            {
                let mut shown_3 = String::new();
                shown_3.push_str(" If you typed the name yourself it may be missing its vendor prefix — did you mean '");
                shown_3 += &shown(world, &prefix_suggestion, ' ', "").await?;
                shown_3.push_str("'?");
                Val::from(shown_3)
            }
        } else {
            text("")
        };
        let remedy = if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([classified.clone(), text("is_auth"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "agent.turn_failure_copy:discontinued_login_remedy",
                Args::new([provider.clone()]),
            )
            .await?
        } else {
            text("")
        };
        if world.is_true(&remedy).await? {
            template = world
                .look_up("agent.turn_failure_copy:_DISCONTINUED_LOGIN_COPY")
                .await?;
        }
        let relogin = if contains(world, &template, &text("{relogin}")).await? {
            call(
                world,
                "agent.turn_failure_copy:oauth_relogin_command",
                Args::new([provider.clone()]),
            )
            .await?
        } else {
            text("")
        };
        let body = world
            .call(
                &template,
                "format",
                Args::default()
                    .with("label", label.clone())
                    .with("model", model.clone())
                    .with(
                        "home",
                        call(
                            world,
                            "agent.turn_failure_copy:display_hermes_home",
                            Args::default(),
                        )
                        .await?,
                    )
                    .with("prefix_hint", prefix_hint.clone())
                    .with("relogin", relogin.clone())
                    .with("remedy", remedy.clone()),
            )
            .await?;
        Ok({
            let mut shown_4 = String::new();
            shown_4 += &shown(world, &body, ' ', "").await?;
            shown_4.push_str("\n\nProvider said: ");
            shown_4 += &shown(world, &summary, ' ', "").await?;
            Val::from(shown_4)
        })
    })
}

/// `agent.turn_failure_copy:content_policy_copy`
fn content_policy_copy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let label = locals.take("label");
        let summary = locals.take("summary");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &label, ' ', "").await?;
            shown_1.push_str("'s safety filter refused this request, so the model didn't answer. ");
            shown_1 += &shown(
                world,
                &world
                    .look_up("agent.turn_failure_copy:CONTENT_POLICY_NEXT_STEPS")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("\n\nProvider said: ");
            shown_1 += &shown(world, &summary, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `agent.turn_failure_copy:short_detail`
fn short_detail(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let limit = locals.take("limit");
        let text_ = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 =
                                call(world, "builtins:str", Args::new([exc.clone()])).await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                world
                                    .get(
                                        &call(world, "builtins:type", Args::new([exc.clone()]))
                                            .await?,
                                        "__name__",
                                    )
                                    .await?
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "splitlines",
                Args::default(),
            )
            .await?;
        let first = if world.is_true(&text_).await? {
            item(world, &text_, &Val::Int(0)).await?
        } else {
            world
                .get(
                    &call(world, "builtins:type", Args::new([exc.clone()])).await?,
                    "__name__",
                )
                .await?
        };
        Ok(
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([first.clone()])).await?,
                &limit,
                std::cmp::Ordering::is_le,
            )
            .await?
            {
                first.clone()
            } else {
                op(
                    world,
                    Op::Add,
                    &item(
                        world,
                        &first,
                        &slice(
                            world,
                            Val::None,
                            op(world, Op::Sub, &limit, &Val::Int(1)).await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                    &text("…"),
                )
                .await?
            },
        )
    })
}

/// `agent.turn_failure_copy:_Defaults.__missing__`
fn defaults_missing(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(text("")) })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.turn_failure_copy:launch_credentials_copy",
        launch_credentials_copy
    ),
    code!("agent.turn_failure_copy:stamp_failure", stamp_failure),
    code!(
        "agent.turn_failure_copy:untyped_failed_turn_display_kind",
        untyped_failed_turn_display_kind
    ),
    code!(
        "agent.turn_failure_copy:failed_turn_notice",
        failed_turn_notice
    ),
    code!(
        "agent.turn_failure_copy:provider_label_for",
        provider_label_for
    ),
    code!(
        "agent.turn_failure_copy:invalid_response_failure_reason",
        invalid_response_failure_reason
    ),
    code!(
        "agent.turn_failure_copy:exit_reason_failure",
        exit_reason_failure
    ),
    code!(
        "agent.turn_failure_copy:is_max_iteration_handoff",
        is_max_iteration_handoff
    ),
    code!("agent.turn_failure_copy:is_free_model", is_free_model),
    code!(
        "agent.turn_failure_copy:failure_cause_gloss",
        failure_cause_gloss
    ),
    code!("agent.turn_failure_copy:site_copy", site_copy),
    code!("agent.turn_failure_copy:exhausted_copy", exhausted_copy),
    code!("agent.turn_failure_copy:limit_reset_copy", limit_reset_copy),
    code!(
        "agent.turn_failure_copy:oauth_relogin_command",
        oauth_relogin_command
    ),
    code!(
        "agent.turn_failure_copy:discontinued_login_remedy",
        discontinued_login_remedy
    ),
    code!(
        "agent.turn_failure_copy:declared_login_command",
        declared_login_command
    ),
    code!(
        "agent.turn_failure_copy:render_login_command",
        render_login_command
    ),
    code!(
        "agent.turn_failure_copy:login_command_line",
        login_command_line
    ),
    code!(
        "agent.turn_failure_copy:powershell_command_line",
        powershell_command_line
    ),
    code!(
        "agent.turn_failure_copy:powershell_command_line.<locals>._literal",
        powershell_command_line_literal
    ),
    code!(
        "agent.turn_failure_copy:powershell_command_line.<locals>._arg",
        powershell_command_line_arg
    ),
    code!(
        "agent.turn_failure_copy:external_cli_relogin_command",
        external_cli_relogin_command
    ),
    code!("agent.turn_failure_copy:auth_add_command", auth_add_command),
    code!(
        "agent.turn_failure_copy:relogin_command_hint",
        relogin_command_hint
    ),
    code!(
        "agent.turn_failure_copy:nonretryable_copy",
        nonretryable_copy
    ),
    code!(
        "agent.turn_failure_copy:content_policy_copy",
        content_policy_copy
    ),
    code!("agent.turn_failure_copy:short_detail", short_detail),
    code!(
        "agent.turn_failure_copy:_Defaults.__missing__",
        defaults_missing
    ),
];
