//! `hermes_cli.session_export_md` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.session_export_md:_iso_timestamp`
fn iso_timestamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if value.is_none() || (equal(world, &value, &text("")).await?) {
            return Ok(text(""));
        }
        let mut ts = Val::None;
        if {
            ts = call(
                world,
                "hermes_cli.session_export_md:coerce_epoch",
                Args::new([value.clone()]),
            )
            .await?;
            ts.clone()
        }
        .is_none()
        {
            return call(world, "builtins:str", Args::new([value.clone()])).await;
        }
        world
            .call(
                &world
                    .call(
                        &world
                            .call(
                                &world
                                    .look_up("hermes_cli.session_export_md:datetime")
                                    .await?,
                                "fromtimestamp",
                                Args::new([ts.clone()]).with(
                                    "tz",
                                    world.look_up("hermes_cli.session_export_md:UTC").await?,
                                ),
                            )
                            .await?,
                        "isoformat",
                        Args::default(),
                    )
                    .await?,
                "replace",
                Args::new([text("+00:00"), text("Z")]),
            )
            .await
    })
}

/// `hermes_cli.session_export_md:_frontmatter_line`
fn frontmatter_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let value = locals.take("value");
        let mut shown_ = Val::None;
        if value.is_none()
            || world
                .is_instance(&value, &world.name("builtins:bool")?)
                .await?
        {
            shown_ = item(
                world,
                &{
                    let new_1 = NewDict::default();
                    new_1.put(Val::None, text("null"));
                    new_1.put(Val::Bool(true), text("true"));
                    new_1.put(Val::Bool(false), text("false"));
                    new_1.done()
                },
                &value,
            )
            .await?;
        } else {
            shown_ = call(
                world,
                "json:dumps",
                Args::new([
                    if world
                        .is_instance(
                            &value,
                            &Val::tuple([
                                world.name("builtins:int")?,
                                world.name("builtins:float")?,
                                world.name("builtins:list")?,
                            ]),
                        )
                        .await?
                    {
                        value.clone()
                    } else {
                        call(world, "builtins:str", Args::new([value.clone()])).await?
                    },
                ])
                .with("ensure_ascii", Val::Bool(false)),
            )
            .await?;
        }
        Ok({
            let mut shown_2 = String::new();
            shown_2 += &shown(world, &key, ' ', "").await?;
            shown_2.push_str(": ");
            shown_2 += &shown(world, &shown_, ' ', "").await?;
            Val::from(shown_2)
        })
    })
}

/// `hermes_cli.session_export_md:_json_block`
fn json_block(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &text("```json\n"),
                &call(
                    world,
                    "json:dumps",
                    Args::new([value.clone()])
                        .with("ensure_ascii", Val::Bool(false))
                        .with("indent", Val::Int(2)),
                )
                .await?,
            )
            .await?,
            &text("\n```"),
        )
        .await
    })
}

/// `hermes_cli.session_export_md:_message_heading`
fn message_heading(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let role = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = world
                    .call(&message, "get", Args::new([text("role")]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("message")
                }
            }]),
        )
        .await?;
        let name = {
            let first_2 = world
                .call(&message, "get", Args::new([text("name")]))
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                world
                    .call(&message, "get", Args::new([text("tool_name")]))
                    .await?
            }
        };
        let label = if (equal(world, &role, &text("tool")).await?) && world.is_true(&name).await? {
            {
                let mut shown_3 = String::new();
                shown_3.push_str("Tool — ");
                shown_3 += &shown(world, &name, ' ', "").await?;
                Val::from(shown_3)
            }
        } else {
            world.call(&role, "capitalize", Args::default()).await?
        };
        let timestamp = call(
            world,
            "hermes_cli.session_export_md:_iso_timestamp",
            Args::new([{
                let first_4 = world
                    .call(&message, "get", Args::new([text("created_at")]))
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    world
                        .call(&message, "get", Args::new([text("timestamp")]))
                        .await?
                }
            }]),
        )
        .await?;
        Ok({
            let mut shown_5 = String::new();
            shown_5.push_str("### ");
            shown_5 += &shown(world, &label, ' ', "").await?;
            shown_5 += &shown(
                world,
                &if world.is_true(&timestamp).await? {
                    op(world, Op::Add, &text(" — "), &timestamp).await?
                } else {
                    text("")
                },
                ' ',
                "",
            )
            .await?;
            Val::from(shown_5)
        })
    })
}

/// `hermes_cli.session_export_md:_session_id`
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
                            text("unknown-session")
                        }
                    }
                }
            }]),
        )
        .await
    })
}

/// `hermes_cli.session_export_md:_segments`
fn segments(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        let segments = world
            .call(&session, "get", Args::new([text("segments")]))
            .await?;
        Ok(
            if world
                .is_instance(&segments, &world.name("builtins:list")?)
                .await?
                && world.is_true(&segments).await?
            {
                list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &segments).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let s = thing_3;
                        if !(world.is_instance(&s, &world.name("builtins:dict")?).await?) {
                            continue;
                        }
                        all_1.push(s.clone());
                    }
                    all_1
                })
            } else {
                list(vec![session.clone()])
            },
        )
    })
}

/// `hermes_cli.session_export_md:_message_count`
fn message_count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(
                        world,
                        "hermes_cli.session_export_md:_segments",
                        Args::new([session.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let seg = thing_3;
                    all_1.push(
                        call(
                            world,
                            "builtins:len",
                            Args::new([{
                                let first_4 = world
                                    .call(&seg, "get", Args::new([text("messages")]))
                                    .await?;
                                if world.is_true(&first_4).await? {
                                    first_4
                                } else {
                                    list(vec![])
                                }
                            }]),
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

/// `hermes_cli.session_export_md:_render_messages`
fn render_messages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        let segments = call(
            world,
            "hermes_cli.session_export_md:_segments",
            Args::new([session.clone()]),
        )
        .await?;
        if equal(
            world,
            &call(
                world,
                "hermes_cli.session_export_md:_message_count",
                Args::new([session.clone()]),
            )
            .await?,
            &Val::Int(0),
        )
        .await?
        {
            return Ok(text("## Messages\n\n_No messages in this session._\n"));
        }
        let parts = list(vec![text("## Messages\n")]);
        let mut message = Val::None;
        let mut content = Val::None;
        let mut rendered = Val::None;
        let mut tool_calls = Val::None;
        let mut each_1 = Each::of(world, &segments).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let segment = thing_2;
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([segments.clone()])).await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                world
                    .call(
                        &parts,
                        "append",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("## Compression segment: ");
                            shown_3 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.session_export_md:_session_id",
                                    Args::new([segment.clone()]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_3.push_str("\n");
                            Val::from(shown_3)
                        }]),
                    )
                    .await?;
            }
            let mut each_4 = Each::of(
                world,
                &call(
                    world,
                    "builtins:list",
                    Args::new([{
                        let first_6 = world
                            .call(&segment, "get", Args::new([text("messages")]))
                            .await?;
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            list(vec![])
                        }
                    }]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                message = thing_5;
                world
                    .call(
                        &parts,
                        "append",
                        Args::new([op(
                            world,
                            Op::Add,
                            &call(
                                world,
                                "hermes_cli.session_export_md:_message_heading",
                                Args::new([message.clone()]),
                            )
                            .await?,
                            &text("\n"),
                        )
                        .await?]),
                    )
                    .await?;
                content = world
                    .call(&message, "get", Args::new([text("content")]))
                    .await?;
                rendered = if content.is_none() {
                    text("")
                } else {
                    if world
                        .is_instance(&content, &world.name("builtins:str")?)
                        .await?
                    {
                        world.call(&content, "rstrip", Args::default()).await?
                    } else {
                        call(
                            world,
                            "hermes_cli.session_export_md:_json_block",
                            Args::new([content.clone()]),
                        )
                        .await?
                    }
                };
                if world.is_true(&rendered).await? {
                    world
                        .call(
                            &parts,
                            "append",
                            Args::new([op(world, Op::Add, &rendered, &text("\n")).await?]),
                        )
                        .await?;
                }
                if world
                    .is_true(&{
                        tool_calls = world
                            .call(&message, "get", Args::new([text("tool_calls")]))
                            .await?;
                        tool_calls.clone()
                    })
                    .await?
                {
                    world
                        .call(
                            &parts,
                            "append",
                            Args::new([op(
                                world,
                                Op::Add,
                                &op(
                                    world,
                                    Op::Add,
                                    &text("\n\n## Tool calls\n\n"),
                                    &call(
                                        world,
                                        "hermes_cli.session_export_md:_json_block",
                                        Args::new([tool_calls.clone()]),
                                    )
                                    .await?,
                                )
                                .await?,
                                &text("\n"),
                            )
                            .await?]),
                        )
                        .await?;
                }
                world.call(&parts, "append", Args::new([text("")])).await?;
            }
        }
        op(
            world,
            Op::Add,
            &world
                .call(
                    &world
                        .call(&text("\n"), "join", Args::new([parts.clone()]))
                        .await?,
                    "rstrip",
                    Args::default(),
                )
                .await?,
            &text("\n"),
        )
        .await
    })
}

/// `hermes_cli.session_export_md:_export_body_without_hash`
fn export_body_without_hash(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        let fmt = locals.take("fmt");
        let exported_at = locals.take("exported_at");
        let session_id = call(
            world,
            "hermes_cli.session_export_md:_session_id",
            Args::new([session.clone()]),
        )
        .await?;
        let exported_iso = call(
            world,
            "hermes_cli.session_export_md:_iso_timestamp",
            Args::new([exported_at.clone()]),
        )
        .await?;
        let message_count = call(
            world,
            "hermes_cli.session_export_md:_message_count",
            Args::new([session.clone()]),
        )
        .await?;
        let fields = list({
            let mut all_1 = Vec::new();
            all_1.push(Val::tuple([text("session_id"), session_id.clone()]));
            all_1.push(Val::tuple([
                text("title"),
                world
                    .call(&session, "get", Args::new([text("title")]))
                    .await?,
            ]));
            all_1.push(Val::tuple([
                text("source"),
                world
                    .call(&session, "get", Args::new([text("source")]))
                    .await?,
            ]));
            all_1.push(Val::tuple([
                text("created_at"),
                call(
                    world,
                    "hermes_cli.session_export_md:_iso_timestamp",
                    Args::new([{
                        let first_2 = world
                            .call(&session, "get", Args::new([text("started_at")]))
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            world
                                .call(&session, "get", Args::new([text("created_at")]))
                                .await?
                        }
                    }]),
                )
                .await?,
            ]));
            all_1.push(Val::tuple([
                text("updated_at"),
                call(
                    world,
                    "hermes_cli.session_export_md:_iso_timestamp",
                    Args::new([{
                        let first_3 = world
                            .call(&session, "get", Args::new([text("last_active")]))
                            .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            world
                                .call(&session, "get", Args::new([text("updated_at")]))
                                .await?
                        }
                    }]),
                )
                .await?,
            ]));
            all_1.push(Val::tuple([
                text("ended_at"),
                call(
                    world,
                    "hermes_cli.session_export_md:_iso_timestamp",
                    Args::new([world
                        .call(&session, "get", Args::new([text("ended_at")]))
                        .await?]),
                )
                .await?,
            ]));
            all_1.push(Val::tuple([
                text("model"),
                world
                    .call(&session, "get", Args::new([text("model")]))
                    .await?,
            ]));
            all_1.push(Val::tuple([text("provider"), {
                let first_4 = world
                    .call(&session, "get", Args::new([text("billing_provider")]))
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    world
                        .call(&session, "get", Args::new([text("provider")]))
                        .await?
                }
            }]));
            all_1.push(Val::tuple([
                text("cwd"),
                world
                    .call(&session, "get", Args::new([text("cwd")]))
                    .await?,
            ]));
            all_1.push(Val::tuple([
                text("archived"),
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(&session, "get", Args::new([text("archived")]))
                        .await?]),
                )
                .await?,
            ]));
            all_1.push(Val::tuple([text("message_count"), message_count.clone()]));
            all_1.push(Val::tuple([text("tool_call_count"), {
                let first_5 = world
                    .call(&session, "get", Args::new([text("tool_call_count")]))
                    .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    Val::Int(0)
                }
            }]));
            all_1.extend(
                world
                    .items(&if world
                        .is_true(
                            &world
                                .call(&session, "get", Args::new([text("lineage_session_ids")]))
                                .await?,
                        )
                        .await?
                    {
                        list(vec![Val::tuple([
                            text("lineage_session_ids"),
                            item(world, &session, &text("lineage_session_ids")).await?,
                        ])])
                    } else {
                        list(vec![])
                    })
                    .await?,
            );
            all_1.push(Val::tuple([text("format"), fmt.clone()]));
            all_1.push(Val::tuple([text("exported_at"), exported_iso.clone()]));
            all_1.push(Val::tuple([
                text("exporter"),
                world
                    .look_up("hermes_cli.session_export_md:EXPORTER_VERSION")
                    .await?,
            ]));
            all_1
        });
        let parts = list({
            let mut all_6 = Vec::new();
            all_6.push(world.call(&text("\n"), "join", Args::new([list({ let mut all_7 = Vec::new();
all_7.push(text("---"));
all_7.extend(world.items(&world.iterator(&list({ let mut all_8 = Vec::new();
let mut each_9 = Each::of(world, &fields).await?;
while let Some(thing_10) = each_9.next(world).await? {
let [part_11, part_12] = unpack(world, &thing_10).await?;
let k = part_11;
let v = part_12;
all_8.push(call(world, "hermes_cli.session_export_md:_frontmatter_line", Args::new([k.clone(), v.clone()])).await?);
}
all_8 })).await?).await?);
all_7.push(text("---"));
all_7.push(text(""));
all_7 })])).await?);
            all_6.push({
                let mut shown_13 = String::new();
                shown_13.push_str("# ");
                shown_13 += &shown(
                    world,
                    &{
                        let first_14 = world
                            .call(&session, "get", Args::new([text("title")]))
                            .await?;
                        if world.is_true(&first_14).await? {
                            first_14
                        } else {
                            session_id.clone()
                        }
                    },
                    ' ',
                    "",
                )
                .await?;
                shown_13.push_str("\n");
                Val::from(shown_13)
            });
            all_6.push({
                let mut shown_15 = String::new();
                shown_15.push_str("Session ID: `");
                shown_15 += &shown(world, &session_id, ' ', "").await?;
                shown_15.push_str("`\n");
                Val::from(shown_15)
            });
            all_6.extend(
                world
                    .items(&if world
                        .is_true(
                            &world
                                .call(&session, "get", Args::new([text("source")]))
                                .await?,
                        )
                        .await?
                    {
                        list(vec![{
                            let mut shown_16 = String::new();
                            shown_16.push_str("Source: `");
                            shown_16 += &shown(
                                world,
                                &world
                                    .call(&session, "get", Args::new([text("source")]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_16.push_str("`\n");
                            Val::from(shown_16)
                        }])
                    } else {
                        list(vec![])
                    })
                    .await?,
            );
            all_6.extend(
                world
                    .items(&if world
                        .is_true(
                            &world
                                .call(&session, "get", Args::new([text("cwd")]))
                                .await?,
                        )
                        .await?
                    {
                        list(vec![{
                            let mut shown_17 = String::new();
                            shown_17.push_str("Working directory: `");
                            shown_17 += &shown(
                                world,
                                &world
                                    .call(&session, "get", Args::new([text("cwd")]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_17.push_str("`\n");
                            Val::from(shown_17)
                        }])
                    } else {
                        list(vec![])
                    })
                    .await?,
            );
            all_6.push(
                call(
                    world,
                    "hermes_cli.session_export_md:_render_messages",
                    Args::new([session.clone()]),
                )
                .await?,
            );
            all_6.push({
                let mut shown_18 = String::new();
                shown_18 += &shown(
                    world,
                    &world
                        .look_up("hermes_cli.session_export_md:_VERIFICATION_HEADING")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_18.push_str("\n");
                Val::from(shown_18)
            });
            all_6.push({
                let mut shown_19 = String::new();
                shown_19.push_str("- Session id: `");
                shown_19 += &shown(world, &session_id, ' ', "").await?;
                shown_19.push_str("`");
                Val::from(shown_19)
            });
            all_6.push({
                let mut shown_20 = String::new();
                shown_20.push_str("- Exported messages: `");
                shown_20 += &shown(world, &message_count, ' ', "").await?;
                shown_20.push_str("`");
                Val::from(shown_20)
            });
            all_6.push({
                let mut shown_21 = String::new();
                shown_21.push_str("- Source DB message count at export: `");
                shown_21 += &shown(
                    world,
                    &world
                        .call(
                            &session,
                            "get",
                            Args::new([text("message_count"), message_count.clone()]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_21.push_str("`");
                Val::from(shown_21)
            });
            all_6.push({
                let mut shown_22 = String::new();
                shown_22.push_str("- Exported at: `");
                shown_22 += &shown(world, &exported_iso, ' ', "").await?;
                shown_22.push_str("`");
                Val::from(shown_22)
            });
            all_6.push({
                let mut shown_23 = String::new();
                shown_23.push_str("- SHA256 of exported body: `");
                shown_23 += &shown(
                    world,
                    &world
                        .look_up("hermes_cli.session_export_md:_SHA_PLACEHOLDER")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_23.push_str("`");
                Val::from(shown_23)
            });
            all_6
        });
        op(
            world,
            Op::Add,
            &world
                .call(
                    &world
                        .call(&text("\n"), "join", Args::new([parts.clone()]))
                        .await?,
                    "rstrip",
                    Args::default(),
                )
                .await?,
            &text("\n"),
        )
        .await
    })
}

/// `hermes_cli.session_export_md:_check_fmt`
fn check_fmt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fmt = locals.take("fmt");
        if !contains(
            world,
            &set(world, vec![text("md"), text("qmd")]).await?,
            &fmt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("fmt must be 'md' or 'qmd'")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.session_export_md:render_session_markdown`
fn render_session_markdown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        let fmt = locals.take("fmt");
        let include_verification = locals.take("include_verification");
        call(
            world,
            "hermes_cli.session_export_md:_check_fmt",
            Args::new([fmt.clone()]),
        )
        .await?;
        let body = call(
            world,
            "hermes_cli.session_export_md:_export_body_without_hash",
            Args::new([session.clone()]).with("fmt", fmt.clone()).with(
                "exported_at",
                call(world, "time:time", Args::default()).await?,
            ),
        )
        .await?;
        if !world.is_true(&include_verification).await? {
            return op(world, Op::Add, &world.call(&item(world, &world.call(&body, "split", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("\n");
shown_1 += &shown(world, &world.look_up("hermes_cli.session_export_md:_VERIFICATION_HEADING").await?, ' ', "").await?;
shown_1.push_str("\n");
Val::from(shown_1) }, Val::Int(1)])).await?, &Val::Int(0)).await?, "rstrip", Args::default()).await?, &text("\n")).await;
        }
        let digest_body = world
            .call(
                &body,
                "replace",
                Args::new([
                    {
                        let mut shown_2 = String::new();
                        shown_2.push_str("`");
                        shown_2 += &shown(
                            world,
                            &world
                                .look_up("hermes_cli.session_export_md:_SHA_PLACEHOLDER")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_2.push_str("`");
                        Val::from(shown_2)
                    },
                    text("`pending`"),
                ]),
            )
            .await?;
        world
            .call(
                &body,
                "replace",
                Args::new([
                    world
                        .look_up("hermes_cli.session_export_md:_SHA_PLACEHOLDER")
                        .await?,
                    world
                        .call(
                            &call(
                                world,
                                "hashlib:sha256",
                                Args::new([world
                                    .call(&digest_body, "encode", Args::new([text("utf-8")]))
                                    .await?]),
                            )
                            .await?,
                            "hexdigest",
                            Args::default(),
                        )
                        .await?,
                ]),
            )
            .await
    })
}

/// `hermes_cli.session_export_md:safe_session_filename`
fn safe_session_filename(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        let fmt = locals.take("fmt");
        call(
            world,
            "hermes_cli.session_export_md:_check_fmt",
            Args::new([fmt.clone()]),
        )
        .await?;
        let title = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = world
                    .call(&session, "get", Args::new([text("title")]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("session")
                }
            }]),
        )
        .await?;
        let slug = {
            let first_2 = world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "re:sub",
                                Args::new([text("[^A-Za-z0-9._-]+"), text("-"), title.clone()]),
                            )
                            .await?,
                            "strip",
                            Args::new([text(".-_")]),
                        )
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                text("session")
            }
        };
        Ok({
            let mut shown_3 = String::new();
            shown_3 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.session_export_md:_session_id",
                    Args::new([session.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_3.push_str("-");
            shown_3 += &shown(
                world,
                &item(
                    world,
                    &slug,
                    &slice(world, Val::None, Val::Int(60), Val::None).await?,
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_3.push_str(".");
            shown_3 += &shown(world, &fmt, ' ', "").await?;
            Val::from(shown_3)
        })
    })
}

/// `hermes_cli.session_export_md:file_sha256`
fn file_sha256(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        world
            .call(
                &call(
                    world,
                    "hashlib:sha256",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "hermes_cli.session_export_md:Path",
                                Args::new([path.clone()]),
                            )
                            .await?,
                            "read_bytes",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
                "hexdigest",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.session_export_md:verify_export_file`
fn verify_export_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let session = locals.take("session");
        if !(world
            .is_true(
                &world
                    .call(
                        &call(
                            world,
                            "hermes_cli.session_export_md:Path",
                            Args::new([path.clone()]),
                        )
                        .await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::tuple([Val::Bool(false), text("file missing")]));
        }
        let text_ = world
            .call(
                &call(
                    world,
                    "hermes_cli.session_export_md:Path",
                    Args::new([path.clone()]),
                )
                .await?,
                "read_text",
                Args::default().with("encoding", text("utf-8-sig")),
            )
            .await?;
        let match_ = world
            .call(
                &world
                    .look_up("hermes_cli.session_export_md:_SHA_LINE_RE")
                    .await?,
                "search",
                Args::new([text_.clone()]),
            )
            .await?;
        if !world.is_true(&match_).await? {
            return Ok(Val::tuple([
                Val::Bool(false),
                text("sha256 marker missing"),
            ]));
        }
        let digest_body = world
            .call(
                &world
                    .look_up("hermes_cli.session_export_md:_SHA_LINE_RE")
                    .await?,
                "sub",
                Args::new([text("- SHA256 of exported body: `pending`"), text_.clone()]),
            )
            .await?;
        if !equal(
            world,
            &world
                .call(
                    &call(
                        world,
                        "hashlib:sha256",
                        Args::new([world
                            .call(&digest_body, "encode", Args::new([text("utf-8")]))
                            .await?]),
                    )
                    .await?,
                    "hexdigest",
                    Args::default(),
                )
                .await?,
            &world
                .call(&match_, "group", Args::new([Val::Int(1)]))
                .await?,
        )
        .await?
        {
            return Ok(Val::tuple([Val::Bool(false), text("sha256 mismatch")]));
        }
        if !contains(world, &text_, &{
            let mut shown_1 = String::new();
            shown_1.push_str("- Exported messages: `");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.session_export_md:_message_count",
                    Args::new([session.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("`");
            Val::from(shown_1)
        })
        .await?
        {
            return Ok(Val::tuple([
                Val::Bool(false),
                text("message count mismatch"),
            ]));
        }
        if !contains(world, &text_, &{
            let mut shown_2 = String::new();
            shown_2.push_str("- Session id: `");
            shown_2 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.session_export_md:_session_id",
                    Args::new([session.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str("`");
            Val::from(shown_2)
        })
        .await?
        {
            return Ok(Val::tuple([Val::Bool(false), text("session id mismatch")]));
        }
        Ok(Val::tuple([Val::Bool(true), text("ok")]))
    })
}

/// `hermes_cli.session_export_md:redact_session_data`
fn redact_session_data(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        let redact_sensitive_text =
            Shared::of(world.look_up("agent.redact:redact_sensitive_text").await?);
        let clean = Shared::of(Val::None);
        clean.set(world.closure(
            "hermes_cli.session_export_md:redact_session_data.<locals>._clean",
            &[],
            redact_session_data_clean,
            vec![Param {
                name: "value",
                kind: "",
                default: None,
            }],
            &[
                ("_clean", &clean),
                ("redact_sensitive_text", &redact_sensitive_text),
            ],
        ));
        world
            .call(&clean.get(), "__call__", Args::new([session.clone()]))
            .await
    })
}

/// `hermes_cli.session_export_md:redact_session_data.<locals>._clean`
fn redact_session_data_clean(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let clean = locals.shared("_clean");
        let redact_sensitive_text = locals.shared("redact_sensitive_text");
        if world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?
        {
            return world
                .call(
                    &redact_sensitive_text.get(),
                    "__call__",
                    Args::new([value.clone()]).with("force", Val::Bool(true)),
                )
                .await;
        }
        if world
            .is_instance(&value, &world.name("builtins:list")?)
            .await?
        {
            return Ok(list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &value).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let v = thing_3;
                    all_1.push(
                        world
                            .call(&clean.get(), "__call__", Args::new([v.clone()]))
                            .await?,
                    );
                }
                all_1
            }));
        }
        if world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?
        {
            let out = NewDict::default().done();
            let mut each_4 =
                Each::of(world, &world.call(&value, "items", Args::default()).await?).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let key = part_6;
                let item_ = part_7;
                let masked = if world
                    .is_instance(&key, &world.name("builtins:str")?)
                    .await?
                {
                    world
                        .call(&clean.get(), "__call__", Args::new([key.clone()]))
                        .await?
                } else {
                    key.clone()
                };
                let [part_8, part_9] =
                    unpack(world, &Val::tuple([masked.clone(), Val::Int(2)])).await?;
                let mut unique = part_8;
                let mut n = part_9;
                while contains(world, &out, &unique).await? {
                    let [part_11, part_12] = unpack(
                        world,
                        &Val::tuple([
                            {
                                let mut shown_10 = String::new();
                                shown_10 += &shown(world, &masked, ' ', "").await?;
                                shown_10.push_str("#");
                                shown_10 += &shown(world, &n, ' ', "").await?;
                                Val::from(shown_10)
                            },
                            op(world, Op::Add, &n, &Val::Int(1)).await?,
                        ]),
                    )
                    .await?;
                    unique = part_11;
                    n = part_12;
                }
                put_item(
                    world,
                    &out,
                    &unique,
                    world
                        .call(&clean.get(), "__call__", Args::new([item_.clone()]))
                        .await?,
                )
                .await?;
            }
            return Ok(out.clone());
        }
        Ok(value.clone())
    })
}

/// `hermes_cli.session_export_md:_export_dir`
fn export_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let output_dir = locals.take("output_dir");
        let out_dir = world
            .call(
                &call(
                    world,
                    "hermes_cli.session_export_md:Path",
                    Args::new([output_dir.clone()]),
                )
                .await?,
                "expanduser",
                Args::default(),
            )
            .await?;
        world
            .call(
                &out_dir,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        Ok(out_dir.clone())
    })
}

/// `hermes_cli.session_export_md:write_session_markdown`
fn write_session_markdown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        let output_dir = locals.take("output_dir");
        let fmt = locals.take("fmt");
        let force = locals.take("force");
        let path = op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.session_export_md:_export_dir",
                Args::new([output_dir.clone()]),
            )
            .await?,
            &call(
                world,
                "hermes_cli.session_export_md:safe_session_filename",
                Args::new([session.clone()]).with("fmt", fmt.clone()),
            )
            .await?,
        )
        .await?;
        if world
            .is_true(&world.call(&path, "exists", Args::default()).await?)
            .await?
            && !world.is_true(&force).await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:FileExistsError",
                    Args::new([call(world, "builtins:str", Args::new([path.clone()])).await?]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &path,
                "write_text",
                Args::new([call(
                    world,
                    "hermes_cli.session_export_md:render_session_markdown",
                    Args::new([session.clone()]).with("fmt", fmt.clone()),
                )
                .await?])
                .with("encoding", text("utf-8")),
            )
            .await?;
        Ok(path.clone())
    })
}

/// `hermes_cli.session_export_md:append_manifest_entry`
fn append_manifest_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let output_dir = locals.take("output_dir");
        let session = locals.take("session");
        let path = locals.take("path");
        let fmt = locals.take("fmt");
        let entry = {
            let new_1 = NewDict::default();
            new_1.put(
                text("session_id"),
                call(
                    world,
                    "hermes_cli.session_export_md:_session_id",
                    Args::new([session.clone()]),
                )
                .await?,
            );
            new_1.put(text("lineage_session_ids"), {
                let first_2 = world
                    .call(&session, "get", Args::new([text("lineage_session_ids")]))
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    list(vec![
                        call(
                            world,
                            "hermes_cli.session_export_md:_session_id",
                            Args::new([session.clone()]),
                        )
                        .await?,
                    ])
                }
            });
            new_1.put(
                text("path"),
                call(
                    world,
                    "builtins:str",
                    Args::new([call(
                        world,
                        "hermes_cli.session_export_md:Path",
                        Args::new([path.clone()]),
                    )
                    .await?]),
                )
                .await?,
            );
            new_1.put(text("format"), fmt.clone());
            new_1.put(
                text("message_count"),
                call(
                    world,
                    "hermes_cli.session_export_md:_message_count",
                    Args::new([session.clone()]),
                )
                .await?,
            );
            new_1.put(
                text("sha256"),
                call(
                    world,
                    "hermes_cli.session_export_md:file_sha256",
                    Args::new([path.clone()]),
                )
                .await?,
            );
            new_1.put(
                text("exported_at"),
                call(world, "time:time", Args::default()).await?,
            );
            new_1.done()
        };
        let manifest = op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.session_export_md:_export_dir",
                Args::new([output_dir.clone()]),
            )
            .await?,
            &text("manifest.jsonl"),
        )
        .await?;
        let scope_3 = world
            .call(
                &manifest,
                "open",
                Args::new([text("a")]).with("encoding", text("utf-8")),
            )
            .await?;
        let entered_5 = enter(world, &scope_3).await?;
        let done_4 = block(async {
            let fh = entered_5;
            world
                .call(
                    &fh,
                    "write",
                    Args::new([op(
                        world,
                        Op::Add,
                        &call(
                            world,
                            "json:dumps",
                            Args::new([entry.clone()])
                                .with("ensure_ascii", Val::Bool(false))
                                .with("sort_keys", Val::Bool(true)),
                        )
                        .await?,
                        &text("\n"),
                    )
                    .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(manifest.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.session_export_md:_iso_timestamp", iso_timestamp),
    code!(
        "hermes_cli.session_export_md:_frontmatter_line",
        frontmatter_line
    ),
    code!("hermes_cli.session_export_md:_json_block", json_block),
    code!(
        "hermes_cli.session_export_md:_message_heading",
        message_heading
    ),
    code!("hermes_cli.session_export_md:_session_id", session_id),
    code!("hermes_cli.session_export_md:_segments", segments),
    code!("hermes_cli.session_export_md:_message_count", message_count),
    code!(
        "hermes_cli.session_export_md:_render_messages",
        render_messages
    ),
    code!(
        "hermes_cli.session_export_md:_export_body_without_hash",
        export_body_without_hash
    ),
    code!("hermes_cli.session_export_md:_check_fmt", check_fmt),
    code!(
        "hermes_cli.session_export_md:render_session_markdown",
        render_session_markdown
    ),
    code!(
        "hermes_cli.session_export_md:safe_session_filename",
        safe_session_filename
    ),
    code!("hermes_cli.session_export_md:file_sha256", file_sha256),
    code!(
        "hermes_cli.session_export_md:verify_export_file",
        verify_export_file
    ),
    code!(
        "hermes_cli.session_export_md:redact_session_data",
        redact_session_data
    ),
    code!("hermes_cli.session_export_md:_export_dir", export_dir),
    code!(
        "hermes_cli.session_export_md:write_session_markdown",
        write_session_markdown
    ),
    code!(
        "hermes_cli.session_export_md:append_manifest_entry",
        append_manifest_entry
    ),
];
