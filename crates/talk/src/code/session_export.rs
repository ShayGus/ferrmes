//! `hermes_cli.session_export` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.session_export:normalize_export_format`
fn normalize_export_format(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fmt = locals.take("fmt");
        let value = world
            .call(
                &world
                    .look_up("hermes_cli.session_export:_EXPORT_FORMATS")
                    .await?,
                "get",
                Args::new([world
                    .call(
                        &world
                            .call(
                                &{
                                    let first_1 = fmt.clone();
                                    if world.is_true(&first_1).await? {
                                        first_1
                                    } else {
                                        text("jsonl")
                                    }
                                },
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
        if value.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("Unsupported session export format: ");
                        shown_2 += &shown(world, &fmt, ' ', "").await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(value.clone())
    })
}

/// `hermes_cli.session_export:normalize_export_only`
fn normalize_export_only(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let only = locals.take("only");
        if only.is_none() {
            return Ok(Val::None);
        }
        if contains(
            world,
            &world
                .look_up("hermes_cli.session_export:_ONLY_ALIASES")
                .await?,
            &world
                .call(
                    &world.call(&only, "strip", Args::default()).await?,
                    "lower",
                    Args::default(),
                )
                .await?,
        )
        .await?
        {
            return Ok(text("user-prompts"));
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:ValueError",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("Unsupported session export filter: ");
                    shown_1 += &shown(world, &only, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `hermes_cli.session_export:render_sessions_export`
fn render_sessions_export(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sessions = locals.take("sessions");
        let fmt = locals.take("fmt");
        let only = locals.take("only");
        let session_list = call(world, "builtins:list", Args::new([sessions.clone()])).await?;
        let export_format = call(
            world,
            "hermes_cli.session_export:normalize_export_format",
            Args::new([fmt.clone()]),
        )
        .await?;
        let prompts_only = Val::Bool(
            equal(
                world,
                &call(
                    world,
                    "hermes_cli.session_export:normalize_export_only",
                    Args::new([only.clone()]),
                )
                .await?,
                &text("user-prompts"),
            )
            .await?,
        );
        let mut lines = Val::None;
        if equal(world, &export_format, &text("jsonl")).await? {
            let rows = if world.is_true(&prompts_only).await? {
                call(
                    world,
                    "hermes_cli.session_export:iter_user_prompt_records",
                    Args::new([session_list.clone()]),
                )
                .await?
            } else {
                session_list.clone()
            };
            lines = list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &rows).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let row = thing_3;
                    all_1.push(
                        call(
                            world,
                            "json:dumps",
                            Args::new([row.clone()]).with("ensure_ascii", Val::Bool(false)),
                        )
                        .await?,
                    );
                }
                all_1
            });
            return Ok(if world.is_true(&lines).await? {
                op(
                    world,
                    Op::Add,
                    &world
                        .call(&text("\n"), "join", Args::new([lines.clone()]))
                        .await?,
                    &text("\n"),
                )
                .await?
            } else {
                text("")
            });
        }
        let mut multi_title = Val::None;
        let mut append_body = Val::None;
        let mut headings = Val::None;
        if world.is_true(&prompts_only).await? {
            let [part_4, part_5] = unpack(
                world,
                &Val::tuple([
                    text("User prompts export"),
                    world
                        .look_up("hermes_cli.session_export:_append_prompt_records")
                        .await?,
                ]),
            )
            .await?;
            multi_title = part_4;
            append_body = part_5;
            headings = Val::tuple([
                world.closure(
                    "hermes_cli.session_export:render_sessions_export.<locals>.<lambda>",
                    &[],
                    render_sessions_export_lambda,
                    vec![Param {
                        name: "s",
                        kind: "",
                        default: None,
                    }],
                    &[],
                ),
                world.closure(
                    "hermes_cli.session_export:render_sessions_export.<locals>.<lambda>",
                    &[],
                    render_sessions_export_lambda_2,
                    vec![Param {
                        name: "s",
                        kind: "",
                        default: None,
                    }],
                    &[],
                ),
            ]);
        } else {
            let [part_6, part_7] = unpack(
                world,
                &Val::tuple([
                    text("Hermes sessions export"),
                    world
                        .look_up("hermes_cli.session_export:_append_session_messages")
                        .await?,
                ]),
            )
            .await?;
            multi_title = part_6;
            append_body = part_7;
            headings = op(
                world,
                Op::Mul,
                &Val::tuple([world.closure(
                    "hermes_cli.session_export:render_sessions_export.<locals>.<lambda>",
                    &[],
                    render_sessions_export_lambda_3,
                    vec![Param {
                        name: "s",
                        kind: "",
                        default: None,
                    }],
                    &[],
                )]),
                &Val::Int(2),
            )
            .await?;
        }
        lines = list(vec![]);
        let single = Val::Bool(
            equal(
                world,
                &call(world, "builtins:len", Args::new([session_list.clone()])).await?,
                &Val::Int(1),
            )
            .await?,
        );
        if !world.is_true(&single).await? {
            lines = change(
                world,
                Op::Add,
                &lines,
                &list(vec![
                    {
                        let mut shown_8 = String::new();
                        shown_8.push_str("# ");
                        shown_8 += &shown(world, &multi_title, ' ', "").await?;
                        Val::from(shown_8)
                    },
                    text(""),
                ]),
            )
            .await?;
        }
        let mut each_9 = Each::of(world, &session_list).await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let session = thing_10;
            let level = if world.is_true(&single).await? {
                Val::Int(1)
            } else {
                Val::Int(2)
            };
            lines = change(
                world,
                Op::Add,
                &lines,
                &list({
                    let mut all_11 = Vec::new();
                    all_11.push({
                        let mut shown_12 = String::new();
                        shown_12 += &shown(
                            world,
                            &op(world, Op::Mul, &text("#"), &level).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_12.push_str(" ");
                        shown_12 += &shown(
                            world,
                            &world
                                .call(
                                    &item(
                                        world,
                                        &headings,
                                        &op(world, Op::Sub, &level, &Val::Int(1)).await?,
                                    )
                                    .await?,
                                    "__call__",
                                    Args::new([session.clone()]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_12)
                    });
                    all_11.extend(
                        world
                            .items(
                                &call(
                                    world,
                                    "hermes_cli.session_export:_session_metadata_lines",
                                    Args::new([session.clone()]),
                                )
                                .await?,
                            )
                            .await?,
                    );
                    all_11.push(text(""));
                    all_11
                }),
            )
            .await?;
            world
                .call(
                    &append_body,
                    "__call__",
                    Args::new([lines.clone(), session.clone()]).with(
                        "heading_level",
                        op(world, Op::Add, &level, &Val::Int(1)).await?,
                    ),
                )
                .await?;
        }
        if world.is_true(&prompts_only).await? && !world.is_true(&session_list).await? {
            lines = change(
                world,
                Op::Add,
                &lines,
                &list(vec![text("_No user prompts found._"), text("")]),
            )
            .await?;
        }
        while world.is_true(&lines).await?
            && (equal(world, &item(world, &lines, &Val::Int(-1)).await?, &text("")).await?)
        {
            world.call(&lines, "pop", Args::default()).await?;
        }
        op(
            world,
            Op::Add,
            &world
                .call(&text("\n"), "join", Args::new([lines.clone()]))
                .await?,
            &text("\n"),
        )
        .await
    })
}

/// `hermes_cli.session_export:render_sessions_export.<locals>.<lambda>`
fn render_sessions_export_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("User prompts for session ");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.session_export:_heading_text",
                    Args::new([call(
                        world,
                        "hermes_cli.session_export:_session_id",
                        Args::new([s.clone()]),
                    )
                    .await?]),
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

/// `hermes_cli.session_export:render_sessions_export.<locals>.<lambda>`
fn render_sessions_export_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("Session ");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.session_export:_heading_text",
                    Args::new([call(
                        world,
                        "hermes_cli.session_export:_session_id",
                        Args::new([s.clone()]),
                    )
                    .await?]),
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

/// `hermes_cli.session_export:render_sessions_export.<locals>.<lambda>`
fn render_sessions_export_lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("Session: ");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.session_export:_heading_text",
                    Args::new([call(
                        world,
                        "hermes_cli.session_export:_session_title_or_id",
                        Args::new([s.clone()]),
                    )
                    .await?]),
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

/// `hermes_cli.session_export:export_record_count`
fn export_record_count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sessions = locals.take("sessions");
        let only = locals.take("only");
        let session_list = call(world, "builtins:list", Args::new([sessions.clone()])).await?;
        if equal(
            world,
            &call(
                world,
                "hermes_cli.session_export:normalize_export_only",
                Args::new([only.clone()]),
            )
            .await?,
            &text("user-prompts"),
        )
        .await?
        {
            return Ok(Val::tuple([
                call(
                    world,
                    "builtins:sum",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(
                            world,
                            &call(
                                world,
                                "hermes_cli.session_export:iter_user_prompt_records",
                                Args::new([session_list.clone()]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let _unused = thing_3;
                            all_1.push(Val::Int(1));
                        }
                        all_1
                    })]),
                )
                .await?,
                text("prompt"),
            ]));
        }
        Ok(Val::tuple([
            call(world, "builtins:len", Args::new([session_list.clone()])).await?,
            text("session"),
        ]))
    })
}

/// `hermes_cli.session_export:iter_user_prompt_records`
fn iter_user_prompt_records(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sessions = locals.take("sessions");
        let mut index = Val::None;
        let mut message = Val::None;
        let mut record = Val::None;
        let mut message_id = Val::None;
        let mut event_id = Val::None;
        let mut each_1 = Each::of(world, &sessions).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let session = thing_2;
            let session_id = call(
                world,
                "builtins:str",
                Args::new([{
                    let first_4 = world.call(&session, "get", Args::new([text("id")])).await?;
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        {
                            let first_3 = world
                                .call(&session, "get", Args::new([text("session_id")]))
                                .await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                text("")
                            }
                        }
                    }
                }]),
            )
            .await?;
            let prompts = list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(
                    world,
                    &call(
                        world,
                        "hermes_cli.session_export:_messages",
                        Args::new([session.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let m = thing_7;
                    if !(equal(
                        world,
                        &world.call(&m, "get", Args::new([text("role")])).await?,
                        &text("user"),
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_5.push(m.clone());
                }
                all_5
            });
            let mut each_8 = Each::of(
                world,
                &call(
                    world,
                    "builtins:enumerate",
                    Args::new([prompts.clone()]).with("start", Val::Int(1)),
                )
                .await?,
            )
            .await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let [part_10, part_11] = unpack(world, &thing_9).await?;
                index = part_10;
                message = part_11;
                record = {
                    let new_12 = NewDict::default();
                    new_12.put(text("session_id"), session_id.clone());
                    new_12.put(text("index"), index.clone());
                    new_12.put(
                        text("created_at"),
                        call(
                            world,
                            "hermes_cli.session_export:_format_timestamp",
                            Args::new([
                                world
                                    .call(&message, "get", Args::new([text("timestamp")]))
                                    .await?,
                                session_id.clone(),
                            ]),
                        )
                        .await?,
                    );
                    new_12.put(text("role"), text("user"));
                    new_12.put(
                        text("text"),
                        call(
                            world,
                            "hermes_cli.session_export:_message_text",
                            Args::new([world
                                .call(&message, "get", Args::new([text("content")]))
                                .await?]),
                        )
                        .await?,
                    );
                    new_12.done()
                };
                if !{
                    message_id = world.call(&message, "get", Args::new([text("id")])).await?;
                    message_id.clone()
                }
                .is_none()
                {
                    put_item(world, &record, &text("message_id"), message_id.clone()).await?;
                }
                if world
                    .is_true(&{
                        event_id = {
                            let first_13 = world
                                .call(&message, "get", Args::new([text("platform_message_id")]))
                                .await?;
                            if world.is_true(&first_13).await? {
                                first_13
                            } else {
                                world
                                    .call(&message, "get", Args::new([text("event_id")]))
                                    .await?
                            }
                        };
                        event_id.clone()
                    })
                    .await?
                {
                    put_item(world, &record, &text("event_id"), event_id.clone()).await?;
                }
                locals.give(record.clone()).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.session_export:_append_prompt_records`
fn append_prompt_records(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut lines = locals.take("lines");
        let session = locals.take("session");
        let heading_level = locals.take("heading_level");
        let prompts = call(
            world,
            "builtins:list",
            Args::new([call(
                world,
                "hermes_cli.session_export:iter_user_prompt_records",
                Args::new([list(vec![session.clone()])]),
            )
            .await?]),
        )
        .await?;
        if !world.is_true(&prompts).await? {
            lines = change(
                world,
                Op::Add,
                &lines,
                &list(vec![text("_No user prompts found._"), text("")]),
            )
            .await?;
            return Ok(Val::None);
        }
        let marker = op(world, Op::Mul, &text("#"), &heading_level).await?;
        let mut message_id = Val::None;
        let mut each_1 = Each::of(world, &prompts).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let prompt = thing_2;
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3 += &shown(world, &marker, ' ', "").await?;
                        shown_3.push_str(" ");
                        shown_3 +=
                            &shown(world, &item(world, &prompt, &text("index")).await?, ' ', "")
                                .await?;
                        shown_3.push_str(". ");
                        shown_3 += &shown(
                            world,
                            &{
                                let first_4 = world
                                    .call(&prompt, "get", Args::new([text("created_at")]))
                                    .await?;
                                if world.is_true(&first_4).await? {
                                    first_4
                                } else {
                                    text("timestamp unavailable")
                                }
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_3)
                    }]),
                )
                .await?;
            if !{
                message_id = world
                    .call(&prompt, "get", Args::new([text("message_id")]))
                    .await?;
                message_id.clone()
            }
            .is_none()
            {
                lines = change(
                    world,
                    Op::Add,
                    &lines,
                    &list(vec![
                        {
                            let mut shown_5 = String::new();
                            shown_5.push_str("Message ID: `");
                            shown_5 += &shown(world, &message_id, ' ', "").await?;
                            shown_5.push_str("`");
                            Val::from(shown_5)
                        },
                        text(""),
                    ]),
                )
                .await?;
            }
            lines = change(
                world,
                Op::Add,
                &lines,
                &list(vec![
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_6 = world
                                .call(&prompt, "get", Args::new([text("text")]))
                                .await?;
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    text(""),
                ]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.session_export:_append_session_messages`
fn append_session_messages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut _lines = locals.take("lines");
        let session = locals.take("session");
        let heading_level = locals.take("heading_level");
        let marker = op(world, Op::Mul, &text("#"), &heading_level).await?;
        let visible_messages = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.session_export:_messages",
                    Args::new([session.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let message_2 = thing_3;
                if !(!equal(
                    world,
                    &world
                        .call(&message_2, "get", Args::new([text("role")]))
                        .await?,
                    &text("system"),
                )
                .await?)
                {
                    continue;
                }
                all_1.push(message_2.clone());
            }
            all_1
        });
        if !world.is_true(&visible_messages).await? {
            _lines = change(
                world,
                Op::Add,
                &_lines,
                &list(vec![text("_No messages found._"), text("")]),
            )
            .await?;
            return Ok(Val::None);
        }
        let mut tool_name = Val::None;
        let mut label = Val::None;
        let mut each_4 = Each::of(world, &visible_messages).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let message = thing_5;
            let role = call(
                world,
                "builtins:str",
                Args::new([{
                    let first_6 = world
                        .call(&message, "get", Args::new([text("role")]))
                        .await?;
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        text("unknown")
                    }
                }]),
            )
            .await?;
            let timestamp = call(
                world,
                "hermes_cli.session_export:_format_timestamp",
                Args::new([
                    world
                        .call(&message, "get", Args::new([text("timestamp")]))
                        .await?,
                    call(
                        world,
                        "hermes_cli.session_export:_session_id",
                        Args::new([session.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?;
            let suffix = if world.is_true(&timestamp).await? {
                {
                    let mut shown_7 = String::new();
                    shown_7.push_str(" - ");
                    shown_7 += &shown(world, &timestamp, ' ', "").await?;
                    Val::from(shown_7)
                }
            } else {
                text("")
            };
            let text_ = call(
                world,
                "hermes_cli.session_export:_message_text",
                Args::new([world
                    .call(&message, "get", Args::new([text("content")]))
                    .await?]),
            )
            .await?;
            if equal(world, &role, &text("tool")).await? {
                tool_name = call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_9 = world
                            .call(&message, "get", Args::new([text("tool_name")]))
                            .await?;
                        if world.is_true(&first_9).await? {
                            first_9
                        } else {
                            {
                                let first_8 = world
                                    .call(&message, "get", Args::new([text("name")]))
                                    .await?;
                                if world.is_true(&first_8).await? {
                                    first_8
                                } else {
                                    text("tool")
                                }
                            }
                        }
                    }]),
                )
                .await?;
                _lines = change(
                    world,
                    Op::Add,
                    &_lines,
                    &list(vec![
                        {
                            let mut shown_10 = String::new();
                            shown_10 += &shown(world, &marker, ' ', "").await?;
                            shown_10.push_str(" Tool: ");
                            shown_10 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.session_export:_heading_text",
                                    Args::new([tool_name.clone()]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_10 += &shown(world, &suffix, ' ', "").await?;
                            Val::from(shown_10)
                        },
                        text(""),
                        {
                            let mut shown_11 = String::new();
                            shown_11.push_str("<details><summary>");
                            shown_11 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.session_export:html_escape",
                                    Args::new([tool_name.clone()]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_11.push_str("</summary>");
                            Val::from(shown_11)
                        },
                        text(""),
                        call(
                            world,
                            "hermes_cli.session_export:_fenced_text",
                            Args::new([text_.clone()]),
                        )
                        .await?,
                        text(""),
                        text("</details>"),
                        text(""),
                    ]),
                )
                .await?;
            } else {
                label = world
                    .call(
                        &{
                            let new_12 = NewDict::default();
                            new_12.put(text("user"), text("User"));
                            new_12.put(text("assistant"), text("Assistant"));
                            new_12.done()
                        },
                        "get",
                        Args::new([
                            role.clone(),
                            world.call(&role, "title", Args::default()).await?,
                        ]),
                    )
                    .await?;
                _lines = change(
                    world,
                    Op::Add,
                    &_lines,
                    &list(vec![
                        {
                            let mut shown_13 = String::new();
                            shown_13 += &shown(world, &marker, ' ', "").await?;
                            shown_13.push_str(" ");
                            shown_13 += &shown(world, &label, ' ', "").await?;
                            shown_13 += &shown(world, &suffix, ' ', "").await?;
                            Val::from(shown_13)
                        },
                        text(""),
                        text_.clone(),
                        text(""),
                    ]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.session_export:_messages`
fn messages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &{
                let first_4 = world
                    .call(&session, "get", Args::new([text("messages")]))
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    list(vec![])
                }
            })
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let message = thing_3;
                if !(world
                    .is_instance(&message, &world.name("builtins:dict")?)
                    .await?)
                {
                    continue;
                }
                all_1.push(message.clone());
            }
            all_1
        }))
    })
}

/// `hermes_cli.session_export:_message_text`
fn message_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        if world
            .is_instance(&content, &world.name("builtins:list")?)
            .await?
        {
            return world
                .call(
                    &text("\n"),
                    "join",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(
                            world,
                            &call(
                                world,
                                "builtins:map",
                                Args::new([
                                    world
                                        .look_up("hermes_cli.session_export:_content_part_text")
                                        .await?,
                                    content.clone(),
                                ]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let part = thing_3;
                            if !world.is_true(&part).await? {
                                continue;
                            }
                            all_1.push(part.clone());
                        }
                        all_1
                    })]),
                )
                .await;
        }
        Ok(if content.is_none() {
            text("")
        } else {
            call(
                world,
                "hermes_cli.session_export:_content_part_text",
                Args::new([content.clone()]),
            )
            .await?
        })
    })
}

/// `hermes_cli.session_export:_content_part_text`
fn content_part_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let part = locals.take("part");
        if !(world
            .is_instance(&part, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(
                if world
                    .is_instance(&part, &world.name("builtins:str")?)
                    .await?
                {
                    part.clone()
                } else {
                    call(world, "builtins:str", Args::new([part.clone()])).await?
                },
            );
        }
        let mut value = Val::None;
        let mut each_1 = Each::of(world, &Val::tuple([text("text"), text("content")])).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            if world
                .is_instance(
                    &{
                        value = world.call(&part, "get", Args::new([key.clone()])).await?;
                        value.clone()
                    },
                    &world.name("builtins:str")?,
                )
                .await?
            {
                return Ok(value.clone());
            }
        }
        call(
            world,
            "json:dumps",
            Args::new([part.clone()])
                .with("ensure_ascii", Val::Bool(false))
                .with("sort_keys", Val::Bool(true)),
        )
        .await
    })
}

/// `hermes_cli.session_export:_format_timestamp`
fn format_timestamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let session_id = locals.take("session_id");
        if value.is_none() {
            return Ok(Val::None);
        }
        let mut dt = Val::None;
        if world
            .is_instance(
                &value,
                &world.look_up("hermes_cli.session_export:datetime").await?,
            )
            .await?
        {
            dt = world
                .call(
                    &if world.is_true(&world.get(&value, "tzinfo").await?).await? {
                        value.clone()
                    } else {
                        world
                            .call(
                                &value,
                                "replace",
                                Args::default().with(
                                    "tzinfo",
                                    world.look_up("hermes_cli.session_export:UTC").await?,
                                ),
                            )
                            .await?
                    },
                    "astimezone",
                    Args::new([world.look_up("hermes_cli.session_export:UTC").await?]),
                )
                .await?;
        } else {
            let mut ts = Val::None;
            if {
                ts = call(
                    world,
                    "hermes_cli.session_export:coerce_epoch",
                    Args::new([value.clone()]).with("session_id", session_id.clone()),
                )
                .await?;
                ts.clone()
            }
            .is_none()
            {
                return call(world, "builtins:str", Args::new([value.clone()])).await;
            } else {
                dt = world
                    .call(
                        &world.look_up("hermes_cli.session_export:datetime").await?,
                        "fromtimestamp",
                        Args::new([ts.clone()])
                            .with("tz", world.look_up("hermes_cli.session_export:UTC").await?),
                    )
                    .await?;
            }
        }
        world
            .call(
                &world
                    .call(
                        &dt,
                        "isoformat",
                        Args::default().with("timespec", text("seconds")),
                    )
                    .await?,
                "replace",
                Args::new([text("+00:00"), text("Z")]),
            )
            .await
    })
}

/// `hermes_cli.session_export:_session_metadata_lines`
fn session_metadata_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        let lines = list(vec![{
            let mut shown_1 = String::new();
            shown_1.push_str("- Session ID: `");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.session_export:_session_id",
                    Args::new([session.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("`");
            Val::from(shown_1)
        }]);
        let mut each_2 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([text("source"), text("Source")]),
                Val::tuple([text("model"), text("Model")]),
            ]),
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let key = part_4;
            let label = part_5;
            if world
                .is_true(
                    &world
                        .call(&session, "get", Args::new([key.clone()]))
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6.push_str("- ");
                            shown_6 += &shown(world, &label, ' ', "").await?;
                            shown_6.push_str(": `");
                            shown_6 +=
                                &shown(world, &item(world, &session, &key).await?, ' ', "").await?;
                            shown_6.push_str("`");
                            Val::from(shown_6)
                        }]),
                    )
                    .await?;
            }
        }
        let mut title = Val::None;
        if world
            .is_true(&{
                title = world
                    .call(&session, "get", Args::new([text("title")]))
                    .await?;
                title.clone()
            })
            .await?
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7.push_str("- Title: ");
                        shown_7 += &shown(
                            world,
                            &world
                                .call(
                                    &world
                                        .call(
                                            &text(" "),
                                            "join",
                                            Args::new([world
                                                .call(
                                                    &call(
                                                        world,
                                                        "builtins:str",
                                                        Args::new([title.clone()]),
                                                    )
                                                    .await?,
                                                    "splitlines",
                                                    Args::default(),
                                                )
                                                .await?]),
                                        )
                                        .await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_7)
                    }]),
                )
                .await?;
        }
        let mut started = Val::None;
        if world
            .is_true(&{
                started = call(
                    world,
                    "hermes_cli.session_export:_format_timestamp",
                    Args::new([
                        world
                            .call(&session, "get", Args::new([text("started_at")]))
                            .await?,
                        call(
                            world,
                            "hermes_cli.session_export:_session_id",
                            Args::new([session.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                started.clone()
            })
            .await?
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_8 = String::new();
                        shown_8.push_str("- Started: ");
                        shown_8 += &shown(world, &started, ' ', "").await?;
                        Val::from(shown_8)
                    }]),
                )
                .await?;
        }
        let mut message_count = Val::None;
        if !{
            message_count = world
                .call(&session, "get", Args::new([text("message_count")]))
                .await?;
            message_count.clone()
        }
        .is_none()
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_9 = String::new();
                        shown_9.push_str("- Messages: ");
                        shown_9 += &shown(world, &message_count, ' ', "").await?;
                        Val::from(shown_9)
                    }]),
                )
                .await?;
        }
        Ok(lines.clone())
    })
}

/// `hermes_cli.session_export:_session_id`
fn session_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        call(
            world,
            "builtins:str",
            Args::new([{
                let first_2 = world.call(&session, "get", Args::new([text("id")])).await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    {
                        let first_1 = world
                            .call(&session, "get", Args::new([text("session_id")]))
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("unknown")
                        }
                    }
                }
            }]),
        )
        .await
    })
}

/// `hermes_cli.session_export:_session_title_or_id`
fn session_title_or_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        Ok({
            let first_1 = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_2 = world
                                .call(&session, "get", Args::new([text("title")]))
                                .await?;
                            if world.is_true(&first_2).await? {
                                first_2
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
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.session_export:_session_id",
                    Args::new([session.clone()]),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.session_export:_heading_text`
fn heading_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok({
            let first_1 = world
                .call(
                    &world
                        .call(
                            &text(" "),
                            "join",
                            Args::new([world
                                .call(
                                    &call(world, "builtins:str", Args::new([value.clone()]))
                                        .await?,
                                    "splitlines",
                                    Args::default(),
                                )
                                .await?]),
                        )
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("unknown")
            }
        })
    })
}

/// `hermes_cli.session_export:_fenced_text`
fn fenced_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let language = locals.take("language");
        let mut fence = text("```");
        while contains(world, &text_, &fence).await? {
            fence = change(world, Op::Add, &fence, &text("`")).await?;
        }
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &fence, ' ', "").await?;
            shown_1 += &shown(world, &language, ' ', "").await?;
            shown_1.push_str("\n");
            shown_1 += &shown(world, &text_, ' ', "").await?;
            shown_1.push_str("\n");
            shown_1 += &shown(world, &fence, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.session_export:assert_exports_safe`
fn assert_exports_safe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let session_ids = locals.take("session_ids");
        let mut max_messages = locals.take("max_messages");
        if max_messages.is_none() {
            max_messages = call(
                world,
                "hermes_cli.session_export:resolved_max_export_messages",
                Args::default(),
            )
            .await?;
        }
        if equal(world, &max_messages, &Val::Int(0)).await? {
            return Ok(Val::None);
        }
        let mut each_1 = Each::of(world, &session_ids).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let session_id = thing_2;
            world
                .call(
                    &world.get(&store, "maintenance").await?,
                    "assert_export_safe",
                    Args::new([session_id.clone(), max_messages.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.session_export:_render_html_for_save`
fn render_html_for_save(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        let generate_html_export = world
            .look_up("hermes_cli.session_export_html:generate_html_export")
            .await?;
        world
            .call(
                &generate_html_export,
                "__call__",
                Args::new([session.clone()]),
            )
            .await
    })
}

/// `hermes_cli.session_export:<lambda>:359`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        Ok(call(
            world,
            "json:dumps",
            Args::new([session.clone()])
                .with("indent", Val::Int(2))
                .with("ensure_ascii", Val::Bool(false))
                .with("default", world.name("builtins:str")?),
        )
        .await?)
    })
}

/// `hermes_cli.session_export:<lambda>:360`
fn lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        Ok(call(
            world,
            "hermes_cli.session_export:render_sessions_export",
            Args::new([list(vec![session.clone()])]).with("fmt", text("markdown")),
        )
        .await?)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.session_export:normalize_export_format",
        normalize_export_format
    ),
    code!(
        "hermes_cli.session_export:normalize_export_only",
        normalize_export_only
    ),
    code!(
        "hermes_cli.session_export:render_sessions_export",
        render_sessions_export
    ),
    code!(
        "hermes_cli.session_export:export_record_count",
        export_record_count
    ),
    code!(
        "hermes_cli.session_export:iter_user_prompt_records",
        iter_user_prompt_records
    ),
    code!(
        "hermes_cli.session_export:_append_prompt_records",
        append_prompt_records
    ),
    code!(
        "hermes_cli.session_export:_append_session_messages",
        append_session_messages
    ),
    code!("hermes_cli.session_export:_messages", messages),
    code!("hermes_cli.session_export:_message_text", message_text),
    code!(
        "hermes_cli.session_export:_content_part_text",
        content_part_text
    ),
    code!(
        "hermes_cli.session_export:_format_timestamp",
        format_timestamp
    ),
    code!(
        "hermes_cli.session_export:_session_metadata_lines",
        session_metadata_lines
    ),
    code!("hermes_cli.session_export:_session_id", session_id),
    code!(
        "hermes_cli.session_export:_session_title_or_id",
        session_title_or_id
    ),
    code!("hermes_cli.session_export:_heading_text", heading_text),
    code!("hermes_cli.session_export:_fenced_text", fenced_text),
    code!(
        "hermes_cli.session_export:assert_exports_safe",
        assert_exports_safe
    ),
    code!(
        "hermes_cli.session_export:_render_html_for_save",
        render_html_for_save
    ),
    code!("hermes_cli.session_export:<lambda>:359", lambda),
    code!("hermes_cli.session_export:<lambda>:360", lambda_2),
];
