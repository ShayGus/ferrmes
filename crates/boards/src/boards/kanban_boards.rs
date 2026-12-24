//! `hermes_cli.kanban_boards` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_boards:_dispatch_boards`
fn dispatch_boards(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let sub = {
            let first_1 = call(
                world,
                "builtins:getattr",
                Args::new([args_.clone(), text("boards_action"), Val::None]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("list")
            }
        };
        let handler = world
            .call(
                &world
                    .look_up("hermes_cli.kanban_boards:_BOARD_HANDLERS")
                    .await?,
                "get",
                Args::new([sub.clone()]),
            )
            .await?;
        if handler.is_none() {
            return call(
                world,
                "hermes_cli.kanban_boards:_err",
                Args::new([
                    {
                        let mut shown_2 = String::new();
                        shown_2.push_str("kanban boards: unknown action ");
                        shown_2 += &shown(world, &sub, 'r', "").await?;
                        Val::from(shown_2)
                    },
                    Val::Int(2),
                ]),
            )
            .await;
        }
        world
            .call(&handler, "__call__", Args::new([args_.clone()]))
            .await
    })
}

/// `hermes_cli.kanban_boards:_board_task_counts`
fn board_task_counts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let mut done_1 = block(async {
            if !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &world.look_up("hermes_cli.kanban_boards:kb").await?,
                                    "kanban_db_path",
                                    Args::default().with("board", slug.clone()),
                                )
                                .await?,
                            "exists",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(NewDict::default().done()));
            }
            let mut rows = Val::None;
            let scope_2 = world
                .call(
                    &world.look_up("hermes_cli.kanban_boards:kbc").await?,
                    "connect_closing",
                    Args::default().with("board", slug.clone()),
                )
                .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let conn = entered_4;
                rows = world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([text(
                                    "SELECT status, COUNT(*) AS n FROM tasks GROUP BY status",
                                )]),
                            )
                            .await?,
                        "fetchall",
                        Args::default(),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            return Ok(Flow::Return({
                let new_5 = NewDict::default();
                let mut each_6 = Each::of(world, &rows).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let r = thing_7;
                    new_5.put(
                        item(world, &r, &text("status")).await?,
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &r, &text("n")).await?]),
                        )
                        .await?,
                    );
                }
                new_5.done()
            }));
        })
        .await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(NewDict::default().done()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_boards:_board_slug_arg`
fn board_slug_arg(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let cmd = locals.take("cmd");
        let must_exist = locals.take("must_exist");
        let mut normed = Val::None;
        let mut done_1 = block(async {
            normed = world
                .call(
                    &world.look_up("hermes_cli.kanban_boards:kb").await?,
                    "_normalize_board_slug",
                    Args::new([world.get(&args_, "slug").await?]),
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
                    return Ok(Flow::Return(Val::tuple([
                        Val::None,
                        call(
                            world,
                            "hermes_cli.kanban_boards:_err",
                            Args::new([
                                {
                                    let mut shown_3 = String::new();
                                    shown_3.push_str("kanban boards ");
                                    shown_3 += &shown(world, &cmd, ' ', "").await?;
                                    shown_3.push_str(": ");
                                    shown_3 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_3)
                                },
                                Val::Int(2),
                            ]),
                        )
                        .await?,
                    ])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&must_exist).await? {
            if !world.is_true(&normed).await?
                || !(world
                    .is_true(
                        &world
                            .call(
                                &world.look_up("hermes_cli.kanban_boards:kb").await?,
                                "board_exists",
                                Args::new([normed.clone()]),
                            )
                            .await?,
                    )
                    .await?)
            {
                return Ok(Val::tuple([
                    Val::None,
                    call(
                        world,
                        "hermes_cli.kanban_boards:_err",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("kanban boards ");
                            shown_4 += &shown(world, &cmd, ' ', "").await?;
                            shown_4.push_str(": board ");
                            shown_4 +=
                                &shown(world, &world.get(&args_, "slug").await?, 'r', "").await?;
                            shown_4.push_str(" does not exist");
                            Val::from(shown_4)
                        }]),
                    )
                    .await?,
                ]));
            }
        } else if !world.is_true(&normed).await? {
            return Ok(Val::tuple([
                Val::None,
                call(
                    world,
                    "hermes_cli.kanban_boards:_err",
                    Args::new([
                        {
                            let mut shown_5 = String::new();
                            shown_5.push_str("kanban boards ");
                            shown_5 += &shown(world, &cmd, ' ', "").await?;
                            shown_5.push_str(": slug is required");
                            Val::from(shown_5)
                        },
                        Val::Int(2),
                    ]),
                )
                .await?,
            ]));
        }
        Ok(Val::tuple([normed.clone(), Val::Int(0)]))
    })
}

/// `hermes_cli.kanban_boards:_cmd_boards_list`
fn cmd_boards_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let boards = world
            .call(
                &world.look_up("hermes_cli.kanban_boards:kb").await?,
                "list_boards",
                Args::default().with(
                    "include_archived",
                    call(
                        world,
                        "builtins:bool",
                        Args::new([call(
                            world,
                            "builtins:getattr",
                            Args::new([args_.clone(), text("all"), Val::Bool(false)]),
                        )
                        .await?]),
                    )
                    .await?,
                ),
            )
            .await?;
        let current = world
            .call(
                &world.look_up("hermes_cli.kanban_boards:kb").await?,
                "get_current_board",
                Args::default(),
            )
            .await?;
        let mut b = Val::None;
        let mut each_1 = Each::of(world, &boards).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            b = thing_2;
            put_item(
                world,
                &b,
                &text("is_current"),
                Val::Bool(equal(world, &item(world, &b, &text("slug")).await?, &current).await?),
            )
            .await?;
            put_item(
                world,
                &b,
                &text("counts"),
                call(
                    world,
                    "hermes_cli.kanban_boards:_board_task_counts",
                    Args::new([item(world, &b, &text("slug")).await?]),
                )
                .await?,
            )
            .await?;
            put_item(
                world,
                &b,
                &text("total"),
                call(
                    world,
                    "builtins:sum",
                    Args::new([world
                        .call(
                            &item(world, &b, &text("counts")).await?,
                            "values",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            )
            .await?;
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_boards:_json_out",
                    Args::new([args_.clone(), boards.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Int(0));
        }
        if !world.is_true(&boards).await? {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "(no boards — create one with `hermes kanban boards create <slug>`)",
                )]),
            )
            .await?;
            return Ok(Val::Int(0));
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_3 = String::new();
                shown_3 += &shown(world, &text(""), ' ', "2s").await?;
                shown_3.push_str("  ");
                shown_3 += &shown(world, &text("SLUG"), ' ', "24s").await?;
                shown_3.push_str("  ");
                shown_3 += &shown(world, &text("NAME"), ' ', "28s").await?;
                shown_3.push_str("  COUNTS");
                Val::from(shown_3)
            }]),
        )
        .await?;
        let mut each_4 = Each::of(world, &boards).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            b = thing_5;
            let marker = if world
                .is_true(&item(world, &b, &text("is_current")).await?)
                .await?
            {
                text("●")
            } else {
                text(" ")
            };
            let name = op(
                world,
                Op::Add,
                &{
                    let first_6 = world.call(&b, "get", Args::new([text("name")])).await?;
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        text("")
                    }
                },
                &if world
                    .is_true(&world.call(&b, "get", Args::new([text("archived")])).await?)
                    .await?
                {
                    text(" [archived]")
                } else {
                    text("")
                },
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_7 = String::new();
                    shown_7 += &shown(world, &marker, ' ', "2s").await?;
                    shown_7.push_str("  ");
                    shown_7 +=
                        &shown(world, &item(world, &b, &text("slug")).await?, ' ', "24s").await?;
                    shown_7.push_str("  ");
                    shown_7 += &shown(world, &name, ' ', "28s").await?;
                    shown_7.push_str("  ");
                    shown_7 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.kanban_boards:_fmt_counts",
                            Args::new([
                                {
                                    let first_8 = item(world, &b, &text("counts")).await?;
                                    if world.is_true(&first_8).await? {
                                        first_8
                                    } else {
                                        NewDict::default().done()
                                    }
                                },
                                text("(empty)"),
                            ]),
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
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_9 = String::new();
                shown_9.push_str("\nCurrent board: ");
                shown_9 += &shown(world, &current, ' ', "").await?;
                Val::from(shown_9)
            }]),
        )
        .await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([boards.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "Switch boards with `hermes kanban boards switch <slug>`.",
                )]),
            )
            .await?;
        }
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban_boards:_cmd_boards_create`
fn cmd_boards_create(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_boards:_board_slug_arg",
                Args::new([args_.clone(), text("create")]).with("must_exist", Val::Bool(false)),
            )
            .await?,
        )
        .await?;
        let normed = part_1;
        let rc = part_2;
        if world.is_true(&rc).await? {
            return Ok(rc.clone());
        }
        let already = {
            let first_3 = world
                .call(
                    &world.look_up("hermes_cli.kanban_boards:kb").await?,
                    "board_exists",
                    Args::new([normed.clone()]),
                )
                .await?;
            if world.is_true(&first_3).await? {
                Val::Bool(
                    !equal(
                        world,
                        &normed,
                        &world
                            .get(
                                &world.look_up("hermes_cli.kanban_boards:kb").await?,
                                "DEFAULT_BOARD",
                            )
                            .await?,
                    )
                    .await?,
                )
            } else {
                first_3
            }
        };
        let meta = world
            .call(
                &world.look_up("hermes_cli.kanban_boards:kb").await?,
                "create_board",
                Args::new([normed.clone()])
                    .with("name", world.get(&args_, "name").await?)
                    .with("description", world.get(&args_, "description").await?)
                    .with("icon", world.get(&args_, "icon").await?)
                    .with("color", world.get(&args_, "color").await?)
                    .with(
                        "default_workdir",
                        world.get(&args_, "default_workdir").await?,
                    ),
            )
            .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_4 = String::new();
                shown_4.push_str("Board ");
                shown_4 +=
                    &shown(world, &item(world, &meta, &text("slug")).await?, 'r', "").await?;
                shown_4.push_str(" ");
                shown_4 += &shown(
                    world,
                    &if world.is_true(&already).await? {
                        text("already exists")
                    } else {
                        text("created")
                    },
                    ' ',
                    "",
                )
                .await?;
                shown_4.push_str(".\n  Display name: ");
                shown_4 += &shown(
                    world,
                    &world
                        .call(&meta, "get", Args::new([text("name"), text("")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_4.push_str("\n  DB path:      ");
                shown_4 +=
                    &shown(world, &item(world, &meta, &text("db_path")).await?, ' ', "").await?;
                Val::from(shown_4)
            }]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("switch"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            world
                .call(
                    &world.look_up("hermes_cli.kanban_boards:kb").await?,
                    "set_current_board",
                    Args::new([item(world, &meta, &text("slug")).await?]),
                )
                .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_5 = String::new();
                    shown_5.push_str("  Switched to ");
                    shown_5 +=
                        &shown(world, &item(world, &meta, &text("slug")).await?, 'r', "").await?;
                    shown_5.push_str(".");
                    Val::from(shown_5)
                }]),
            )
            .await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_6 = String::new();
                    shown_6.push_str("  Use `hermes kanban boards switch ");
                    shown_6 +=
                        &shown(world, &item(world, &meta, &text("slug")).await?, ' ', "").await?;
                    shown_6.push_str("` to make it current.");
                    Val::from(shown_6)
                }]),
            )
            .await?;
        }
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban_boards:_cmd_boards_rm`
fn cmd_boards_rm(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let force_delete = {
            let first_1 = call(
                world,
                "builtins:getattr",
                Args::new([args_.clone(), text("delete"), Val::Bool(false)]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Bool(
                    equal(
                        world,
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([args_.clone(), text("boards_action"), text("")]),
                        )
                        .await?,
                        &text("delete"),
                    )
                    .await?,
                )
            }
        };
        let mut res = Val::None;
        let mut done_2 = block(async {
            res = world
                .call(
                    &world.look_up("hermes_cli.kanban_boards:kb").await?,
                    "remove_board",
                    Args::new([world.get(&args_, "slug").await?])
                        .with("archive", Val::Bool(!world.is_true(&force_delete).await?)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:ValueError")?).await? {
                let exc = Val::from(error_3.clone());
                done_2 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.kanban_boards:_err",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4.push_str("kanban boards rm: ");
                                shown_4 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_4)
                            }]),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if equal(
            world,
            &item(world, &res, &text("action")).await?,
            &text("archived"),
        )
        .await?
        {
            call(world, "builtins:print", Args::new([{ let mut shown_5 = String::new();
shown_5.push_str("Board ");
shown_5 += &shown(world, &item(world, &res, &text("slug")).await?, 'r', "").await?;
shown_5.push_str(" archived → ");
shown_5 += &shown(world, &item(world, &res, &text("new_path")).await?, ' ', "").await?;
shown_5.push_str("\nRecover by moving the directory back to <root>/kanban/boards/<slug>/ and deleting the archived tombstone board.json left in its place.");
Val::from(shown_5) }])).await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_6 = String::new();
                    shown_6.push_str("Board ");
                    shown_6 +=
                        &shown(world, &item(world, &res, &text("slug")).await?, 'r', "").await?;
                    shown_6.push_str(" deleted.");
                    Val::from(shown_6)
                }]),
            )
            .await?;
        }
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban_boards:_cmd_boards_switch`
fn cmd_boards_switch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_boards:_board_slug_arg",
                Args::new([args_.clone(), text("switch")]).with("must_exist", Val::Bool(false)),
            )
            .await?,
        )
        .await?;
        let normed = part_1;
        let rc = part_2;
        if world.is_true(&rc).await? {
            return Ok(rc.clone());
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &world.look_up("hermes_cli.kanban_boards:kb").await?,
                        "board_exists",
                        Args::new([normed.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return call(
                world,
                "hermes_cli.kanban_boards:_err",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("kanban boards switch: board ");
                    shown_3 += &shown(world, &normed, 'r', "").await?;
                    shown_3
                        .push_str(" does not exist. Create it with `hermes kanban boards create ");
                    shown_3 += &shown(world, &normed, ' ', "").await?;
                    shown_3.push_str("`.");
                    Val::from(shown_3)
                }]),
            )
            .await;
        }
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .call(
                                &world.look_up("hermes_cli.kanban_boards:kb").await?,
                                "read_board_metadata",
                                Args::new([normed.clone()]),
                            )
                            .await?,
                        "get",
                        Args::new([text("archived")]),
                    )
                    .await?,
            )
            .await?
        {
            return call(
                world,
                "hermes_cli.kanban_boards:_err",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("kanban boards switch: board ");
                    shown_4 += &shown(world, &normed, 'r', "").await?;
                    shown_4.push_str(" is archived.");
                    Val::from(shown_4)
                }]),
            )
            .await;
        }
        world
            .call(
                &world.look_up("hermes_cli.kanban_boards:kb").await?,
                "set_current_board",
                Args::new([normed.clone()]),
            )
            .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_5 = String::new();
                shown_5.push_str("Active board is now ");
                shown_5 += &shown(world, &normed, 'r', "").await?;
                shown_5.push_str(".");
                Val::from(shown_5)
            }]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban_boards:_cmd_boards_show`
fn cmd_boards_show(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current = world
            .call(
                &world.look_up("hermes_cli.kanban_boards:kb").await?,
                "get_current_board",
                Args::default(),
            )
            .await?;
        let meta = world
            .call(
                &world.look_up("hermes_cli.kanban_boards:kb").await?,
                "read_board_metadata",
                Args::new([current.clone()]),
            )
            .await?;
        let counts = call(
            world,
            "hermes_cli.kanban_boards:_board_task_counts",
            Args::new([current.clone()]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("Current board: ");
                shown_1 += &shown(world, &current, ' ', "").await?;
                shown_1.push_str("\n  Display name: ");
                shown_1 += &shown(
                    world,
                    &world
                        .call(&meta, "get", Args::new([text("name"), text("")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            }]),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(&meta, "get", Args::new([text("description")]))
                    .await?,
            )
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_2 = String::new();
                    shown_2.push_str("  Description:  ");
                    shown_2 += &shown(
                        world,
                        &item(world, &meta, &text("description")).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_2)
                }]),
            )
            .await?;
        }
        call(
            world,
            "builtins:print",
            Args::new([op(
                world,
                Op::Add,
                &{
                    let mut shown_3 = String::new();
                    shown_3.push_str("  DB path:      ");
                    shown_3 += &shown(world, &item(world, &meta, &text("db_path")).await?, ' ', "")
                        .await?;
                    shown_3.push_str("\n  Tasks:        ");
                    shown_3 += &shown(
                        world,
                        &call(
                            world,
                            "builtins:sum",
                            Args::new([world.call(&counts, "values", Args::default()).await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_3.push_str(" total");
                    Val::from(shown_3)
                },
                &if world.is_true(&counts).await? {
                    {
                        let mut shown_4 = String::new();
                        shown_4.push_str(" (");
                        shown_4 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.kanban_boards:_fmt_counts",
                                Args::new([counts.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_4.push_str(")");
                        Val::from(shown_4)
                    }
                } else {
                    text("")
                },
            )
            .await?]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban_boards:_cmd_boards_rename`
fn cmd_boards_rename(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_boards:_board_slug_arg",
                Args::new([args_.clone(), text("rename")]).with("must_exist", Val::Bool(true)),
            )
            .await?,
        )
        .await?;
        let normed = part_1;
        let rc = part_2;
        if world.is_true(&rc).await? {
            return Ok(rc.clone());
        }
        let meta = world
            .call(
                &world.look_up("hermes_cli.kanban_boards:kb").await?,
                "write_board_metadata",
                Args::new([normed.clone()]).with("name", world.get(&args_, "name").await?),
            )
            .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_3 = String::new();
                shown_3.push_str("Board ");
                shown_3 += &shown(world, &normed, 'r', "").await?;
                shown_3.push_str(" renamed to ");
                shown_3 +=
                    &shown(world, &item(world, &meta, &text("name")).await?, 'r', "").await?;
                shown_3.push_str(".");
                Val::from(shown_3)
            }]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban_boards:_cmd_boards_set_default_workdir`
fn cmd_boards_set_default_workdir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_boards:_board_slug_arg",
                Args::new([args_.clone(), text("set-default-workdir")])
                    .with("must_exist", Val::Bool(true)),
            )
            .await?,
        )
        .await?;
        let normed = part_1;
        let rc = part_2;
        if world.is_true(&rc).await? {
            return Ok(rc.clone());
        }
        let new_val = world
            .call(
                &world
                    .call(
                        &world.look_up("hermes_cli.kanban_boards:kb").await?,
                        "write_board_metadata",
                        Args::new([normed.clone()])
                            .with("default_workdir", world.get(&args_, "path").await?),
                    )
                    .await?,
                "get",
                Args::new([text("default_workdir")]),
            )
            .await?;
        if world.is_true(&new_val).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("Board ");
                    shown_3 += &shown(world, &normed, 'r', "").await?;
                    shown_3.push_str(" default workdir set to ");
                    shown_3 += &shown(world, &new_val, 'r', "").await?;
                    shown_3.push_str(".");
                    Val::from(shown_3)
                }]),
            )
            .await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("Board ");
                    shown_4 += &shown(world, &normed, 'r', "").await?;
                    shown_4.push_str(" default workdir cleared.");
                    Val::from(shown_4)
                }]),
            )
            .await?;
        }
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban_boards:_cmd_boards_export`
fn cmd_boards_export(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let kanban_transfer = world.look_up("hermes_cli.kanban_transfer").await?;
        let format_bytes = world.look_up("hermes_cli.sizefmt:format_bytes").await?;
        let slug = {
            let first_1 = world.get(&args_, "slug").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &world.look_up("hermes_cli.kanban_boards:kb").await?,
                        "get_current_board",
                        Args::default(),
                    )
                    .await?
            }
        };
        let output = {
            let first_3 = world.get(&args_, "output").await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                {
                    let mut shown_2 = String::new();
                    shown_2 += &shown(world, &slug, ' ', "").await?;
                    shown_2.push_str(".tar.gz");
                    Val::from(shown_2)
                }
            }
        };
        let mut res = Val::None;
        let mut done_4 = block(async {
            res = world
                .call(
                    &kanban_transfer,
                    "export_board",
                    Args::new([slug.clone(), output.clone()])
                        .with(
                            "include_attachments",
                            Val::Bool(
                                !(world
                                    .is_true(&world.get(&args_, "no_attachments").await?)
                                    .await?),
                            ),
                        )
                        .with("include_logs", world.get(&args_, "include_logs").await?),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_5.clone());
                done_4 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.kanban_boards:_err",
                            Args::new([{
                                let mut shown_6 = String::new();
                                shown_6.push_str("kanban boards export: ");
                                shown_6 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_6)
                            }]),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_boards:_json_out",
                    Args::new([args_.clone(), res.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Int(0));
        }
        let counts = item(world, &res, &text("counts")).await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_7 = String::new();
                shown_7.push_str("Exported board ");
                shown_7 +=
                    &shown(world, &item(world, &res, &text("board")).await?, 'r', "").await?;
                shown_7.push_str(" → ");
                shown_7 +=
                    &shown(world, &item(world, &res, &text("archive")).await?, ' ', "").await?;
                shown_7.push_str("\n  Size:        ");
                shown_7 += &shown(
                    world,
                    &world
                        .call(
                            &format_bytes,
                            "__call__",
                            Args::new([item(world, &res, &text("size")).await?]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_7.push_str("\n  Tasks:       ");
                shown_7 +=
                    &shown(world, &item(world, &counts, &text("tasks")).await?, ' ', "").await?;
                shown_7.push_str("\n  Comments:    ");
                shown_7 += &shown(
                    world,
                    &item(world, &counts, &text("task_comments")).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_7.push_str("\n  Attachments: ");
                shown_7 += &shown(
                    world,
                    &item(world, &counts, &text("attachment_files")).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_7.push_str("\nImport it with `hermes kanban boards import <archive>`.");
                Val::from(shown_7)
            }]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban_boards:_cmd_boards_import`
fn cmd_boards_import(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let kanban_transfer = world.look_up("hermes_cli.kanban_transfer").await?;
        let mut res = Val::None;
        let mut done_1 = block(async {
            res = world
                .call(
                    &kanban_transfer,
                    "import_board",
                    Args::new([
                        world.get(&args_, "archive").await?,
                        world.get(&args_, "as_slug").await?,
                    ])
                    .with("activate", world.get(&args_, "switch").await?),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.kanban_boards:_err",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("kanban boards import: ");
                                shown_3 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_3)
                            }]),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_boards:_json_out",
                    Args::new([args_.clone(), res.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Int(0));
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_4 = String::new();
                shown_4.push_str("Imported board ");
                shown_4 +=
                    &shown(world, &item(world, &res, &text("board")).await?, 'r', "").await?;
                shown_4.push_str(" (");
                shown_4 += &shown(world, &item(world, &res, &text("name")).await?, ' ', "").await?;
                shown_4.push_str(").");
                Val::from(shown_4)
            }]),
        )
        .await?;
        if world
            .is_true(&item(world, &res, &text("renamed")).await?)
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_5 = String::new();
                    shown_5.push_str("  Renamed from ");
                    shown_5 += &shown(
                        world,
                        &item(world, &res, &text("requested_board")).await?,
                        'r',
                        "",
                    )
                    .await?;
                    shown_5.push_str(" — that slug was taken.");
                    Val::from(shown_5)
                }]),
            )
            .await?;
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_6 = String::new();
                shown_6.push_str("  Path:  ");
                shown_6 += &shown(world, &item(world, &res, &text("path")).await?, ' ', "").await?;
                shown_6.push_str("\n  Tasks: ");
                shown_6 += &shown(
                    world,
                    &item(
                        world,
                        &item(world, &res, &text("counts")).await?,
                        &text("tasks"),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_6)
            }]),
        )
        .await?;
        let mut each_7 = Each::of(world, &item(world, &res, &text("warnings")).await?).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let warning = thing_8;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_9 = String::new();
                    shown_9.push_str("  Note:  ");
                    shown_9 += &shown(world, &warning, ' ', "").await?;
                    Val::from(shown_9)
                }]),
            )
            .await?;
        }
        if world
            .is_true(&item(world, &res, &text("activated")).await?)
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_10 = String::new();
                    shown_10.push_str("  Active board is now ");
                    shown_10 +=
                        &shown(world, &item(world, &res, &text("board")).await?, 'r', "").await?;
                    shown_10.push_str(".");
                    Val::from(shown_10)
                }]),
            )
            .await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_11 = String::new();
                    shown_11.push_str("  Switch to it with `hermes kanban boards switch ");
                    shown_11 +=
                        &shown(world, &item(world, &res, &text("board")).await?, ' ', "").await?;
                    shown_11.push_str("`.");
                    Val::from(shown_11)
                }]),
            )
            .await?;
        }
        Ok(Val::Int(0))
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.kanban_boards:_dispatch_boards", dispatch_boards),
    code!(
        "hermes_cli.kanban_boards:_board_task_counts",
        board_task_counts
    ),
    code!("hermes_cli.kanban_boards:_board_slug_arg", board_slug_arg),
    code!("hermes_cli.kanban_boards:_cmd_boards_list", cmd_boards_list),
    code!(
        "hermes_cli.kanban_boards:_cmd_boards_create",
        cmd_boards_create
    ),
    code!("hermes_cli.kanban_boards:_cmd_boards_rm", cmd_boards_rm),
    code!(
        "hermes_cli.kanban_boards:_cmd_boards_switch",
        cmd_boards_switch
    ),
    code!("hermes_cli.kanban_boards:_cmd_boards_show", cmd_boards_show),
    code!(
        "hermes_cli.kanban_boards:_cmd_boards_rename",
        cmd_boards_rename
    ),
    code!(
        "hermes_cli.kanban_boards:_cmd_boards_set_default_workdir",
        cmd_boards_set_default_workdir
    ),
    code!(
        "hermes_cli.kanban_boards:_cmd_boards_export",
        cmd_boards_export
    ),
    code!(
        "hermes_cli.kanban_boards:_cmd_boards_import",
        cmd_boards_import
    ),
];
