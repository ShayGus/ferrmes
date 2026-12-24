//! `hermes_cli.session_listing` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.session_listing:show_subagent_sessions`
fn show_subagent_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.take("hermes_home");
        let load_config_readonly = world
            .look_up("hermes_cli.config:load_config_readonly")
            .await?;
        let reset_hermes_home_override = world
            .look_up("hermes_constants:reset_hermes_home_override")
            .await?;
        let set_hermes_home_override = world
            .look_up("hermes_constants:set_hermes_home_override")
            .await?;
        let token = world
            .call(
                &set_hermes_home_override,
                "__call__",
                Args::new([call(world, "builtins:str", Args::new([hermes_home.clone()])).await?]),
            )
            .await?;
        let mut sessions_cfg = Val::None;
        let mut done_1 = block(async {
            sessions_cfg = {
                let first_2 = world
                    .call(
                        &world
                            .call(&load_config_readonly, "__call__", Args::default())
                            .await?,
                        "get",
                        Args::new([text("sessions")]),
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    NewDict::default().done()
                }
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        let end_4 = block(async {
            world
                .call(
                    &reset_hermes_home_override,
                    "__call__",
                    Args::new([token.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_4 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok({
            let first_5 = Val::Bool(
                world
                    .is_instance(&sessions_cfg, &world.name("builtins:dict")?)
                    .await?,
            );
            if world.is_true(&first_5).await? {
                call(
                    world,
                    "hermes_cli.session_listing:is_truthy_value",
                    Args::new([world
                        .call(&sessions_cfg, "get", Args::new([text("show_subagents")]))
                        .await?]),
                )
                .await?
            } else {
                first_5
            }
        })
    })
}

/// `hermes_cli.session_listing:subagent_listing_scope`
fn subagent_listing_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.take("hermes_home");
        let source = locals.take("source");
        let sources = locals.take("sources");
        let exclude_sources = locals.take("exclude_sources");
        let excluded = call(
            world,
            "builtins:list",
            Args::new([{
                let first_1 = exclude_sources.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    list(vec![])
                }
            }]),
        )
        .await?;
        if world.is_true(&source).await?
            || world.is_true(&sources).await?
            || (world.is_true(&excluded).await?
                && (!contains(
                    world,
                    &excluded,
                    &world
                        .look_up("hermes_cli.session_listing:SUBAGENT_SOURCE")
                        .await?,
                )
                .await?))
        {
            return Ok(Val::tuple([Val::Bool(false), exclude_sources.clone()]));
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.session_listing:show_subagent_sessions",
                    Args::new([hermes_home.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::tuple([Val::Bool(false), exclude_sources.clone()]));
        }
        Ok(Val::tuple([Val::Bool(true), {
            let first_2 = list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &excluded).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let s = thing_5;
                    if !(!equal(
                        world,
                        &s,
                        &world
                            .look_up("hermes_cli.session_listing:SUBAGENT_SOURCE")
                            .await?,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_3.push(s.clone());
                }
                all_3
            });
            if world.is_true(&first_2).await? {
                first_2
            } else {
                Val::None
            }
        }]))
    })
}

/// `hermes_cli.session_listing:parse_session_listing_parts`
fn parse_session_listing_parts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parts = locals.take("parts");
        let flags = {
            let new_1 = NewDict::default();
            new_1.put(text("all"), Val::Bool(false));
            new_1.put(text("full"), Val::Bool(false));
            new_1.done()
        };
        let target_parts = list(vec![]);
        let mut each_2 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([parts.clone()])).await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let i = part_4;
            let part = part_5;
            let lower = world
                .call(
                    &world.call(&part, "strip", Args::default()).await?,
                    "lower",
                    Args::default(),
                )
                .await?;
            if !world.is_true(&target_parts).await? {
                if contains(
                    world,
                    &world
                        .look_up("hermes_cli.session_listing:_LIST_WORDS")
                        .await?,
                    &lower,
                )
                .await?
                {
                    continue;
                }
                if contains(
                    world,
                    &set(
                        world,
                        vec![text("all"), text("--all"), text("full"), text("--full")],
                    )
                    .await?,
                    &lower,
                )
                .await?
                {
                    let new_6 = Val::Bool(true);
                    put_item(
                        world,
                        &flags,
                        &world.call(&lower, "lstrip", Args::new([text("-")])).await?,
                        new_6,
                    )
                    .await?;
                    continue;
                }
                if contains(
                    world,
                    &world
                        .look_up("hermes_cli.session_listing:_SEARCH_WORDS")
                        .await?,
                    &lower,
                )
                .await?
                {
                    return Ok(Val::tuple([
                        item(world, &flags, &text("all")).await?,
                        item(world, &flags, &text("full")).await?,
                        text(""),
                        world
                            .call(
                                &world
                                    .call(
                                        &text(" "),
                                        "join",
                                        Args::new([item(
                                            world,
                                            &parts,
                                            &slice(
                                                world,
                                                op(world, Op::Add, &i, &Val::Int(1)).await?,
                                                Val::None,
                                                Val::None,
                                            )
                                            .await?,
                                        )
                                        .await?]),
                                    )
                                    .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    ]));
                }
            }
            world
                .call(&target_parts, "append", Args::new([part.clone()]))
                .await?;
        }
        Ok(Val::tuple([
            item(world, &flags, &text("all")).await?,
            item(world, &flags, &text("full")).await?,
            world
                .call(
                    &world
                        .call(&text(" "), "join", Args::new([target_parts.clone()]))
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?,
            Val::None,
        ]))
    })
}

/// `hermes_cli.session_listing:query_session_listing`
fn query_session_listing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_db = locals.take("session_db");
        let source = locals.take("source");
        let session_key = locals.take("session_key");
        let current_session_id = locals.take("current_session_id");
        let include_current_session = locals.take("include_current_session");
        let include_all_sources = locals.take("include_all_sources");
        let include_unnamed = locals.take("include_unnamed");
        let search_query = locals.take("search_query");
        let limit = locals.take("limit");
        let exclude_sources = locals.take("exclude_sources");
        let persistence = locals.take("persistence");
        let order_by_last_active = locals.take("order_by_last_active");
        let search = world
            .call(
                &{
                    let first_1 = search_query.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        let mut rows = Val::None;
        if !persistence.is_none() {
            let sessionorder = world
                .look_up("persistence.conversation.sessions:SessionOrder")
                .await?;
            let sessionquery = world
                .look_up("persistence.conversation.sessions:SessionQuery")
                .await?;
            let sessionwindow = world
                .look_up("persistence.conversation.sessions:SessionWindow")
                .await?;
            let scoped = if world.is_true(&include_all_sources).await? {
                Val::None
            } else {
                source.clone()
            };
            let entries = world
                .call(
                    &world.get(&persistence, "sessions").await?,
                    "list_sessions",
                    Args::new([
                        world
                            .call(
                                &sessionquery,
                                "__call__",
                                Args::default()
                                    .with(
                                        "sources",
                                        if world.is_true(&scoped).await? {
                                            Val::tuple([scoped.clone()])
                                        } else {
                                            Val::None
                                        },
                                    )
                                    .with("session_key", session_key.clone())
                                    .with(
                                        "exclude_sources",
                                        call(
                                            world,
                                            "builtins:tuple",
                                            Args::new([{
                                                let first_2 = exclude_sources.clone();
                                                if world.is_true(&first_2).await? {
                                                    first_2
                                                } else {
                                                    Val::tuple([])
                                                }
                                            }]),
                                        )
                                        .await?,
                                    )
                                    .with("search_text", {
                                        let first_3 = search.clone();
                                        if world.is_true(&first_3).await? {
                                            first_3
                                        } else {
                                            Val::None
                                        }
                                    })
                                    .with(
                                        "order",
                                        if world.is_true(&search).await?
                                            || world.is_true(&order_by_last_active).await?
                                        {
                                            world.get(&sessionorder, "LAST_ACTIVE").await?
                                        } else {
                                            world.get(&sessionorder, "STARTED_AT").await?
                                        },
                                    ),
                            )
                            .await?,
                        world
                            .call(
                                &sessionwindow,
                                "__call__",
                                Args::default().with(
                                    "limit",
                                    call(
                                        world,
                                        "builtins:max",
                                        Args::new([
                                            op(world, Op::Mul, &limit, &Val::Int(4)).await?,
                                            limit.clone(),
                                        ]),
                                    )
                                    .await?,
                                ),
                            )
                            .await?,
                    ]),
                )
                .await?;
            rows = list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &entries).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let entry = thing_6;
                    all_4.push(world.call(&entry, "as_list_row", Args::default()).await?);
                }
                all_4
            });
        } else {
            rows = world
                .call(
                    &session_db,
                    "list_sessions_rich",
                    Args::default()
                        .with(
                            "source",
                            if world.is_true(&include_all_sources).await? {
                                Val::None
                            } else {
                                source.clone()
                            },
                        )
                        .with("session_key", session_key.clone())
                        .with("exclude_sources", exclude_sources.clone())
                        .with(
                            "limit",
                            call(
                                world,
                                "builtins:max",
                                Args::new([
                                    op(world, Op::Mul, &limit, &Val::Int(4)).await?,
                                    limit.clone(),
                                ]),
                            )
                            .await?,
                        )
                        .with("search_query", {
                            let first_7 = search.clone();
                            if world.is_true(&first_7).await? {
                                first_7
                            } else {
                                Val::None
                            }
                        })
                        .with("order_by_last_active", {
                            let first_8 =
                                call(world, "builtins:bool", Args::new([search.clone()])).await?;
                            if world.is_true(&first_8).await? {
                                first_8
                            } else {
                                order_by_last_active.clone()
                            }
                        }),
                )
                .await?;
        }
        let result = list(vec![]);
        let mut each_9 = Each::of(world, &rows).await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let row = thing_10;
            let is_current = call(
                world,
                "builtins:bool",
                Args::new([{
                    let first_11 = current_session_id.clone();
                    if world.is_true(&first_11).await? {
                        Val::Bool(
                            equal(
                                world,
                                &world.call(&row, "get", Args::new([text("id")])).await?,
                                &current_session_id,
                            )
                            .await?,
                        )
                    } else {
                        first_11
                    }
                }]),
            )
            .await?;
            if (world.is_true(&is_current).await?
                && !world.is_true(&include_current_session).await?)
                || (!world.is_true(&include_unnamed).await?
                    && !(world
                        .is_true(&world.call(&row, "get", Args::new([text("title")])).await?)
                        .await?)
                    && !world.is_true(&search).await?
                    && !world.is_true(&is_current).await?)
            {
                continue;
            }
            world
                .call(
                    &result,
                    "append",
                    Args::new([if world.is_true(&is_current).await? {
                        {
                            let new_12 = NewDict::default();
                            new_12.all(&row, world).await?;
                            new_12.put(text("is_current_session"), Val::Bool(true));
                            new_12.done()
                        }
                    } else {
                        row.clone()
                    }]),
                )
                .await?;
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([result.clone()])).await?,
                &limit,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                break;
            }
        }
        Ok(result.clone())
    })
}

/// `hermes_cli.session_listing:format_gateway_session_listing`
fn format_gateway_session_listing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let include_source = locals.take("include_source");
        let title = locals.take("title");
        let notice = locals.take("notice");
        let resume_command = locals.take("resume_command");
        if !world.is_true(&rows).await? {
            return world
                .call(
                    &text("\n"),
                    "join",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        all_1.push(
                            call(
                                world,
                                "hermes_cli.session_listing:t",
                                Args::new([text("gateway.sessions.listing_empty")]),
                            )
                            .await?,
                        );
                        all_1.extend(
                            world
                                .items(&if world.is_true(&notice).await? {
                                    list(vec![notice.clone()])
                                } else {
                                    list(vec![])
                                })
                                .await?,
                        );
                        all_1
                    })]),
                )
                .await;
        }
        let lines = list(vec![
            {
                let mut shown_2 = String::new();
                shown_2.push_str("📋 **");
                shown_2 += &shown(world, &title, ' ', "").await?;
                shown_2.push_str("**");
                Val::from(shown_2)
            },
            text(""),
        ]);
        let mut numbered = Val::Int(0);
        let mut each_3 = Each::of(world, &rows).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let row = thing_4;
            let current = call(
                world,
                "builtins:bool",
                Args::new([world
                    .call(&row, "get", Args::new([text("is_current_session")]))
                    .await?]),
            )
            .await?;
            numbered = change(
                world,
                Op::Add,
                &numbered,
                &Val::Bool(!world.is_true(&current).await?),
            )
            .await?;
            let marker = if world.is_true(&current).await? {
                text("•")
            } else {
                {
                    let mut shown_5 = String::new();
                    shown_5 += &shown(world, &numbered, ' ', "").await?;
                    shown_5.push_str(".");
                    Val::from(shown_5)
                }
            };
            let current_part = if world.is_true(&current).await? {
                {
                    let mut shown_6 = String::new();
                    shown_6.push_str(" ");
                    shown_6 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.session_listing:t",
                            Args::new([text("gateway.sessions.listing_current")]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_6)
                }
            } else {
                text("")
            };
            let preview = item(
                world,
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_7 = world
                            .call(&row, "get", Args::new([text("preview")]))
                            .await?;
                        if world.is_true(&first_7).await? {
                            first_7
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                &slice(world, Val::None, Val::Int(40), Val::None).await?,
            )
            .await?;
            let source = call(
                world,
                "builtins:str",
                Args::new([{
                    let first_8 = world.call(&row, "get", Args::new([text("source")])).await?;
                    if world.is_true(&first_8).await? {
                        first_8
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
            let source_part =
                if world.is_true(&include_source).await? && world.is_true(&source).await? {
                    {
                        let mut shown_9 = String::new();
                        shown_9.push_str(" `");
                        shown_9 += &shown(world, &source, ' ', "").await?;
                        shown_9.push_str("`");
                        Val::from(shown_9)
                    }
                } else {
                    text("")
                };
            let preview_part = if world.is_true(&preview).await? {
                {
                    let mut shown_10 = String::new();
                    shown_10.push_str(" — _");
                    shown_10 += &shown(world, &preview, ' ', "").await?;
                    shown_10.push_str("_");
                    Val::from(shown_10)
                }
            } else {
                text("")
            };
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_11 = String::new();
                        shown_11 += &shown(world, &marker, ' ', "").await?;
                        shown_11.push_str(" **");
                        shown_11 += &shown(
                            world,
                            &{
                                let first_12 =
                                    world.call(&row, "get", Args::new([text("title")])).await?;
                                if world.is_true(&first_12).await? {
                                    first_12
                                } else {
                                    text("—")
                                }
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        shown_11.push_str("**");
                        shown_11 += &shown(world, &current_part, ' ', "").await?;
                        shown_11 += &shown(world, &source_part, ' ', "").await?;
                        shown_11.push_str(" — `");
                        shown_11 += &shown(
                            world,
                            &{
                                let first_13 =
                                    world.call(&row, "get", Args::new([text("id")])).await?;
                                if world.is_true(&first_13).await? {
                                    first_13
                                } else {
                                    text("")
                                }
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        shown_11.push_str("`");
                        shown_11 += &shown(world, &preview_part, ' ', "").await?;
                        Val::from(shown_11)
                    }]),
                )
                .await?;
        }
        world
            .call(
                &text("\n"),
                "join",
                Args::new([list({
                    let mut all_14 = Vec::new();
                    all_14.extend(world.items(&lines).await?);
                    all_14.push(text(""));
                    all_14.extend(
                        world
                            .items(&if world.is_true(&notice).await? {
                                list(vec![notice.clone()])
                            } else {
                                list(vec![])
                            })
                            .await?,
                    );
                    all_14.push(if world.is_true(&resume_command).await? {
                        call(
                            world,
                            "hermes_cli.session_listing:t",
                            Args::new([text("gateway.sessions.listing_footer_pick")])
                                .with("command", resume_command.clone()),
                        )
                        .await?
                    } else {
                        call(
                            world,
                            "hermes_cli.session_listing:t",
                            Args::new([text("gateway.sessions.listing_footer_ids")]),
                        )
                        .await?
                    });
                    all_14.push(
                        call(
                            world,
                            "hermes_cli.session_listing:t",
                            Args::new([text("gateway.sessions.listing_footer_more")]),
                        )
                        .await?,
                    );
                    all_14
                })]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.session_listing:show_subagent_sessions",
        show_subagent_sessions
    ),
    code!(
        "hermes_cli.session_listing:subagent_listing_scope",
        subagent_listing_scope
    ),
    code!(
        "hermes_cli.session_listing:parse_session_listing_parts",
        parse_session_listing_parts
    ),
    code!(
        "hermes_cli.session_listing:query_session_listing",
        query_session_listing
    ),
    code!(
        "hermes_cli.session_listing:format_gateway_session_listing",
        format_gateway_session_listing
    ),
];
